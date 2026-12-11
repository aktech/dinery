//! Stops storing the free blocks of the ext4 disk images under a folder.
//!
//! A sandbox's disk is an ext4 image whose free blocks still hold what was
//! written there and deleted: msb's VM disk takes no discards, so the
//! guest's fstrim frees nothing. Each free block range, as dumpe2fs (from
//! e2fsprogs) lists it, becomes a hole in the image file instead: the
//! filesystem and its files are unchanged, those blocks read as zeros, and
//! the file keeps its length. Only for an image no VM has open.

use std::io::Read;
use std::os::fd::AsFd;
use std::path::Path;

/// Makes each free block range of every ext4 image under `dir` a hole,
/// returning the bytes they spanned.
pub fn free_blocks(dir: &Path) -> anyhow::Result<u64> {
    let mut freed = 0;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            freed += free_blocks(&entry.path())?;
        } else if kind.is_file() && is_ext4(&entry.path()) {
            freed += punch(&entry.path())?;
        }
    }
    Ok(freed)
}

/// The superblock's magic number, at byte 1080.
fn is_ext4(path: &Path) -> bool {
    let mut head = [0u8; 1082];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok_and(|()| head[1080..] == [0x53, 0xef])
}

fn punch(path: &Path) -> anyhow::Result<u64> {
    let out = std::process::Command::new("dumpe2fs")
        .arg(path)
        .env(
            "PATH",
            format!(
                "{}:/usr/sbin:/sbin",
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .stderr(std::process::Stdio::null())
        .output()?;
    anyhow::ensure!(out.status.success(), "dumpe2fs {} failed", path.display());
    let listing = String::from_utf8_lossy(&out.stdout);
    let block: u64 = listing
        .lines()
        .find_map(|l| l.strip_prefix("Block size:"))
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| anyhow::anyhow!("dumpe2fs {} names no block size", path.display()))?;
    let file = std::fs::OpenOptions::new().write(true).open(path)?;
    let flags = rustix::fs::FallocateFlags::PUNCH_HOLE | rustix::fs::FallocateFlags::KEEP_SIZE;
    let mut freed = 0;
    // Each group's line is indented; the unindented one is the total.
    let groups = listing
        .lines()
        .filter(|l| l.starts_with(char::is_whitespace))
        .filter_map(|l| l.trim_start().strip_prefix("Free blocks: "));
    for ranges in groups {
        for range in ranges.split(", ").filter(|r| !r.trim().is_empty()) {
            let (first, last) = range.split_once('-').unwrap_or((range, range));
            let (first, last): (u64, u64) = (first.parse()?, last.parse()?);
            let len = (last - first + 1) * block;
            rustix::fs::fallocate(file.as_fd(), flags, first * block, len)?;
            freed += len;
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;
    use std::process::Command;

    fn run(cmd: &str, args: &[&str]) -> Vec<u8> {
        let path = format!(
            "{}:/usr/sbin:/sbin",
            std::env::var("PATH").unwrap_or_default()
        );
        let out = Command::new(cmd)
            .args(args)
            .env("PATH", path)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{cmd} {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }

    fn allocated(p: &Path) -> u64 {
        std::fs::metadata(p).unwrap().blocks() * 512
    }

    /// What a deleted file left in an image stops taking space; the
    /// filesystem and the files still in it are unchanged.
    #[test]
    fn a_deleted_files_blocks_stop_taking_space() {
        let dir = std::env::temp_dir().join(format!("dine-trim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sandbox")).unwrap();
        let disk = dir.join("sandbox/upper.ext4");
        let d = disk.to_str().unwrap();
        run("mkfs.ext4", &["-q", "-F", d, "64M"]);
        let kept: Vec<u8> = (0..4u32 << 20)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        for (name, data) in [("kept", &kept[..]), ("gone", &vec![7u8; 16 << 20][..])] {
            let src = dir.join(name);
            std::fs::write(&src, data).unwrap();
            run(
                "debugfs",
                &["-w", "-R", &format!("write {} {name}", src.display()), d],
            );
        }
        run("debugfs", &["-w", "-R", "rm gone", d]);
        let other = dir.join("sandbox/log");
        std::fs::write(&other, vec![1u8; 1 << 20]).unwrap();
        let (before, other_before) = (allocated(&disk), allocated(&other));

        let freed = super::free_blocks(&dir).unwrap();

        assert!(freed >= 16 << 20, "{freed}");
        assert!(
            allocated(&disk) <= before - (16 << 20),
            "{before} -> {}",
            allocated(&disk)
        );
        run("e2fsck", &["-fn", d]);
        assert_eq!(run("debugfs", &["-R", "cat kept", d]), kept);
        assert_eq!(std::fs::metadata(&disk).unwrap().len(), 64 << 20);
        assert_eq!(allocated(&other), other_before);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
