use std::collections::HashSet;
use std::path::PathBuf;

use crate::agent_discovery::AgentNode;
use crate::agent_status::AgentStatus;
use crate::commit_changes::RepoChanges;

/// One visible line of the tree: a section heading, an agent, a file an unfolded agent touched, the
/// total under that agent's files, or a repo's changes since its last commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    Section {
        title: &'static str,
        hint: &'static str,
    },
    Agent {
        depth: usize,
        agent_path: Vec<usize>,
    },
    File {
        depth: usize,
        agent_path: Vec<usize>,
        file_index: usize,
    },
    FileTotal {
        depth: usize,
        agent_path: Vec<usize>,
    },
    RepoHeading {
        repo_index: usize,
    },
    RepoFile {
        repo_index: usize,
        file_index: usize,
    },
    RepoTotal {
        repo_index: usize,
    },
}

/// The first section: the Claude sessions open in this tmux session's panes, those waiting on you
/// first, then working, then idle, each with its sub-agents and unfolded files indented under it.
pub const SESSIONS_SECTION: (&str, &str) = ("Sessions", "enter: files · enter twice: go to the session · n: new session");

/// The last section: the work since the last commit, read from git, not from what was asked.
pub const COMMIT_SECTION: (&str, &str) = ("This commit", "changes since the last commit");
pub const CLEAN_COMMIT_HINT: &str = "nothing changed since the last commit";
pub const READING_COMMIT_HINT: &str = "reading git…";

// PUBLIC API

/// Lists the open sessions (`open_sessions` holds their ids) under Sessions, with the files of the
/// agents in `unfolded` (by transcript path), then each repo's changes since its last commit
/// (`None` until git has been read once).
pub fn build_tree_rows(
    agents: &[AgentNode],
    unfolded: &HashSet<PathBuf>,
    open_sessions: &HashSet<String>,
    repos: Option<&[RepoChanges]>,
) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    let mut members: Vec<usize> = (0..agents.len())
        .filter(|&index| open_sessions.contains(&agents[index].id))
        .collect();
    members.sort_by_key(|&index| status_order(agents[index].status));
    if !members.is_empty() {
        let (title, hint) = SESSIONS_SECTION;
        rows.push(TreeRow::Section { title, hint });
        for index in members {
            push_agent_rows(&agents[index], vec![index], 0, unfolded, &mut rows);
        }
    }
    push_commit_rows(repos, &mut rows);
    rows
}

fn push_agent_rows(
    agent: &AgentNode,
    agent_path: Vec<usize>,
    depth: usize,
    unfolded: &HashSet<PathBuf>,
    rows: &mut Vec<TreeRow>,
) {
    rows.push(TreeRow::Agent {
        depth,
        agent_path: agent_path.clone(),
    });
    let file_count = agent.summary.touched_files.files().len();
    if unfolded.contains(&agent.transcript_path) && file_count > 0 {
        for file_index in 0..file_count {
            rows.push(TreeRow::File {
                depth: depth + 1,
                agent_path: agent_path.clone(),
                file_index,
            });
        }
        rows.push(TreeRow::FileTotal {
            depth: depth + 1,
            agent_path: agent_path.clone(),
        });
    }
    for (child_index, child) in agent.children.iter().enumerate() {
        let mut child_path = agent_path.clone();
        child_path.push(child_index);
        push_agent_rows(child, child_path, depth + 1, unfolded, rows);
    }
}

/// The commit section: each repo with changes, its files, and its total. Clean repos are left out.
fn push_commit_rows(repos: Option<&[RepoChanges]>, rows: &mut Vec<TreeRow>) {
    let (title, hint) = COMMIT_SECTION;
    let Some(repos) = repos else {
        rows.push(TreeRow::Section {
            title,
            hint: READING_COMMIT_HINT,
        });
        return;
    };
    let changed: Vec<usize> = (0..repos.len())
        .filter(|&index| !repos[index].files.files().is_empty())
        .collect();
    rows.push(TreeRow::Section {
        title,
        hint: if changed.is_empty() { CLEAN_COMMIT_HINT } else { hint },
    });
    for repo_index in changed {
        rows.push(TreeRow::RepoHeading { repo_index });
        for file_index in 0..repos[repo_index].files.files().len() {
            rows.push(TreeRow::RepoFile {
                repo_index,
                file_index,
            });
        }
        rows.push(TreeRow::RepoTotal { repo_index });
    }
}

/// Follows an index path (main agent, then child, then grandchild...) to the agent it names.
pub fn agent_at<'a>(agents: &'a [AgentNode], agent_path: &[usize]) -> Option<&'a AgentNode> {
    let (first, rest) = agent_path.split_first()?;
    let mut agent = agents.get(*first)?;
    for &child_index in rest {
        agent = agent.children.get(child_index)?;
    }
    Some(agent)
}

impl TreeRow {
    /// The agent the row belongs to; empty for section headings and repo rows.
    pub fn agent_path(&self) -> &[usize] {
        match self {
            TreeRow::Agent { agent_path, .. }
            | TreeRow::File { agent_path, .. }
            | TreeRow::FileTotal { agent_path, .. } => agent_path,
            TreeRow::Section { .. }
            | TreeRow::RepoHeading { .. }
            | TreeRow::RepoFile { .. }
            | TreeRow::RepoTotal { .. } => &[],
        }
    }

    pub fn is_selectable(&self) -> bool {
        matches!(
            self,
            TreeRow::Agent { .. } | TreeRow::File { .. } | TreeRow::RepoFile { .. }
        )
    }
}

fn status_order(status: AgentStatus) -> usize {
    match status {
        AgentStatus::Waiting => 0,
        AgentStatus::Working => 1,
        AgentStatus::Idle | AgentStatus::Finished => 2,
    }
}
