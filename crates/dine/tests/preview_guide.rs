//! Every agent gets the previews guide, with its sandbox's real address
//! when the machine has a preview domain (dined passes both; the agent
//! never guesses them).

use crate::common;
use common::SHELL;
use common::fake::World;

const PLACES: [&str; 3] = [".claude/skills", ".codex/skills", ".agents/skills"];

fn world(domain: Option<&str>) -> World {
    let mut env = vec![
        (
            "DINE_TEST_GUEST".into(),
            common::guest_bin().display().to_string(),
        ),
        // Small, so two fit on the test machine.
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
    ];
    if let Some(d) = domain {
        env.push(("DINE_PREVIEW_DOMAIN".into(), d.into()));
    }
    World::start_with(env)
}

fn guides(w: &World, agent: &dine_proto::AgentId) -> Vec<String> {
    let home = w.guest(agent).join("home/dine");
    PLACES
        .iter()
        .map(|p| {
            std::fs::read_to_string(home.join(p).join("dine-preview/SKILL.md"))
                .unwrap_or_else(|e| panic!("{p}: {e}\n{}", w.d.log()))
        })
        .collect()
}

#[tokio::test]
async fn every_agent_gets_its_sandboxs_preview_address() {
    let w = world(Some("preview.example.net"));
    let full = w.d.new_agent(&["--agent", SHELL]);
    let bare = w.d.new_agent(&["--agent", SHELL, "--bare"]);
    for a in [&full, &bare] {
        w.wait_running(a).await;
        let address = format!(
            "https://<port>-{}.preview.example.net/",
            a.workspace.as_str()
        );
        for text in guides(&w, a) {
            assert!(text.contains(&address), "{address} missing:\n{text}");
        }
    }
}

#[tokio::test]
async fn without_a_preview_domain_the_guide_points_at_the_ports_panel() {
    let w = world(None);
    let a = w.d.new_agent(&["--agent", SHELL]);
    w.wait_running(&a).await;
    for text in guides(&w, &a) {
        assert!(text.contains("Ports"), "{text}");
        assert!(!text.contains("https://"), "{text}");
    }
}
