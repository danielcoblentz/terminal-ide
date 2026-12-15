use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use agent_tree::agent_discovery::AgentNode;
use agent_tree::agent_status::AgentStatus;
use agent_tree::transcript_summary::TranscriptSummary;
use agent_tree::commit_changes::{ChangeScope, RepoChanges};
use agent_tree::touched_files::TouchedFiles;
use agent_tree::tree_rows::{CLEAN_COMMIT_HINT, READING_COMMIT_HINT, TreeRow, build_tree_rows};

fn agent(name: &str, status: AgentStatus) -> AgentNode {
    AgentNode {
        id: name.to_string(),
        display_name: name.to_string(),
        transcript_path: PathBuf::from(format!("/t/{name}.jsonl")),
        status,
        activity: String::new(),
        last_write: SystemTime::now(),
        summary: Arc::new(TranscriptSummary::default()),
        children: Vec::new(),
    }
}

fn section_titles_and_agents(rows: &[TreeRow]) -> Vec<String> {
    rows.iter()
        .map(|row| match row {
            TreeRow::Section { title, .. } => format!("# {title}"),
            TreeRow::Agent { agent_path, .. } => format!("agent {agent_path:?}"),
            TreeRow::File { .. } => "file".to_string(),
            TreeRow::FileTotal { .. } => "file total".to_string(),
            TreeRow::RepoHeading { repo_index } => format!("repo {repo_index}"),
            TreeRow::RepoFile { file_index, .. } => format!("repo file {file_index}"),
            TreeRow::RepoTotal { .. } => "repo total".to_string(),
        })
        .collect()
}

fn repo(name: &str, files: &[(&str, usize, usize)]) -> RepoChanges {
    let mut touched = TouchedFiles::default();
    for (path, added, removed) in files {
        touched.record_counts(path, *added, *removed);
    }
    RepoChanges {
        display_name: name.to_string(),
        branch: "dc/work".to_string(),
        scope: ChangeScope::Uncommitted,
        files: touched,
    }
}

#[test]
fn lists_only_open_sessions_under_one_heading_waiting_first_with_sub_agents_indented() {
    let mut builder = agent("builder", AgentStatus::Working);
    let mut helper = agent("helper", AgentStatus::Working);
    helper.children.push(agent("nested", AgentStatus::Finished));
    builder.children.push(helper);
    let agents = vec![
        builder,
        agent("asker", AgentStatus::Waiting),
        agent("done", AgentStatus::Finished),
        agent("elsewhere", AgentStatus::Working),
    ];
    let open: HashSet<String> = ["builder", "asker", "done"].map(String::from).into();
    let rows = build_tree_rows(&agents, &HashSet::new(), &open, Some(&[]));
    assert_eq!(
        section_titles_and_agents(&rows),
        vec![
            "# Sessions",
            "agent [1]",
            "agent [0]",
            "agent [0, 0]",
            "agent [0, 0, 0]",
            "agent [2]",
            "# This commit"
        ]
    );
    let depths: Vec<usize> = rows
        .iter()
        .filter_map(|row| match row {
            TreeRow::Agent { depth, .. } => Some(*depth),
            _ => None,
        })
        .collect();
    assert_eq!(depths, vec![0, 0, 1, 2, 0]);
    assert!(!rows[0].is_selectable());
    assert!(rows[1].is_selectable());
}

#[test]
fn an_unfolded_sub_agent_lists_its_files_and_total_under_it() {
    let mut summary = TranscriptSummary::default();
    summary.touched_files.record_counts("/t/a.rs", 2, 1);
    let mut helper = agent("helper", AgentStatus::Working);
    helper.summary = Arc::new(summary);
    let mut builder = agent("builder", AgentStatus::Working);
    builder.children.push(helper);
    let unfolded: HashSet<PathBuf> = [PathBuf::from("/t/helper.jsonl")].into();
    let open: HashSet<String> = ["builder".to_string()].into();
    let rows = build_tree_rows(&[builder], &unfolded, &open, Some(&[]));
    assert_eq!(
        section_titles_and_agents(&rows),
        vec![
            "# Sessions",
            "agent [0]",
            "agent [0, 0]",
            "file",
            "file total",
            "# This commit"
        ]
    );
    assert!(rows[3].is_selectable());
    assert!(!rows[4].is_selectable());
}

#[test]
fn commit_section_lists_changed_repos_files_and_skips_clean_ones() {
    let repos = vec![
        repo("move-core", &[]),
        repo("move-mobile", &[("/mnt/c/mm-dev/a.rs", 3, 1), ("/mnt/c/mm-dev/b.rs", 1, 0)]),
    ];
    let rows = build_tree_rows(&[], &HashSet::new(), &HashSet::new(), Some(&repos));
    assert_eq!(
        section_titles_and_agents(&rows),
        vec!["# This commit", "repo 1", "repo file 0", "repo file 1", "repo total"]
    );
    assert!(rows[2].is_selectable());
    assert!(!rows[1].is_selectable());
    assert!(!rows[4].is_selectable());
}

#[test]
fn before_git_is_read_the_commit_section_says_so() {
    let rows = build_tree_rows(&[], &HashSet::new(), &HashSet::new(), None);
    assert_eq!(rows, vec![TreeRow::Section { title: "This commit", hint: READING_COMMIT_HINT }]);
}

#[test]
fn a_clean_tree_shows_only_the_commit_heading_with_its_clean_hint() {
    let rows = build_tree_rows(
        &[],
        &HashSet::new(),
        &HashSet::new(),
        Some(&[repo("move-core", &[])]),
    );
    assert_eq!(rows, vec![TreeRow::Section { title: "This commit", hint: CLEAN_COMMIT_HINT }]);
}
