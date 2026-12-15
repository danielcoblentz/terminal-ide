use serde_json::Value;

/// One file an agent changed, with the lines it added and removed across all its edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TouchedFile {
    pub path: String,
    pub added_lines: usize,
    pub removed_lines: usize,
}

/// The files an agent touched, in the order it first touched them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TouchedFiles {
    files: Vec<TouchedFile>,
}

/// The file change an Edit/Write tool call asked for, counted from its input.
/// Used when the transcript keeps no structured result, as sub-agent transcripts do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestedEdit {
    pub path: String,
    pub added_lines: usize,
    pub removed_lines: usize,
}

// PUBLIC API

/// Reads the requested change from an Edit, MultiEdit or Write tool input; `None` for other tools.
pub fn requested_edit(tool_name: &str, input: &Value) -> Option<RequestedEdit> {
    let path = input.get("file_path").and_then(Value::as_str)?.to_string();
    let line_count = |key: &str, from: &Value| {
        from.get(key)
            .and_then(Value::as_str)
            .map_or(0, |text| text.lines().count())
    };
    let (added_lines, removed_lines) = match tool_name {
        "Write" => (line_count("content", input), 0),
        "Edit" => (
            line_count("new_string", input),
            line_count("old_string", input),
        ),
        "MultiEdit" => input.get("edits").and_then(Value::as_array)?.iter().fold(
            (0, 0),
            |(added, removed), edit| {
                (
                    added + line_count("new_string", edit),
                    removed + line_count("old_string", edit),
                )
            },
        ),
        _ => return None,
    };
    Some(RequestedEdit {
        path,
        added_lines,
        removed_lines,
    })
}

impl TouchedFiles {
    /// Records an Edit/Write `toolUseResult`, returning whether it named a file.
    pub fn record_tool_result(&mut self, tool_use_result: &Value) -> bool {
        let Some(path) = tool_use_result.get("filePath").and_then(Value::as_str) else {
            return false;
        };
        let (added_lines, removed_lines) = count_changed_lines(tool_use_result);
        self.record_counts(path, added_lines, removed_lines);
        true
    }

    /// Adds line counts to `path`, creating its entry on first touch.
    pub fn record_counts(&mut self, path: &str, added_lines: usize, removed_lines: usize) {
        match self.files.iter_mut().find(|file| file.path == path) {
            Some(file) => {
                file.added_lines += added_lines;
                file.removed_lines += removed_lines;
            }
            None => self.files.push(TouchedFile {
                path: path.to_string(),
                added_lines,
                removed_lines,
            }),
        }
    }

    pub fn files(&self) -> &[TouchedFile] {
        &self.files
    }

    pub fn total_added_lines(&self) -> usize {
        self.files.iter().map(|file| file.added_lines).sum()
    }

    pub fn total_removed_lines(&self) -> usize {
        self.files.iter().map(|file| file.removed_lines).sum()
    }
}

fn count_changed_lines(tool_use_result: &Value) -> (usize, usize) {
    let hunks = tool_use_result
        .get("structuredPatch")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();

    let mut added_lines = 0;
    let mut removed_lines = 0;
    for line in hunks
        .iter()
        .filter_map(|hunk| hunk.get("lines").and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
    {
        if line.starts_with('+') {
            added_lines += 1;
        } else if line.starts_with('-') {
            removed_lines += 1;
        }
    }

    let is_new_file = tool_use_result.get("type").and_then(Value::as_str) == Some("create");
    if hunks.is_empty() && is_new_file {
        added_lines = tool_use_result
            .get("content")
            .and_then(Value::as_str)
            .map_or(0, |content| content.lines().count());
    }
    (added_lines, removed_lines)
}
