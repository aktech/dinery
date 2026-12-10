//! Confinement for credential plug-ins (`cred_plugin`): what a plug-in
//! process may do besides the sockets dined hands it. dined runs as its
//! owner's user and cannot switch to another without root, so the
//! plug-in runs as that user, confined by the kernel before it starts:
//!
//! - Landlock: it reads and runs files only under its own folder and the
//!   system's read-only folders (`/usr`, `/lib`, `/etc`, ...); it writes
//!   nothing, and sees nothing of the owner's home, dine's data or `/proc`.
//!   With Landlock ABI 4 it can bind or connect no TCP port, and with ABI 6
//!   it can signal no process outside itself.
//! - seccomp: it cannot make a socket of its own, start another process,
//!   trace or read another process's memory, take another process's file
//!   descriptors, or signal any process but itself.
//! - no new privileges, no core dumps, its own session, and death when
//!   dined dies.
//!
//! A machine without Landlock (an older kernel, or one built without it)
//! runs no plug-in: `Confinement::new` says so.

/// Where a confined process may read and run files, besides its own folder.
const SYSTEM_DIRS: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib32",
    "/lib64",
    "/libx32",
    "/etc",
    "/opt",
    "/nix/store",
];

#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(target_os = "linux"))]
mod other {
    /// Plug-ins need Linux's Landlock and seccomp.
    pub struct Confinement;
    impl Confinement {
        pub fn new(_own: &std::path::Path) -> Result<Confinement, String> {
            Err("credential plug-ins run only on Linux, which can confine them (Landlock and seccomp)".into())
        }
        pub fn apply(
            self,
            _cmd: &mut tokio::process::Command,
            _fds: Vec<(std::os::fd::OwnedFd, i32)>,
        ) {
        }
    }
    pub fn landlock_abi() -> Option<u32> {
        None
    }
}
#[cfg(not(target_os = "linux"))]
pub use other::*;

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod linux {
    use super::SYSTEM_DIRS;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::path::Path;

    const CREATE_RULESET_VERSION: u32 = 1;
    const RULE_PATH_BENEATH: u32 = 1;

    const FS_EXECUTE: u64 = 1 << 0;
    const FS_WRITE_FILE: u64 = 1 << 1;
    const FS_READ_FILE: u64 = 1 << 2;
    const FS_READ_DIR: u64 = 1 << 3;
    /// Every right ABI 1 knows: bits 0 to 12.
    const FS_ABI1: u64 = (1 << 13) - 1;
    const FS_REFER: u64 = 1 << 13;
    const FS_TRUNCATE: u64 = 1 << 14;
    const FS_IOCTL_DEV: u64 = 1 << 15;
    const NET_BIND_TCP: u64 = 1 << 0;
    const NET_CONNECT_TCP: u64 = 1 << 1;
    const SCOPE_ABSTRACT_UNIX: u64 = 1 << 0;
    const SCOPE_SIGNAL: u64 = 1 << 1;

    #[repr(C)]
    struct RulesetAttr {
        handled_access_fs: u64,
        handled_access_net: u64,
        scoped: u64,
    }

    #[repr(C, packed)]
    struct PathBeneath {
        allowed_access: u64,
        parent_fd: i32,
    }

    /// The Landlock ABI version this kernel offers, if any.
    pub fn landlock_abi() -> Option<u32> {
        // SAFETY: asks for the version only: no pointer is read.
        let v = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                std::ptr::null::<RulesetAttr>(),
                0usize,
                CREATE_RULESET_VERSION,
            )
        };
        (v > 0).then_some(v as u32)
    }

    fn os_err(what: &str) -> String {
        format!("{what}: {}", std::io::Error::last_os_error())
    }

    /// Whether this test build was told to run without Landlock, on a
    /// machine that has none (a gVisor sandbox). A release build never is.
    fn no_landlock_for_tests() -> bool {
        cfg!(debug_assertions) && std::env::var_os("DINE_TEST_NO_LANDLOCK").is_some()
    }

    /// Everything the child needs, made before it forks: the child then
    /// only makes system calls (no allocation after fork in a threaded
    /// process).
    pub struct Confinement {
        ruleset: Option<OwnedFd>,
        filter: Vec<libc::sock_filter>,
        /// Where in `filter` the child's own pid goes.
        pid_slots: Vec<usize>,
        /// Where in `filter` the negative pid (its process group) goes.
        neg_pid_slots: Vec<usize>,
        parent: u32,
    }

    impl Confinement {
        /// A confinement letting the process read and run what is under
        /// `own` (its folder) and the system's folders.
        pub fn new(own: &Path) -> Result<Confinement, String> {
            let ruleset = match landlock_abi() {
                Some(abi) => Some(ruleset(abi, own)?),
                None if no_landlock_for_tests() => None,
                None => {
                    return Err(
                        "this machine's kernel has no Landlock, which dine needs to confine credential plug-ins (Linux 5.13 or later, with landlock among its security modules)".into(),
                    );
                }
            };
            let (filter, pid_slots, neg_pid_slots) = seccomp_filter();
            Ok(Confinement {
                ruleset,
                filter,
                pid_slots,
                neg_pid_slots,
                parent: std::process::id(),
            })
        }

        /// Has `cmd`'s child confine itself before it runs the program,
        /// with each `(fd, target)` of `fds` at that fd number.
        pub fn apply(mut self, cmd: &mut tokio::process::Command, fds: Vec<(OwnedFd, RawFd)>) {
            let ruleset = self.ruleset.take();
            // SAFETY: the closure runs in the child between fork and exec
            // and makes only system calls; everything it uses was made
            // before the fork, and the filter it changes is the child's
            // own copy.
            unsafe {
                cmd.pre_exec(move || {
                    child(
                        &mut self.filter,
                        &self.pid_slots,
                        &self.neg_pid_slots,
                        self.parent,
                        ruleset.as_ref().map(AsRawFd::as_raw_fd),
                        &fds,
                    )
                });
            }
        }
    }

    fn ruleset(abi: u32, own: &Path) -> Result<OwnedFd, String> {
        let mut fs = FS_ABI1;
        if abi >= 2 {
            fs |= FS_REFER;
        }
        if abi >= 3 {
            fs |= FS_TRUNCATE;
        }
        if abi >= 5 {
            fs |= FS_IOCTL_DEV;
        }
        let attr = RulesetAttr {
            handled_access_fs: fs,
            handled_access_net: if abi >= 4 {
                NET_BIND_TCP | NET_CONNECT_TCP
            } else {
                0
            },
            scoped: if abi >= 6 {
                SCOPE_ABSTRACT_UNIX | SCOPE_SIGNAL
            } else {
                0
            },
        };
        let size = match abi {
            1..=3 => 8,
            4 | 5 => 16,
            _ => std::mem::size_of::<RulesetAttr>(),
        };
        // SAFETY: `attr` lives across the call and `size` is no larger.
        let fd = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &attr as *const RulesetAttr,
                size,
                0u32,
            )
        };
        if fd < 0 {
            return Err(os_err("making the plug-in's Landlock rules"));
        }
        // SAFETY: the kernel just returned this new descriptor.
        let rs = unsafe { OwnedFd::from_raw_fd(fd as RawFd) };
        let read = FS_EXECUTE | FS_READ_FILE | FS_READ_DIR;
        let mut paths: Vec<(&Path, u64)> =
            SYSTEM_DIRS.iter().map(|d| (Path::new(*d), read)).collect();
        paths.push((own, read));
        paths.push((Path::new("/dev/null"), FS_READ_FILE | FS_WRITE_FILE));
        paths.push((Path::new("/dev/urandom"), FS_READ_FILE));
        for (p, access) in paths {
            let f = match std::fs::File::options()
                .read(true)
                .custom_flags(libc::O_PATH | libc::O_CLOEXEC)
                .open(p)
            {
                Ok(f) => f,
                // A system folder this machine does not have.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && p != own => continue,
                Err(e) => return Err(format!("{}: {e}", p.display())),
            };
            let is_dir = f.metadata().map(|m| m.is_dir()).unwrap_or(false);
            let rule = PathBeneath {
                // A file takes file rights only.
                allowed_access: if is_dir {
                    access
                } else {
                    access & (FS_EXECUTE | FS_READ_FILE | FS_WRITE_FILE)
                },
                parent_fd: f.as_raw_fd(),
            };
            // SAFETY: `rule` and both descriptors live across the call.
            let r = unsafe {
                libc::syscall(
                    libc::SYS_landlock_add_rule,
                    rs.as_raw_fd(),
                    RULE_PATH_BENEATH,
                    &rule as *const PathBeneath,
                    0u32,
                )
            };
            if r < 0 {
                return Err(os_err(&format!("allowing {}", p.display())));
            }
        }
        Ok(rs)
    }

    use std::os::unix::fs::OpenOptionsExt;

    /// In the child, after fork: becomes confined. Only system calls.
    fn child(
        filter: &mut [libc::sock_filter],
        pid_slots: &[usize],
        neg_pid_slots: &[usize],
        parent: u32,
        ruleset: Option<RawFd>,
        fds: &[(OwnedFd, RawFd)],
    ) -> std::io::Result<()> {
        let last = || Err(std::io::Error::last_os_error());
        // SAFETY: plain system calls on this process.
        unsafe {
            if libc::setsid() < 0 {
                return last();
            }
            if libc::prctl(
                libc::PR_SET_PDEATHSIG,
                libc::SIGKILL as libc::c_ulong,
                0,
                0,
                0,
            ) < 0
            {
                return last();
            }
            // dined died before the line above: nothing would kill this.
            if libc::getppid() as u32 != parent {
                libc::_exit(1);
            }
            let none = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            if libc::setrlimit(libc::RLIMIT_CORE, &none) < 0 {
                return last();
            }
            let files = libc::rlimit {
                rlim_cur: 1024,
                rlim_max: 1024,
            };
            if libc::setrlimit(libc::RLIMIT_NOFILE, &files) < 0 {
                return last();
            }
            for (fd, to) in fds {
                let from = fd.as_raw_fd();
                if from == *to {
                    // dup2 onto itself keeps close-on-exec: clear it.
                    if libc::fcntl(from, libc::F_SETFD, 0) < 0 {
                        return last();
                    }
                } else if libc::dup2(from, *to) < 0 {
                    return last();
                }
            }
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) < 0 {
                return last();
            }
            if let Some(rs) = ruleset
                && libc::syscall(libc::SYS_landlock_restrict_self, rs, 0u32) < 0
            {
                return last();
            }
            let pid = libc::getpid() as u32;
            for i in pid_slots {
                filter[*i].k = pid;
            }
            for i in neg_pid_slots {
                filter[*i].k = pid.wrapping_neg();
            }
            let prog = libc::sock_fprog {
                len: filter.len() as u16,
                filter: filter.as_mut_ptr(),
            };
            if libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER as libc::c_ulong,
                &prog as *const libc::sock_fprog as libc::c_ulong,
                0,
                0,
            ) < 0
            {
                return last();
            }
        }
        Ok(())
    }

    const RET_ALLOW: u32 = 0x7fff_0000;
    const RET_KILL_PROCESS: u32 = 0x8000_0000;
    const RET_ERRNO: u32 = 0x0005_0000;
    const LD_W_ABS: u16 = 0x20;
    const JEQ_K: u16 = 0x15;
    const JGE_K: u16 = 0x35;
    const JSET_K: u16 = 0x45;
    const RET_K: u16 = 0x06;
    const OFF_NR: u32 = 0;
    const OFF_ARCH: u32 = 4;
    const OFF_ARG0: u32 = 16;
    #[cfg(target_arch = "x86_64")]
    const ARCH: u32 = 0xC000_003E;
    #[cfg(target_arch = "aarch64")]
    const ARCH: u32 = 0xC000_00B7;

    fn ins(code: u16, jt: u8, jf: u8, k: u32) -> libc::sock_filter {
        libc::sock_filter { code, jt, jf, k }
    }

    /// System calls a plug-in has no use for, refused with EPERM.
    fn refused() -> Vec<libc::c_long> {
        use libc::*;
        let mut v = vec![
            // Sockets of its own: it gets every socket from dined.
            SYS_socket,
            SYS_connect,
            SYS_bind,
            SYS_listen,
            // Other processes: their memory, descriptors and signals.
            SYS_ptrace,
            SYS_process_vm_readv,
            SYS_process_vm_writev,
            SYS_pidfd_open,
            SYS_pidfd_getfd,
            SYS_pidfd_send_signal,
            SYS_tkill,
            // Kernel interfaces that widen what it can reach.
            SYS_io_uring_setup,
            SYS_io_uring_enter,
            SYS_io_uring_register,
            SYS_bpf,
            SYS_perf_event_open,
            SYS_userfaultfd,
            SYS_keyctl,
            SYS_add_key,
            SYS_request_key,
            SYS_unshare,
            SYS_setns,
            SYS_mount,
            SYS_umount2,
            SYS_pivot_root,
            SYS_chroot,
            SYS_open_by_handle_at,
            SYS_name_to_handle_at,
            SYS_move_mount,
            SYS_open_tree,
            SYS_fsopen,
            SYS_fsmount,
            SYS_fspick,
            SYS_mount_setattr,
            SYS_kexec_load,
            SYS_kexec_file_load,
            SYS_init_module,
            SYS_finit_module,
            SYS_delete_module,
        ];
        #[cfg(target_arch = "x86_64")]
        v.extend([SYS_fork, SYS_vfork]);
        v
    }

    /// The seccomp program, and where the child's pid and its negative go.
    fn seccomp_filter() -> (Vec<libc::sock_filter>, Vec<usize>, Vec<usize>) {
        let errno = |e: i32| RET_ERRNO | (e as u32 & 0xffff);
        let mut f = vec![
            ins(LD_W_ABS, 0, 0, OFF_ARCH),
            ins(JEQ_K, 1, 0, ARCH),
            ins(RET_K, 0, 0, RET_KILL_PROCESS),
            ins(LD_W_ABS, 0, 0, OFF_NR),
        ];
        // x32 system calls on x86_64: none.
        #[cfg(target_arch = "x86_64")]
        {
            f.push(ins(JGE_K, 0, 1, 0x4000_0000));
            f.push(ins(RET_K, 0, 0, errno(libc::EPERM)));
        }
        for nr in refused() {
            f.push(ins(JEQ_K, 0, 1, nr as u32));
            f.push(ins(RET_K, 0, 0, errno(libc::EPERM)));
        }
        // clone3 hides its flags behind a pointer: refused as unknown, so
        // libc falls back to clone, whose flags are checked below.
        f.push(ins(JEQ_K, 0, 1, libc::SYS_clone3 as u32));
        f.push(ins(RET_K, 0, 0, errno(libc::ENOSYS)));
        // clone: a thread only, never another process.
        f.push(ins(JEQ_K, 0, 4, libc::SYS_clone as u32));
        f.push(ins(LD_W_ABS, 0, 0, OFF_ARG0));
        f.push(ins(JSET_K, 0, 1, libc::CLONE_THREAD as u32));
        f.push(ins(RET_K, 0, 0, RET_ALLOW));
        f.push(ins(RET_K, 0, 0, errno(libc::EPERM)));
        let mut pid = Vec::new();
        let mut neg = Vec::new();
        // kill: itself (its pid, its group as 0 or -pid) only.
        f.push(ins(JEQ_K, 0, 6, libc::SYS_kill as u32));
        f.push(ins(LD_W_ABS, 0, 0, OFF_ARG0));
        pid.push(f.len());
        f.push(ins(JEQ_K, 2, 0, 0));
        f.push(ins(JEQ_K, 1, 0, 0));
        neg.push(f.len());
        f.push(ins(JEQ_K, 0, 1, 0));
        f.push(ins(RET_K, 0, 0, RET_ALLOW));
        f.push(ins(RET_K, 0, 0, errno(libc::EPERM)));
        // tgkill and the queued signals: to its own threads only.
        for nr in [
            libc::SYS_tgkill,
            libc::SYS_rt_sigqueueinfo,
            libc::SYS_rt_tgsigqueueinfo,
        ] {
            f.push(ins(JEQ_K, 0, 4, nr as u32));
            f.push(ins(LD_W_ABS, 0, 0, OFF_ARG0));
            pid.push(f.len());
            f.push(ins(JEQ_K, 0, 1, 0));
            f.push(ins(RET_K, 0, 0, RET_ALLOW));
            f.push(ins(RET_K, 0, 0, errno(libc::EPERM)));
        }
        f.push(ins(RET_K, 0, 0, RET_ALLOW));
        (f, pid, neg)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Runs `python3 -c script` confined to `own`; its output.
        async fn confined_python(own: &Path, script: &str) -> std::process::Output {
            let mut cmd = tokio::process::Command::new("/usr/bin/python3");
            cmd.args(["-I", "-c", script])
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .stdin(std::process::Stdio::null());
            Confinement::new(own).unwrap().apply(&mut cmd, Vec::new());
            cmd.output().await.unwrap()
        }

        fn temp(name: &str) -> std::path::PathBuf {
            let d =
                std::env::temp_dir().join(format!("dine-confine-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            d
        }

        fn out(o: &std::process::Output) -> String {
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            )
        }

        #[tokio::test]
        async fn a_confined_process_makes_no_socket_process_or_foreign_signal() {
            let own = temp("seccomp");
            let o = confined_python(
                &own,
                r#"
import os, socket, errno
def refused(f):
    try:
        f()
    except OSError as e:
        return e.errno == errno.EPERM
    return False
print("socket", refused(lambda: socket.socket()))
print("unix", refused(lambda: socket.socket(socket.AF_UNIX)))
print("fork", refused(os.fork))
print("kill-parent", refused(lambda: os.kill(os.getppid(), 0)))
print("kill-init", refused(lambda: os.kill(1, 0)))
os.kill(os.getpid(), 0)
print("kill-self ok")
pair = socket.socketpair()
print("pair ok")
"#,
            )
            .await;
            let text = out(&o);
            for line in [
                "socket True",
                "unix True",
                "fork True",
                "kill-parent True",
                "kill-init True",
                "kill-self ok",
                "pair ok",
            ] {
                assert!(text.contains(line), "{line:?} not in:\n{text}");
            }
        }

        /// Landlock is what keeps a plug-in out of the owner's files. A
        /// machine without it (this test in a gVisor sandbox) says so: set
        /// DINE_TEST_NO_LANDLOCK there to run the rest.
        #[tokio::test]
        async fn a_confined_process_reads_its_folder_and_nothing_of_the_owners() {
            if landlock_abi().is_none() {
                assert!(
                    no_landlock_for_tests(),
                    "this kernel has no Landlock: plug-ins cannot be confined here"
                );
                eprintln!("no Landlock on this machine: the file test cannot run");
                return;
            }
            let own = temp("own");
            std::fs::write(own.join("mine.txt"), "mine").unwrap();
            let secret = temp("owner");
            std::fs::write(secret.join("key"), "owner-secret").unwrap();
            let script = format!(
                r#"
import os
print(open({mine:?}).read())
for p in [{key:?}, "/proc/self/environ", "/proc/1/cmdline"]:
    try:
        open(p).read()
        print("READ", p)
    except PermissionError:
        print("refused", p)
try:
    open({new:?}, "w").write("x")
    print("WROTE")
except PermissionError:
    print("refused write")
"#,
                mine = own.join("mine.txt").display().to_string(),
                key = secret.join("key").display().to_string(),
                new = own.join("new.txt").display().to_string(),
            );
            let o = confined_python(&own, &script).await;
            let text = out(&o);
            assert!(text.contains("mine"), "{text}");
            assert!(!text.contains("READ"), "{text}");
            assert!(!text.contains("WROTE"), "{text}");
            assert!(text.contains("refused write"), "{text}");
        }
    }
}
