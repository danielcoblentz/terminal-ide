use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::SystemTime;

use crate::agent_discovery::{AgentDiscovery, AgentNode};
use crate::agent_status::AgentStatus;
use crate::transcript_summary::TranscriptSummary;
use crate::commit_changes::RepoChanges;
use crate::git_reader::GitRead;
use crate::tmux_actions::open_claude_sessions;
use crate::touched_files::TouchedFile;
use crate::tree_rows::{TreeRow, agent_at, build_tree_rows};

/// The tree's state between frames: the agents, the repos' changes since their last commit, which
/// rows exist, which is selected, which are unfolded.
pub struct AppState {
    discovery: AgentDiscovery,
    git_reads: Option<Receiver<GitRead>>,
    pub agents: Vec<AgentNode>,
    pub repos: Vec<RepoChanges>,
    repos_read: bool,
    open_sessions: HashSet<String>,
    pub rows: Vec<TreeRow>,
    pub selected_row: usize,
    unfolded: HashSet<PathBuf>,
    pub status_message: Option<String>,
}

// PUBLIC API

impl AppState {
    /// `git_reads` delivers each background read of the repos; `None` shows no commit section data.
    pub fn new(discovery: AgentDiscovery, git_reads: Option<Receiver<GitRead>>) -> Self {
        let mut state = Self {
            discovery,
            git_reads,
            agents: Vec::new(),
            repos: Vec::new(),
            repos_read: false,
            open_sessions: HashSet::new(),
            rows: Vec::new(),
            selected_row: 0,
            unfolded: HashSet::new(),
            status_message: None,
        };
        state.refresh();
        state
    }

    /// Re-reads the agents and keeps the selection on the same agent or file when it still exists.
    pub fn refresh(&mut self) {
        let previously_selected = self.selection_key();
        self.agents = self.discovery.discover(SystemTime::now());
        if let Some(error) = self.discovery.last_errors.first() {
            self.status_message = Some(error.clone());
        }
        let open_sessions = open_claude_sessions();
        add_sessions_without_transcript(&mut self.agents, &open_sessions);
        self.open_sessions = open_sessions.into_keys().collect();
        if let Some(latest) = self.git_reads.as_ref().and_then(|reads| reads.try_iter().last()) {
            match latest {
                Ok(repos) => {
                    self.repos = repos;
                    self.repos_read = true;
                }
                Err(error) => self.status_message = Some(error),
            }
        }
        self.rebuild_rows(previously_selected);
    }

    /// Moves the selection by `step` rows, skipping section headings; stays put at either end.
    pub fn move_selection(&mut self, step: isize) {
        let mut candidate = self.selected_row as isize;
        loop {
            candidate += step.signum();
            match self
                .rows
                .get(usize::try_from(candidate).unwrap_or(usize::MAX))
            {
                None => return,
                Some(row) if row.is_selectable() => {
                    self.selected_row = candidate as usize;
                    return;
                }
                Some(_) => {}
            }
        }
    }

    pub fn select_row(&mut self, row: usize) {
        if self.rows.get(row).is_some_and(TreeRow::is_selectable) {
            self.selected_row = row;
        }
    }

    /// Unfolds or folds the files of the agent on `row` (a file row folds its own agent).
    pub fn toggle_files(&mut self, row: usize) {
        let Some(agent) = self
            .rows
            .get(row)
            .and_then(|row| agent_at(&self.agents, row.agent_path()))
        else {
            return;
        };
        if agent.summary.touched_files.files().is_empty() {
            self.status_message = Some(format!("{} has not changed any files", agent.display_name));
            return;
        }
        let transcript = agent.transcript_path.clone();
        if !self.unfolded.remove(&transcript) {
            self.unfolded.insert(transcript.clone());
        }
        self.rebuild_rows(Some(SelectionKey {
            transcript,
            file: None,
        }));
    }

    pub fn selected_agent(&self) -> Option<&AgentNode> {
        let row = self.rows.get(self.selected_row)?;
        agent_at(&self.agents, row.agent_path())
    }

    /// The main session the selected row belongs to; sub-agents run inside their main agent's pane.
    pub fn selected_main_agent(&self) -> Option<&AgentNode> {
        let first = *self.rows.get(self.selected_row)?.agent_path().first()?;
        self.agents.get(first)
    }

