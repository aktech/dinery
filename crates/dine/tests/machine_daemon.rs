//! `dine machine set` and `show` against a real dined, with a stand-in
//! `msb` (tests/fake-msb.sh) that keeps each VM as a directory: what a new
//! Pi sandbox gets on a machine with and without settings.
use crate::common;
use common::fake::World;
use dine_proto::AgentId;
use std::process::Command;
use std::time::{Duration, Instant};

const MODELS: &str = r#"{"providers":{"lab":{"baseUrl":"https://llm.lan.example.com/v1","api":"openai-completions","apiKey":"none","models":[{"id":"gpu"}]}}}"#;

/// The stand-in msb's world, with sandboxes small enough that two fit.
fn world() -> World {
    let w = World::start_with(vec![("DINE_SANDBOX_MEMORY".into(), "512M".into())]);
    w.add_credential();
    w
}

trait Machine {
    fn cli_ok(&self, args: &[&str]) -> String;
    fn new_pi(&self) -> AgentId;
    fn home_file(&self, id: &AgentId, path: &str) -> Option<String>;
    fn restore_flags(&self, id: &AgentId) -> String;
    fn pi_default(&self, id: &AgentId) -> String;
}

impl Machine for World {
    fn cli_ok(&self, args: &[&str]) -> String {
        let out = self.d.cli(args);
        assert!(
            out.status.success(),
            "{args:?}: {}\n{}",
            String::from_utf8_lossy(&out.stderr),
            self.d.log()
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// A new Pi sandbox, once its agent has launched.
    fn new_pi(&self) -> AgentId {
        let id = self
            .d
            .new_agent(&["hello", "--agent", "pi", "--cred", "anthropic"]);
        let deadline = Instant::now() + Duration::from_secs(30);
        let launched = format!("launch {}", id);
        while !std::fs::read_to_string(self.msb.join("events"))
            .unwrap_or_default()
            .lines()
            .any(|e| e.starts_with(&launched))
        {
            assert!(
                Instant::now() < deadline,
                "Pi never launched\n{}",
                self.d.log()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        id
    }

    fn home_file(&self, id: &AgentId, path: &str) -> Option<String> {
        std::fs::read_to_string(self.guest(id).join("home/dine").join(path)).ok()
    }

    fn restore_flags(&self, id: &AgentId) -> String {
        let name = id.workspace.sandbox_name();
        std::fs::read_to_string(self.msb.join("calls"))
            .unwrap()
            .lines()
            .find(|l| l.starts_with("restore") && l.contains(&name))
            .unwrap()
            .to_owned()
    }

    fn pi_default(&self, id: &AgentId) -> String {
        let s: serde_json::Value =
            serde_json::from_str(&self.home_file(id, ".pi/agent/settings.json").unwrap()).unwrap();
        format!(
            "{}/{}",
            s["defaultProvider"].as_str().unwrap(),
            s["defaultModel"].as_str().unwrap()
        )
    }
}

#[test]
fn a_machines_settings_reach_its_new_pi_sandboxes_and_outlive_dined() {
    let mut w = world();
    let none = w.cli_ok(&["machine", "show"]);
    assert!(
        none.contains("LAN hosts: none") && none.contains("anthropic/claude-opus-5-5"),
        "{none}"
    );

    let file = w.msb.join("models.json");
    std::fs::write(&file, MODELS).unwrap();
    let file = file.display().to_string();
    w.cli_ok(&[
        "machine",
        "set",
        "--pi-models",
        &file,
        "--pi-default-model",
        "lab/gpu",
        "--lan-hosts",
        "10.1.2.3",
        "--network",
        "wg-ops:wireguard:10.20.0.0/24",
    ]);
    w.d.restart();
    let shown = w.cli_ok(&["machine", "show"]);
    assert!(
        shown.contains("10.1.2.3") && shown.contains("lab/gpu") && shown.contains("lab"),
        "{shown}"
    );
    assert!(
        shown.contains("Networks: wg-ops (WireGuard, 10.20.0.0/24)"),
        "{shown}"
    );

    let pi = w.new_pi();
    assert_eq!(w.pi_default(&pi), "lab/gpu");
    assert_eq!(
        w.home_file(&pi, ".pi/agent/models.json")
            .as_deref()
            .map(str::trim),
        Some(MODELS)
    );
    assert!(
        w.restore_flags(&pi)
            .contains("--net-rule allow@10.1.2.3:tcp"),
        "{}",
        w.restore_flags(&pi)
    );

    // Cleared, the next sandbox gets what a machine without settings does.
    w.cli_ok(&[
        "machine",
        "set",
        "--pi-models",
        "none",
        "--pi-default-model",
        "none",
        "--lan-hosts",
        "none",
        "--network",
        "none",
    ]);
    assert!(w.cli_ok(&["machine", "show"]).contains("Networks: none"));
    let plain = w.new_pi();
    assert_eq!(w.pi_default(&plain), "anthropic/claude-opus-5-5");
    assert_eq!(w.home_file(&plain, ".pi/agent/models.json"), None);
    assert!(!w.restore_flags(&plain).contains("10.1.2.3"));
}

#[test]
fn settings_that_cannot_work_are_refused_and_nothing_changes() {
    let w = world();
    let out = Command::new(common::BIN)
        .args(["machine", "set", "--lan-hosts", "*.example.com"])
        .env("DINE_HOME", &w.d.home)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("host"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(w.cli_ok(&["machine", "show"]).contains("LAN hosts: none"));
}

// A machine's own size for new sandboxes reaches the next one's VM, shows
// in `dine machine show`, and is cleared with `none`.
#[test]
fn a_machines_new_sandbox_size_reaches_its_next_sandbox() {
    // No DINE_SANDBOX_MEMORY, which would override the machine's memory.
    let w = World::start();
    w.add_credential();
    w.cli_ok(&[
        "machine",
        "set",
        "--sandbox-cpus",
        "1",
        "--sandbox-memory",
        "1G",
    ]);
    let shown = w.cli_ok(&["machine", "show"]);
    assert!(shown.contains("New sandboxes: 1 CPUs, 1 GB"), "{shown}");
    let pi = w.new_pi();
    let flags = w.restore_flags(&pi);
    assert!(flags.contains("-c 1 -m 1024M"), "{flags}");

    w.cli_ok(&[
        "machine",
        "set",
        "--sandbox-cpus",
        "none",
        "--sandbox-memory",
        "none",
    ]);
    let shown = w.cli_ok(&["machine", "show"]);
    assert!(
        shown.contains("New sandboxes: half this machine's CPUs (4 to 16) and a quarter of its memory (4 to 16 GB)"),
        "{shown}"
    );
}
