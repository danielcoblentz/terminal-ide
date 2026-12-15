use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use agent_tree::agent_discovery::AgentDiscovery;
use agent_tree::agent_status::AgentStatus;
use serde_json::json;

fn write_jsonl(path: &Path, entries: &[serde_json::Value]) {
    fs::create_dir_all(path.parent().expect("fixture path has a parent"))
        .expect("create fixture dir");
    let body: String = entries.iter().map(|entry| format!("{entry}\n")).collect();
    fs::write(path, body).expect("write fixture");
}

fn agent_call(id: &str, description: &str) -> serde_json::Value {
    json!({"type": "assistant", "message": {"content": [
        {"type": "tool_use", "id": id, "name": "Agent", "input": {"description": description}}
    ]}})
}

#[test]
fn nests_subagents_under_the_agent_that_launched_them() {
    let projects = tempfile::tempdir().expect("temp dir");
    let session = projects.path().join("-repo").join("main-session.jsonl");
    write_jsonl(
        &session,
        &[
            json!({"type": "user", "cwd": "/repo", "message": {"content": "ship the feature"}}),
            json!({"type": "ai-title", "aiTitle": "Ship feature"}),
            agent_call("call-explorer", "Explore code"),
        ],
    );
    let subagents = projects
        .path()
        .join("-repo")
        .join("main-session")
        .join("subagents");
    write_jsonl(
        &subagents.join("agent-explorer.jsonl"),
        &[agent_call("call-helper", "Helper search")],
    );
    fs::write(
        subagents.join("agent-explorer.meta.json"),
        json!({"description": "Explore code", "toolUseId": "call-explorer"}).to_string(),
    )
    .expect("write meta");
    write_jsonl(
        &subagents.join("agent-helper.jsonl"),
        &[
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "found it"}]}}),
        ],
    );
    fs::write(
        subagents.join("agent-helper.meta.json"),
        json!({"description": "Helper search", "toolUseId": "call-helper", "finished": true})
            .to_string(),
    )
    .expect("write meta");

    let mut discovery =
        AgentDiscovery::new(projects.path().to_path_buf(), Duration::from_secs(3600));
    let agents = discovery.discover(SystemTime::now());

    assert!(
        discovery.last_errors.is_empty(),
        "{:?}",
        discovery.last_errors
    );
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0].display_name, "Ship feature");
    assert_eq!(agents[0].children.len(), 1);
    let explorer = &agents[0].children[0];
    assert_eq!(explorer.display_name, "Explore code");
    assert_eq!(explorer.children.len(), 1);
    assert_eq!(explorer.children[0].display_name, "Helper search");
    assert_eq!(explorer.children[0].status, AgentStatus::Finished);
}

#[test]
fn skips_sessions_older_than_the_active_window() {
    let projects = tempfile::tempdir().expect("temp dir");
    write_jsonl(
        &projects.path().join("-repo").join("old.jsonl"),
        &[json!({"type": "user", "message": {"content": "hi"}})],
    );
    let mut discovery = AgentDiscovery::new(projects.path().to_path_buf(), Duration::from_secs(60));
    let two_hours_later = SystemTime::now() + Duration::from_secs(7200);
    assert!(discovery.discover(two_hours_later).is_empty());
}

#[test]
fn reports_a_missing_projects_folder_instead_of_failing() {
    let mut discovery = AgentDiscovery::new("/no/such/folder".into(), Duration::from_secs(60));
    assert!(discovery.discover(SystemTime::now()).is_empty());
    assert_eq!(discovery.last_errors.len(), 1);
}
