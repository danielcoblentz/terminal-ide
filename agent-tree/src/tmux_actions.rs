use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// tmux and the nvim helper answer in milliseconds; anything slower is treated as a failure.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const NVIM_HELPER: &str = "open-in-left-nvim";
const DEV_SCRIPT: &str = "dev";

// PUBLIC API

/// Opens `file_path` in the nvim pane of the current tmux window with its git diff shown, against
/// `base` (such as `HEAD~1` for a checked-out commit) or, without one, against the index.
pub fn open_file_diff_in_left_nvim(file_path: &str, base: Option<&str>) -> Result<(), String> {
    let helper = helper_path(NVIM_HELPER);
    let mut command = Command::new(&helper);
    command.arg("--diff");
    if let Some(base) = base {
        command.arg("--base").arg(base);
    }
    run_with_timeout(command.arg(file_path))
        .map(|_| ())
        .map_err(|error| format!("[agent-tree] opening {file_path} in nvim failed: {error}"))
}

/// The Claude sessions open in panes of the current tmux session (all sessions when it can't be
/// told), id to the pane's folder, as the SessionStart hook (~/.local/bin/claude-session-to-pane)
/// records them in each pane's `@claude_session` option.
pub fn open_claude_sessions() -> HashMap<String, String> {
    let current_session = run_with_timeout(Command::new("tmux").args(["display-message", "-p", "#{session_name}"]))
        .map(|name| name.trim().to_string())
        .ok()
        .filter(|name| !name.is_empty());
    pane_listing()
        .unwrap_or_default()
        .into_iter()
        .filter(|pane| is_claude_command(&pane.command) && !pane.session_id.is_empty())
        .filter(|pane| current_session.as_ref().is_none_or(|name| &pane.tmux_session == name))
        .map(|pane| (pane.session_id, pane.path))
        .collect()
}

/// Opens a new tmux window with the startup layout (nvim | shell / claude) in `directory`, so a
/// fresh Claude session starts there.
pub fn start_new_claude_session(directory: &Path) -> Result<(), String> {
    run_with_timeout(
        Command::new(helper_path(DEV_SCRIPT))
            .arg("--new-window")
            .arg(directory),
    )
    .map(|_| ())
    .map_err(|error| format!("[agent-tree] starting a new Claude session failed: {error}"))
}

/// Switches tmux to the pane holding Claude session `session_id`, or, for a pane the hook has not
/// tagged, the first pane running Claude in `working_directory`.
pub fn jump_to_agent_pane(session_id: &str, working_directory: &str) -> Result<(), String> {
    let wanted = canonical(Path::new(working_directory));
    let panes = pane_listing()?;
    let claude_panes = || panes.iter().filter(|pane| is_claude_command(&pane.command));
    let pane_id = claude_panes()
        .find(|pane| pane.session_id == session_id)
        .or_else(|| {
            claude_panes()
                .find(|pane| pane.session_id.is_empty() && canonical(Path::new(&pane.path)) == wanted)
        })
        .map(|pane| pane.pane_id.clone())
        .ok_or_else(|| format!("[agent-tree] no tmux pane holds this Claude session ({working_directory})"))?;

    for action in ["switch-client", "select-window", "select-pane"] {
        run_with_timeout(Command::new("tmux").args([action, "-t", &pane_id]))
            .map_err(|error| format!("[agent-tree] tmux {action} -t {pane_id} failed: {error}"))?;
    }
    Ok(())
}

struct PaneRow {
    pane_id: String,
    tmux_session: String,
    command: String,
    path: String,
    session_id: String,
}

fn pane_listing() -> Result<Vec<PaneRow>, String> {
    let listing = run_with_timeout(Command::new("tmux").args([
        "list-panes",
        "-a",
        "-F",
        "#{pane_id}\t#{session_name}\t#{pane_current_command}\t#{@claude_session}\t#{pane_current_path}",
    ]))
    .map_err(|error| format!("[agent-tree] listing tmux panes failed: {error}"))?;
    Ok(listing
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(5, '\t');
            Some(PaneRow {
                pane_id: fields.next()?.to_string(),
                tmux_session: fields.next()?.to_string(),
                command: fields.next()?.to_string(),
                session_id: fields.next()?.to_string(),
                path: fields.next()?.to_string(),
            })
        })
        .collect())
}

fn helper_path(name: &str) -> PathBuf {
    match std::env::var_os("HOME") {
        Some(home) => Path::new(&home).join(".local/bin").join(name),
        None => PathBuf::from(name),
    }
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Runs a command, returning its stdout, or an error naming the exit code, stderr or timeout.
fn run_with_timeout(command: &mut Command) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not start: {error}"))?;
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    let status = loop {
        match child
            .try_wait()
            .map_err(|error| format!("could not wait: {error}"))?
        {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("timed out after {}s", COMMAND_TIMEOUT.as_secs()));
            }
            None => thread::sleep(POLL_INTERVAL),
        }
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stdout.take() {
        let _ = pipe.read_to_string(&mut stdout);
    }
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    if status.success() {
        Ok(stdout)
    } else {
        Err(format!("exit {status}: {}", stderr.trim()))
    }
}

/// tmux names a process by its real executable: the native install runs from `versions/<x.y.z>`,
/// so a Claude pane reads as its version number instead of `claude`.
fn is_claude_command(command: &str) -> bool {
    command == "claude"
        || (command.split('.').count() == 3
            && command.split('.').all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())))
}
