use agent_tree::transcript_summary::summarize_transcript_lines;
use serde_json::json;

fn lines(entries: &[serde_json::Value]) -> Vec<String> {
    entries.iter().map(|entry| entry.to_string()).collect()
}

fn summarize(entries: &[serde_json::Value]) -> agent_tree::transcript_summary::TranscriptSummary {
    let lines = lines(entries);
    summarize_transcript_lines(lines.iter().map(String::as_str))
}

fn user_prompt(text: &str) -> serde_json::Value {
    json!({"type": "user", "cwd": "/repo", "message": {"role": "user", "content": text}})
}

fn assistant_tool_use(id: &str, name: &str, input: serde_json::Value) -> serde_json::Value {
    json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}})
}

fn tool_result(id: &str, tool_use_result: serde_json::Value) -> serde_json::Value {
    json!({"type": "user", "toolUseResult": tool_use_result,
           "message": {"content": [{"type": "tool_result", "tool_use_id": id}]}})
}

fn assistant_text(text: &str) -> serde_json::Value {
    json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}})
}

#[test]
fn reads_title_prompt_and_working_directory() {
    let summary = summarize(&[
        user_prompt("fix the login bug\nmore detail"),
        json!({"type": "ai-title", "aiTitle": "Fix login bug"}),
    ]);
    assert_eq!(summary.title.as_deref(), Some("Fix login bug"));
    assert_eq!(
        summary.last_user_prompt.as_deref(),
        Some("fix the login bug")
    );
    assert_eq!(summary.working_directory.as_deref(), Some("/repo"));
}

#[test]
fn counts_lines_from_edit_patches_and_new_files() {
    let summary = summarize(&[
        assistant_tool_use("t1", "Edit", json!({"file_path": "/repo/src/a.rs"})),
        tool_result(
            "t1",
            json!({"filePath": "/repo/src/a.rs", "structuredPatch": [
                {"oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 3, "lines": [" keep", "-old", "+new", "+extra"]}
            ]}),
        ),
        assistant_tool_use("t2", "Write", json!({"file_path": "/repo/src/b.rs"})),
        tool_result(
            "t2",
            json!({"type": "create", "filePath": "/repo/src/b.rs", "content": "one\ntwo\nthree\n", "structuredPatch": []}),
        ),
        assistant_tool_use("t3", "Edit", json!({"file_path": "/repo/src/a.rs"})),
        tool_result(
            "t3",
            json!({"filePath": "/repo/src/a.rs", "structuredPatch": [{"lines": ["-gone"]}]}),
        ),
    ]);
    let files = summary.touched_files.files();
    assert_eq!(files.len(), 2);
    assert_eq!(
        (
            files[0].path.as_str(),
            files[0].added_lines,
            files[0].removed_lines
        ),
        ("/repo/src/a.rs", 2, 2)
    );
    assert_eq!(
        (
            files[1].path.as_str(),
            files[1].added_lines,
            files[1].removed_lines
        ),
        ("/repo/src/b.rs", 3, 0)
    );
    assert_eq!(summary.touched_files.total_added_lines(), 5);
}

#[test]
fn tool_use_without_result_is_pending() {
    let summary = summarize(&[
        user_prompt("build it"),
        assistant_tool_use(
            "t1",
            "Bash",
            json!({"command": "cargo build", "description": "Build the crate"}),
        ),
    ]);
    assert_eq!(summary.pending_tool_name.as_deref(), Some("Bash"));
    assert_eq!(
        summary.last_tool_activity.as_deref(),
        Some("Bash: Build the crate")
    );
    assert!(!summary.turn_ended);
}

#[test]
fn final_assistant_text_ends_the_turn() {
    let summary = summarize(&[
        user_prompt("hi"),
        assistant_tool_use("t1", "Read", json!({"file_path": "/repo/README.md"})),
        tool_result("t1", json!({})),
        assistant_text("done"),
    ]);
    assert!(summary.pending_tool_name.is_none());
    assert!(summary.turn_ended);
}

#[test]
fn records_agent_tool_calls_and_skips_injected_text_and_bad_lines() {
    let mut entries = lines(&[
        user_prompt("<task-notification>internal</task-notification>"),
        assistant_tool_use(
            "agent-call",
            "Agent",
            json!({"description": "Explore repo"}),
        ),
    ]);
    entries.push("not json".to_string());
    let summary = summarize_transcript_lines(entries.iter().map(String::as_str));
    assert_eq!(summary.agent_tool_use_ids, vec!["agent-call".to_string()]);
    assert!(summary.last_user_prompt.is_none());
    assert_eq!(summary.unreadable_lines, 1);
}
