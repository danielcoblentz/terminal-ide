use ratatui::style::Color;

use crate::agent_status::AgentStatus;

pub const TEXT: Color = Color::Rgb(224, 222, 244);
pub const MUTED: Color = Color::Rgb(110, 106, 134);
pub const SUBTLE: Color = Color::Rgb(144, 140, 170);
pub const FOAM: Color = Color::Rgb(156, 207, 216);
pub const GOLD: Color = Color::Rgb(246, 193, 119);
pub const LOVE: Color = Color::Rgb(235, 111, 146);
pub const IRIS: Color = Color::Rgb(196, 167, 231);
pub const PINE: Color = Color::Rgb(62, 143, 176);
pub const HIGHLIGHT: Color = Color::Rgb(57, 53, 82);

// PUBLIC API

pub fn status_color(status: AgentStatus) -> Color {
    match status {
        AgentStatus::Working => FOAM,
        AgentStatus::Waiting => FOAM,
        AgentStatus::Idle => MUTED,
        AgentStatus::Finished => PINE,
    }
}