    pub fn selected_file(&self) -> Option<&TouchedFile> {
        self.file_at(self.rows.get(self.selected_row)?)
    }

    /// The repo file on the selected row, with its repo, for opening its diff.
    pub fn selected_repo_file(&self) -> Option<(&TouchedFile, &RepoChanges)> {
        match self.rows.get(self.selected_row)? {
            TreeRow::RepoFile {
                repo_index,
                file_index,
            } => {
                let repo = self.repos.get(*repo_index)?;
                Some((repo.files.files().get(*file_index)?, repo))
            }
            _ => None,
        }
    }

    /// The touched file a file row shows; `None` for agent rows and section headings.
    pub fn file_at(&self, row: &TreeRow) -> Option<&TouchedFile> {
        match row {
            TreeRow::File {
                agent_path,
                file_index,
                ..
            } => agent_at(&self.agents, agent_path)?
                .summary
                .touched_files
                .files()
                .get(*file_index),
            TreeRow::RepoFile {
                repo_index,
                file_index,
            } => self.repos.get(*repo_index)?.files.files().get(*file_index),
            TreeRow::Agent { .. }
            | TreeRow::Section { .. }
            | TreeRow::FileTotal { .. }
            | TreeRow::RepoHeading { .. }
            | TreeRow::RepoTotal { .. } => None,
        }
    }

    pub fn is_unfolded(&self, agent: &AgentNode) -> bool {
        self.unfolded.contains(&agent.transcript_path)
    }
}

/// A session opened in a pane but not yet sent a message has no transcript; it still gets a row
/// under Sessions so every open session can be reached.
fn add_sessions_without_transcript(agents: &mut Vec<AgentNode>, open_sessions: &HashMap<String, String>) {
    let mut new_sessions: Vec<(&String, &String)> = open_sessions
        .iter()
        .filter(|(id, _)| !agents.iter().any(|agent| &agent.id == *id))
        .collect();
    new_sessions.sort();
    for (id, folder) in new_sessions {
        let summary = TranscriptSummary {
            working_directory: Some(folder.clone()),
            ..TranscriptSummary::default()
        };
        agents.push(AgentNode {
            id: id.clone(),
            display_name: "new session".to_string(),
            transcript_path: PathBuf::from(format!("new-session:{id}")),
            status: AgentStatus::Idle,
            activity: format!("nothing asked yet · {folder}"),
            last_write: SystemTime::now(),
            summary: Arc::new(summary),
            children: Vec::new(),
        });
    }
}

/// Identifies a row by what it shows, so the selection survives agents being re-sorted. A repo file
/// has no transcript.
#[derive(Clone, PartialEq, Eq)]
struct SelectionKey {
    transcript: PathBuf,
    file: Option<String>,
}

impl AppState {
    fn selection_key(&self) -> Option<SelectionKey> {
        self.row_key(self.rows.get(self.selected_row)?)
    }

    fn row_key(&self, row: &TreeRow) -> Option<SelectionKey> {
        if let TreeRow::RepoFile { .. } = row {
            return Some(SelectionKey {
                transcript: PathBuf::new(),
                file: self.file_at(row).map(|file| file.path.clone()),
            });
        }
        let agent = agent_at(&self.agents, row.agent_path())?;
        Some(SelectionKey {
            transcript: agent.transcript_path.clone(),
            file: self.file_at(row).map(|file| file.path.clone()),
        })
    }

    fn rebuild_rows(&mut self, keep_selected: Option<SelectionKey>) {
        self.rows = build_tree_rows(
            &self.agents,
            &self.unfolded,
            &self.open_sessions,
            self.repos_read.then_some(self.repos.as_slice()),
        );
        if let Some(wanted) = keep_selected
            && let Some(index) = self
                .rows
                .iter()
                .position(|row| self.row_key(row).as_ref() == Some(&wanted))
        {
            self.selected_row = index;
        }
        self.selected_row = self.selected_row.min(self.rows.len().saturating_sub(1));
        if !self
            .rows
            .get(self.selected_row)
            .is_some_and(TreeRow::is_selectable)
        {
            let next_selectable = self.rows[self.selected_row..]
                .iter()
                .position(TreeRow::is_selectable)
                .map(|offset| self.selected_row + offset);
            if let Some(index) =
                next_selectable.or_else(|| self.rows.iter().position(TreeRow::is_selectable))
            {
                self.selected_row = index;
            }
        }
    }
}
