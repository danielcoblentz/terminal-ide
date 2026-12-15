use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::text_fit::truncate;
use crate::touched_files::{RequestedEdit, TouchedFiles, requested_edit};

const ACTIVITY_TEXT_LIMIT: usize = 80;

/// Everything the tree needs from one transcript file.
#[derive(Debug, Clone, Default)]
pub struct TranscriptSummary {
    pub title: Option<String>,
    pub working_directory: Option<String>,
    pub last_user_prompt: Option<String>,
    pub last_tool_activity: Option<String>,
    pub pending_tool_name: Option<String>,
    pub turn_ended: bool,
    pub agent_tool_use_ids: Vec<String>,
    pub touched_files: TouchedFiles,
    pub unreadable_lines: usize,
}

#[derive(Debug)]
pub struct TranscriptError {
    pub path: PathBuf,
    pub source: std::io::Error,
}

impl fmt::Display for TranscriptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "[agent-tree] cannot read transcript {}: {}",
            self.path.display(),
            self.source
        )
    }
}

impl std::error::Error for TranscriptError {}

// PUBLIC API

pub fn summarize_transcript(path: &Path) -> Result<TranscriptSummary, TranscriptError> {
    let to_error = |source| TranscriptError {
        path: path.to_path_buf(),
        source,
    };
    let reader = BufReader::new(File::open(path).map_err(to_error)?);
    let mut builder = SummaryBuilder::default();
    for line in reader.lines() {
        builder.add_line(&line.map_err(to_error)?);
    }
    Ok(builder.finish())
}

pub fn summarize_transcript_lines<'a>(lines: impl Iterator<Item = &'a str>) -> TranscriptSummary {
    let mut builder = SummaryBuilder::default();
    for line in lines {
        builder.add_line(line);
    }
    builder.finish()
}

#[derive(Default)]
struct SummaryBuilder {
    summary: TranscriptSummary,
    pending_tool_names_by_id: HashMap<String, String>,
    requested_edits_by_id: HashMap<String, RequestedEdit>,
    last_entry_was_assistant_text: bool,
}

impl SummaryBuilder {
    fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match serde_json::from_str::<Value>(line) {
            Ok(entry) => self.add_entry(&entry),
            Err(_) => self.summary.unreadable_lines += 1,
        }
    }

    fn add_entry(&mut self, entry: &Value) {
        if let Some(cwd) = entry.get("cwd").and_then(Value::as_str) {
            self.summary.working_directory = Some(cwd.to_string());
        }
        match entry.get("type").and_then(Value::as_str) {
            Some("ai-title") => {
                if let Some(title) = entry.get("aiTitle").and_then(Value::as_str) {
                    self.summary.title = Some(title.to_string());
                }
            }
            Some("user") => self.add_user_entry(entry),
            Some("assistant") => self.add_assistant_entry(entry),
            _ => {}
        }
    }

    fn add_user_entry(&mut self, entry: &Value) {
        let result_named_a_file = entry
            .get("toolUseResult")
            .is_some_and(|result| self.summary.touched_files.record_tool_result(result));
        match entry.pointer("/message/content") {
            Some(Value::String(text)) => self.add_user_text(text),
            Some(Value::Array(blocks)) => {
                for block in blocks {
                    match block.get("type").and_then(Value::as_str) {
                        Some("tool_result") => {
                            if let Some(id) = block.get("tool_use_id").and_then(Value::as_str) {
                                self.pending_tool_names_by_id.remove(id);
                                let failed =
                                    block.get("is_error").and_then(Value::as_bool) == Some(true);
                                if let Some(edit) = self.requested_edits_by_id.remove(id)
                                    && !result_named_a_file
                                    && !failed
                                {
                                    self.summary.touched_files.record_counts(
                                        &edit.path,
                                        edit.added_lines,
                                        edit.removed_lines,
                                    );
                                }
                            }
                        }
                        Some("text") => {
                            if let Some(text) = block.get("text").and_then(Value::as_str) {
                                self.add_user_text(text);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn add_user_text(&mut self, text: &str) {
        let is_system_injected = text.trim_start().starts_with('<');
        if is_system_injected || text.trim().is_empty() {
            return;
        }
        self.last_entry_was_assistant_text = false;
        self.summary.last_user_prompt = Some(first_line(text));
    }

    fn add_assistant_entry(&mut self, entry: &Value) {
        let Some(blocks) = entry.pointer("/message/content").and_then(Value::as_array) else {
            return;
        };
        for block in blocks {
            match block.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(text) = block.get("text").and_then(Value::as_str)
                        && !text.trim().is_empty()
                    {
                        self.last_entry_was_assistant_text = true;
                    }
                }
                Some("tool_use") => self.add_tool_use(block),
                _ => {}
            }
        }
    }

    fn add_tool_use(&mut self, block: &Value) {
        let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
        let input = block.get("input").unwrap_or(&Value::Null);
        let activity = describe_tool_use(name, input);
        if let Some(id) = block.get("id").and_then(Value::as_str) {
            self.pending_tool_names_by_id
                .insert(id.to_string(), name.to_string());
            if let Some(edit) = requested_edit(name, input) {
                self.requested_edits_by_id.insert(id.to_string(), edit);
            }
            if name == "Agent" || name == "Task" {
                self.summary.agent_tool_use_ids.push(id.to_string());
            }
        }
        self.last_entry_was_assistant_text = false;
        self.summary.last_tool_activity = Some(activity);
    }

    fn finish(mut self) -> TranscriptSummary {
        self.summary.pending_tool_name = self.pending_tool_names_by_id.into_values().next();
        self.summary.turn_ended =
            self.last_entry_was_assistant_text && self.summary.pending_tool_name.is_none();
        self.summary
    }
}

fn describe_tool_use(name: &str, input: &Value) -> String {
    let field = |key: &str| input.get(key).and_then(Value::as_str);
    let file_name = |key: &str| {
        field(key).map(|path| {
            Path::new(path).file_name().map_or_else(
                || path.to_string(),
                |name| name.to_string_lossy().to_string(),
            )
        })
    };
    let description = match name {
        "Bash" => field("description").or(field("command")).map(first_line),
        "Edit" | "Write" | "Read" | "NotebookEdit" => file_name("file_path"),
        "Agent" | "Task" => field("description").map(str::to_string),
        "Grep" | "Glob" => field("pattern").map(str::to_string),
        _ => None,
    };
    let text = match description {
        Some(detail) => format!("{name}: {detail}"),
        None => name.to_string(),
    };
    truncate(&text, ACTIVITY_TEXT_LIMIT)
}

fn first_line(text: &str) -> String {
    truncate(
        text.trim().lines().next().unwrap_or_default(),
        ACTIVITY_TEXT_LIMIT,
    )
}
