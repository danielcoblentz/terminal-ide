/// What an agent is doing right now, as shown by its colored dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    Working,
    Waiting,
    Idle,
    Finished,
}

/// The signals read from a transcript that decide an agent's status.
#[derive(Debug, Clone, Default)]
pub struct StatusSignals {
    pub seconds_since_last_write: u64,
    pub pending_tool_name: Option<String>,
    pub turn_ended: bool,
    pub is_finished_subagent: bool,
}

/// A transcript written to this recently counts as actively working.
const RECENT_WRITE_SECONDS: u64 = 15;

/// A finished turn older than this reads as idle rather than waiting on the user.
const UNANSWERED_TURN_SECONDS: u64 = 30 * 60;

/// A tool call with no result after this long belongs to a session that was closed mid-call.
const ABANDONED_TOOL_SECONDS: u64 = 2 * 60 * 60;

const TOOLS_THAT_WAIT_FOR_THE_USER: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

// PUBLIC API

pub fn classify_agent_status(signals: &StatusSignals) -> AgentStatus {
    if signals.is_finished_subagent {
        return AgentStatus::Finished;
    }
    if let Some(tool_name) = &signals.pending_tool_name {
        if signals.seconds_since_last_write >= ABANDONED_TOOL_SECONDS {
            return AgentStatus::Idle;
        }
        if TOOLS_THAT_WAIT_FOR_THE_USER.contains(&tool_name.as_str()) {
            return AgentStatus::Waiting;
        }
        return AgentStatus::Working;
    }
    if signals.seconds_since_last_write < RECENT_WRITE_SECONDS && !signals.turn_ended {
        return AgentStatus::Working;
    }
    if signals.turn_ended && signals.seconds_since_last_write < UNANSWERED_TURN_SECONDS {
        return AgentStatus::Waiting;
    }
    AgentStatus::Idle
}

impl AgentStatus {
    pub fn label(self) -> &'static str {
        match self {
            AgentStatus::Working => "working",
            AgentStatus::Waiting => "your turn",
            AgentStatus::Idle => "idle",
            AgentStatus::Finished => "finished",
        }
    }
}
