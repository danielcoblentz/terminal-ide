use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};

use crate::app_state::AppState;
use crate::commit_changes::ChangeScope;
use crate::tmux_actions::{jump_to_agent_pane, open_file_diff_in_left_nvim, start_new_claude_session};
use crate::tree_view::RowHitArea;

const DOUBLE_PRESS_WINDOW: Duration = Duration::from_millis(500);

/// Whether the app keeps running after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Quit,
}

/// Remembers the last Enter or click on an agent, so a second one right after opens its chat.
#[derive(Default)]
pub struct PressTracker {
    last_agent_press: Option<(usize, Instant)>,
}

// PUBLIC API

pub fn handle_event(
    event: &Event,
    state: &mut AppState,
    hit_areas: &[RowHitArea],
    presses: &mut PressTracker,
) -> Flow {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            state.status_message = None;
            handle_key(key.code, state, presses)
        }
        Event::Mouse(mouse) => match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                state.status_message = None;
                handle_click(mouse.row, state, hit_areas, presses)
            }
            MouseEventKind::ScrollDown => {
                state.move_selection(1);
                Flow::Continue
            }
            MouseEventKind::ScrollUp => {
                state.move_selection(-1);
                Flow::Continue
            }
            _ => Flow::Continue,
        },
        _ => Flow::Continue,
    }
}

fn handle_key(code: KeyCode, state: &mut AppState, presses: &mut PressTracker) -> Flow {
    match code {
        KeyCode::Char('q') | KeyCode::Esc => return Flow::Quit,
        KeyCode::Down | KeyCode::Char('j') => state.move_selection(1),
        KeyCode::Up | KeyCode::Char('k') => state.move_selection(-1),
        KeyCode::Char('r') => state.refresh(),
        KeyCode::Char('n') => return new_claude_session(state),
        KeyCode::Enter => return press_selected_row(state, presses),
        _ => {}
    }
    Flow::Continue
}

fn handle_click(
    screen_row: u16,
    state: &mut AppState,
    hit_areas: &[RowHitArea],
    presses: &mut PressTracker,
) -> Flow {
    let Some(hit) = hit_areas.iter().find(|hit| hit.screen_row == screen_row) else {
        return Flow::Continue;
    };
    state.select_row(hit.tree_row);
    press_selected_row(state, presses)
}

/// Enter or a click: a file opens its diff in nvim (a checked-out commit's file against the commit
/// before it); an agent unfolds or folds the files it touched, and a second press on the same agent
/// right after goes to its pane.
fn press_selected_row(state: &mut AppState, presses: &mut PressTracker) -> Flow {
    if let Some((file, repo)) = state.selected_repo_file() {
        let path = file.path.clone();
        let base = match repo.scope {
            ChangeScope::Uncommitted => None,
            ChangeScope::CheckedOutCommit { .. } => Some("HEAD~1"),
        };
        state.status_message = Some(match open_file_diff_in_left_nvim(&path, base) {
            Ok(()) => format!(" opened diff of {path} in nvim "),
            Err(error) => error,
        });
        return Flow::Continue;
    }
    if let Some(file) = state.selected_file() {
        let path = file.path.clone();
        state.status_message = Some(match open_file_diff_in_left_nvim(&path, None) {
            Ok(()) => format!(" opened diff of {path} in nvim "),
            Err(error) => error,
        });
        return Flow::Continue;
    }
    if state.selected_agent().is_none() {
        return Flow::Continue;
    }
    let row = state.selected_row;
    let is_second_press = presses
        .last_agent_press
        .take()
        .is_some_and(|(pressed_row, at)| pressed_row == row && at.elapsed() < DOUBLE_PRESS_WINDOW);
    if is_second_press {
        return open_agent_chat(state);
    }
    presses.last_agent_press = Some((row, Instant::now()));
    state.toggle_files(row);
    Flow::Continue
}

/// Opens a new window with the startup layout and a fresh Claude session in the tree's folder (the
/// Claude pane's), then closes the tree so you land in it.
fn new_claude_session(state: &mut AppState) -> Flow {
    let directory = std::env::current_dir().unwrap_or_default();
    match start_new_claude_session(&directory) {
        Ok(()) => Flow::Quit,
        Err(error) => {
            state.status_message = Some(error);
            Flow::Continue
        }
    }
}

/// Switches tmux to the pane the agent's chat runs in (a sub-agent's main session) and closes the tree.
fn open_agent_chat(state: &mut AppState) -> Flow {
    let Some((session_id, working_directory)) = state.selected_main_agent().and_then(|agent| {
        Some((agent.id.clone(), agent.summary.working_directory.clone()?))
    }) else {
        state.status_message =
            Some("[agent-tree] this agent has no recorded working directory".to_string());
        return Flow::Continue;
    };
    match jump_to_agent_pane(&session_id, &working_directory) {
        Ok(()) => Flow::Quit,
        Err(error) => {
            state.status_message = Some(error);
            Flow::Continue
        }
    }
}
