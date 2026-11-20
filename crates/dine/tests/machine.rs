//! A machine's own settings: the model providers Pi offers in its
//! sandboxes, Pi's default model there, and the hosts on its network the
//! sandboxes may reach. Each owner sets them at run time; none are built in.

use dine::machine::check;
use dine::presets::PRESETS;
use dine_proto::MachineSettings;

const MODELS: &str = r#"{"providers": {"lab": {"baseUrl": "https://llm.lan.example.com/v1",
  "api": "openai-completions", "apiKey": "none",
  "models": [{"id": "gpu"}, {"id": "small"}]}}}"#;

fn lab() -> MachineSettings {
    MachineSettings {
        pi_models: Some(MODELS.into()),
        pi_default_model: Some("lab/gpu".into()),
        lan_hosts: vec!["llm.lan.example.com".into()],
        ..Default::default()
    }
}

/// Pi's config file at `path` as a sandbox on a machine with `m` gets it,
/// or None when none is written.
fn pi_file(path: &str, m: &MachineSettings) -> Option<serde_json::Value> {
    let pi = PRESETS.iter().find(|p| p.id == "pi").unwrap();
    let f = pi.files.iter().find(|f| f.path == path).unwrap();
    f.contents
        .render(m)
        .map(|t| serde_json::from_str(&t).unwrap())
}

fn pi_default(m: &MachineSettings) -> (String, String) {
    let s = pi_file(".pi/agent/settings.json", m).unwrap();
    assert_eq!(s["defaultProjectTrust"], "always");
    assert_eq!(s["enableInstallTelemetry"], false);
    (
        s["defaultProvider"].as_str().unwrap().into(),
        s["defaultModel"].as_str().unwrap().into(),
    )
}

// A machine next to a model server starts Pi on its model and writes
// its providers; Pi's own providers, Claude among them, stay in the list.
#[test]
fn pi_starts_on_the_machines_default_model_with_its_providers() {
    let m = check(lab()).unwrap();
    assert_eq!(pi_default(&m), ("lab".into(), "gpu".into()));
    let models = pi_file(".pi/agent/models.json", &m).unwrap();
    assert_eq!(
        models,
        serde_json::from_str::<serde_json::Value>(MODELS).unwrap()
    );
    assert!(models["providers"]["anthropic"].is_null());
}

// A machine with nothing set writes no models.json and starts Pi on
// Claude, which a sandbox with the claude credential can always use.
#[test]
fn a_machine_with_nothing_set_starts_pi_on_claude() {
    let m = MachineSettings::default();
    assert_eq!(
        pi_default(&m),
        ("anthropic".into(), "claude-opus-5-5".into())
    );
    assert!(pi_file(".pi/agent/models.json", &m).is_none());
}

