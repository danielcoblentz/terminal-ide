use agent_tree::agent_status::{AgentStatus, StatusSignals, classify_agent_status};

fn status(seconds: u64, pending: Option<&str>, turn_ended: bool) -> AgentStatus {
    classify_agent_status(&StatusSignals {
        seconds_since_last_write: seconds,
        pending_tool_name: pending.map(str::to_string),
        turn_ended,
        is_finished_subagent: false,
    })
}

#[test]
fn running_tool_is_working_even_when_quiet() {
    assert_eq!(status(600, Some("Bash"), false), AgentStatus::Working);
}

#[test]
fn question_to_the_user_is_waiting() {
    assert_eq!(
        status(5, Some("AskUserQuestion"), false),
        AgentStatus::Waiting
    );
}

#[test]
fn finished_turn_is_your_turn_until_it_goes_stale() {
    assert_eq!(status(30, None, true), AgentStatus::Waiting);
    assert_eq!(status(2 * 60 * 60, None, true), AgentStatus::Idle);
}

#[test]
fn abandoned_tool_call_is_idle() {
    assert_eq!(status(3 * 60 * 60, Some("Bash"), false), AgentStatus::Idle);
}

#[test]
fn finished_subagent_wins() {
    let signals = StatusSignals {
        is_finished_subagent: true,
        ..StatusSignals::default()
    };
    assert_eq!(classify_agent_status(&signals), AgentStatus::Finished);
}
