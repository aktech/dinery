//! How far a message for an agent got, as `dine messages` says it:
//! delivered only once the agent has it.

use dine_proto::{AgentMessage, Attempt, MessageState};

fn message() -> AgentMessage {
    AgentMessage {
        id: 1,
        text: "Check the widget module.".into(),
        from: "owner".into(),
        queued_ms: 1_000,
        not_before_ms: None,
        delivered_ms: None,
        read_ms: None,
        answer_due: false,
        now: false,
        idle_only: false,
        proof: false,
        attempts: vec![],
    }
}

fn typed(m: &mut AgentMessage, entered: bool) {
    m.delivered_ms = Some(2_000);
    m.attempts.push(Attempt {
        id: "a1".into(),
        hash: dine_proto::prompt_hash(&m.text),
        at_ms: 2_000,
        told: vec![],
        entered,
        enter_only: false,
    });
}

#[test]
fn a_message_is_delivered_only_once_the_agent_has_it() {
    let mut m = message();
    assert_eq!(m.state(), MessageState::Queued);
    // Typed in, its agent's prompt hook to tell that it took it: not yet.
    m.proof = true;
    typed(&mut m, true);
    assert_eq!(m.state(), MessageState::Typed);
    m.read_ms = Some(3_000);
    assert_eq!(m.state(), MessageState::Read);

    // No proof to wait for: delivered once Enter went after it.
    let mut m = message();
    typed(&mut m, false);
    assert_eq!(m.state(), MessageState::Typed, "its text never showed");
    typed(&mut m, true);
    assert_eq!(m.state(), MessageState::Delivered);
}