#[test]
fn settings_are_tidied_before_they_are_kept() {
    let m = check(MachineSettings {
        pi_models: Some("  ".into()),
        pi_default_model: Some(" ".into()),
        lan_hosts: vec![
            " LLM.lan.example.com ".into(),
            "10.0.0.5".into(),
            "llm.lan.example.com".into(),
        ],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(m.pi_models, None);
    assert_eq!(m.pi_default_model, None);
    assert_eq!(m.lan_hosts, ["llm.lan.example.com", "10.0.0.5"]);
    // A model of Pi's own providers needs no models.json.
    let own = MachineSettings {
        pi_default_model: Some("anthropic/claude-sonnet-5-5".into()),
        ..Default::default()
    };
    assert_eq!(
        pi_default(&check(own).unwrap()),
        ("anthropic".into(), "claude-sonnet-5-5".into())
    );
}

#[test]
fn settings_that_cannot_work_are_refused_with_the_reason() {
    let refused = |m: MachineSettings, why: &str| {
        let e = check(m).unwrap_err();
        assert!(e.contains(why), "{e}");
    };
    for bad in ["*.example.com", "10.0.0.0/8", "a b", "evil@example.com", ""] {
        refused(
            MachineSettings {
                lan_hosts: vec![bad.into()],
                ..lab()
            },
            "host",
        );
    }
    refused(
        MachineSettings {
            pi_models: Some("{".into()),
            ..lab()
        },
        "models.json",
    );
    refused(
        MachineSettings {
            pi_models: Some("[]".into()),
            ..lab()
        },
        "providers",
    );
    refused(
        MachineSettings {
            pi_default_model: Some("gpu".into()),
            ..lab()
        },
        "provider/model",
    );
    refused(
        MachineSettings {
            pi_default_model: Some("lab/none".into()),
            ..lab()
        },
        "lab has no model none",
    );
}

#[test]
fn a_pi_models_host_comes_from_its_providers_base_url() {
    let models = r#"{"providers":{"local":{"baseUrl":"https://llm.home.example/v1","api":"openai-completions","models":[{"id":"model-a"}]},"bare":{"baseUrl":"http://10.0.0.5:8080/v1"}}}"#;
    let host = |m: &str| dine::machine::pi_model_host(Some(models), m);
    assert_eq!(host("local/model-a").as_deref(), Some("llm.home.example"));
    assert_eq!(host("bare/x").as_deref(), Some("10.0.0.5"));
    assert_eq!(
        host("anthropic/claude-opus-5-5"),
        None,
        "Pi's own providers are not in models.json"
    );
    assert_eq!(dine::machine::pi_model_host(None, "local/model-a"), None);
    assert_eq!(host("no-slash"), None);
}

// The watchdog's two settings: how far a sandbox grows on its own after an
// out-of-memory kill, and how long a silent agent may go before it counts
// as stalled. Both are kept as given when they make sense.
#[test]
fn auto_grow_and_stall_settings_are_checked() {
    let ok = check(MachineSettings {
        memory_grow_max_mib: Some(8192),
        stall_minutes: Some(15),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        (ok.memory_grow_max_mib, ok.stall_minutes),
        (Some(8192), Some(15))
    );
    for bad in [
        MachineSettings {
            memory_grow_max_mib: Some(1000),
            ..Default::default()
        },
        MachineSettings {
            memory_grow_max_mib: Some(128),
            ..Default::default()
        },
        MachineSettings {
            stall_minutes: Some(0),
            ..Default::default()
        },
        MachineSettings {
            stall_minutes: Some(24 * 60 + 1),
            ..Default::default()
        },
    ] {
        assert!(check(bad.clone()).is_err(), "{bad:?}");
    }
}

// The size of a new sandbox here, when `dine new` names none: kept as given
// when a VM can have it, refused otherwise.
#[test]
fn the_new_sandbox_size_is_checked() {
    let ok = check(MachineSettings {
        sandbox_cpus: Some(12),
        sandbox_memory_mib: Some(16 * 1024),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        (ok.sandbox_cpus, ok.sandbox_memory_mib),
        (Some(12), Some(16 * 1024))
    );
    for bad in [
        MachineSettings {
            sandbox_cpus: Some(0),
            ..Default::default()
        },
        MachineSettings {
            sandbox_memory_mib: Some(256),
            ..Default::default()
        },
        MachineSettings {
            sandbox_memory_mib: Some(4000),
            ..Default::default()
        },
    ] {
        assert!(check(bad.clone()).is_err(), "{bad:?}");
    }
}

fn wg(name: &str, cidrs: &[&str]) -> dine_proto::MachineNetwork {
    dine_proto::MachineNetwork {
        name: name.into(),
        kind: dine_proto::NetworkKind::Wireguard,
        cidrs: cidrs.iter().map(|c| c.to_string()).collect(),
    }
}

// A machine says which private networks it is on, so credentials that live
// in one (a database behind WireGuard) are used only from it. Ranges are
// kept in their plain form, once each.
#[test]
fn networks_are_kept_tidy() {
    let m = check(MachineSettings {
        networks: vec![wg(
            " WG-Ops ",
            &["10.20.0.0/24", " 10.20.0.0/24", "fd00::/8"],
        )],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(m.networks, [wg("wg-ops", &["10.20.0.0/24", "fd00::/8"])]);
}

#[test]
fn networks_that_cannot_work_are_refused() {
    let refused = |n: Vec<dine_proto::MachineNetwork>, why: &str| {
        let e = check(MachineSettings {
            networks: n,
            ..Default::default()
        })
        .unwrap_err();
        assert!(e.contains(why), "{e}");
    };
    refused(vec![wg("wg ops", &["10.0.0.0/8"])], "network name");
    refused(vec![wg("", &["10.0.0.0/8"])], "network name");
    refused(vec![wg("wg-ops", &[])], "at least one range");
    for bad in [
        "10.0.0.0",
        "10.0.0.1/8",
        "10.0.0.0/33",
        "example.com/8",
        "8.8.8.0/24",
    ] {
        refused(vec![wg("wg-ops", &[bad])], "range");
    }
    refused(
        vec![
            wg("wg-ops", &["10.0.0.0/8"]),
            wg("WG-ops", &["10.1.0.0/16"]),
        ],
        "twice",
    );
}

#[test]
fn a_network_is_written_as_name_kind_and_ranges() {
    use dine_proto::MachineNetwork;
    assert_eq!(
        MachineNetwork::parse("wg-ops:wireguard:10.20.0.0/24,fd00::/8").unwrap(),
        wg("wg-ops", &["10.20.0.0/24", "fd00::/8"])
    );
    assert_eq!(
        wg("wg-ops", &["10.20.0.0/24"]).to_string(),
        "wg-ops (WireGuard, 10.20.0.0/24)"
    );
    assert!(MachineNetwork::parse("wg-ops:ipsec:10.0.0.0/8").is_err());
    assert!(MachineNetwork::parse("wg-ops").is_err());
}
