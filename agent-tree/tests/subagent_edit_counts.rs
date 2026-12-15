use agent_tree::transcript_summary::summarize_transcript_lines;
use serde_json::json;

fn summarize(entries: &[serde_json::Value]) -> agent_tree::transcript_summary::TranscriptSummary {
    let lines: Vec<String> = entries.iter().map(|entry| entry.to_string()).collect();
    summarize_transcript_lines(lines.iter().map(String::as_str))
}

fn tool_use(id: &str, name: &str, input: serde_json::Value) -> serde_json::Value {
    json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}})
}

fn plain_result(id: &str, is_error: bool) -> serde_json::Value {
    json!({"type": "user", "toolUseResult": "done",
           "message": {"content": [{"type": "tool_result", "tool_use_id": id, "is_error": is_error}]}})
}

#[test]
fn counts_edits_from_tool_input_when_the_result_has_no_file() {
    let summary = summarize(&[
        tool_use(
            "w1",
            "Write",
            json!({"file_path": "/r/README.md", "content": "a\nb\nc\n"}),
        ),
        plain_result("w1", false),
        tool_use(
            "e1",
            "Edit",
            json!({"file_path": "/r/README.md", "old_string": "a", "new_string": "x\ny"}),
        ),
        plain_result("e1", false),
    ]);
    let files = summary.touched_files.files();
    assert_eq!(files.len(), 1);
    assert_eq!((files[0].added_lines, files[0].removed_lines), (5, 1));
}

#[test]
fn failed_edits_are_not_counted() {
    let summary = summarize(&[
        tool_use(
            "e1",
            "Edit",
            json!({"file_path": "/r/a.rs", "old_string": "a", "new_string": "b"}),
        ),
        plain_result("e1", true),
    ]);
    assert!(summary.touched_files.files().is_empty());
}

#[test]
fn structured_result_wins_over_the_input_estimate() {
    let summary = summarize(&[
        tool_use(
            "e1",
            "Edit",
            json!({"file_path": "/r/a.rs", "old_string": "a\nb\nc", "new_string": "z"}),
        ),
        json!({"type": "user",
               "toolUseResult": {"filePath": "/r/a.rs", "structuredPatch": [{"lines": ["-a", "+z"]}]},
               "message": {"content": [{"type": "tool_result", "tool_use_id": "e1"}]}}),
    ]);
    let files = summary.touched_files.files();
    assert_eq!((files[0].added_lines, files[0].removed_lines), (1, 1));
}
