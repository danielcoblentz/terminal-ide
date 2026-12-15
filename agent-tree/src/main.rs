use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use agent_tree::agent_discovery::AgentDiscovery;
use agent_tree::app_state::AppState;
use agent_tree::git_reader::watch_repos;
use agent_tree::input_handler::{Flow, PressTracker, handle_event};
use agent_tree::tree_view::{RowHitArea, render_tree};
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use ratatui::DefaultTerminal;

const REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const ACTIVE_WINDOW: Duration = Duration::from_secs(24 * 60 * 60);

fn main() -> ExitCode {
    let Some(home) = std::env::var_os("HOME") else {
        eprintln!("[agent-tree] HOME is not set, cannot find ~/.claude/projects");
        return ExitCode::FAILURE;
    };
    let projects_root = PathBuf::from(home).join(".claude").join("projects");
    // The popup starts in the Claude pane's folder; its repos (or the repo links under it) are read.
    let git_reads = std::env::current_dir().ok().map(watch_repos);
    let mut state = AppState::new(AgentDiscovery::new(projects_root, ACTIVE_WINDOW), git_reads);

    let mut terminal = ratatui::init();
    if let Err(error) = execute!(io::stdout(), EnableMouseCapture) {
        state.status_message = Some(format!("[agent-tree] mouse unavailable: {error}"));
    }
    let result = run(&mut terminal, &mut state);
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("[agent-tree] stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(terminal: &mut DefaultTerminal, state: &mut AppState) -> io::Result<()> {
    let mut last_refresh = Instant::now();
    let mut presses = PressTracker::default();
    loop {
        let mut hit_areas: Vec<RowHitArea> = Vec::new();
        terminal.draw(|frame| {
            hit_areas = render_tree(frame, frame.area(), state);
        })?;

        let wait = REFRESH_INTERVAL.saturating_sub(last_refresh.elapsed());
        if event::poll(wait)? {
            let event = event::read()?;
            if handle_event(&event, state, &hit_areas, &mut presses) == Flow::Quit {
                return Ok(());
            }
        }
        if last_refresh.elapsed() >= REFRESH_INTERVAL {
            state.refresh();
            last_refresh = Instant::now();
        }
    }
}
