//! The `git diff --stat` look for an agent's touched files: one bar of `+` and `-` per file, sized
//! against the agent's largest change, and the "N files changed" total under them.

use crate::touched_files::TouchedFile;

/// How many `+` and `-` characters one file's bar gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeBar {
    pub added_marks: usize,
    pub removed_marks: usize,
}

// PUBLIC API

/// The widest a bar may be drawn, so a wide pane doesn't stretch small changes across it.
pub const BAR_WIDTH_LIMIT: usize = 40;

/// Sizes one file's bar. The file with `largest_change` lines fills `bar_width`; smaller changes
/// are scaled down, and a side with any lines always keeps at least one mark.
pub fn change_bar(
    added_lines: usize,
    removed_lines: usize,
    largest_change: usize,
    bar_width: usize,
) -> ChangeBar {
    if largest_change <= bar_width {
        return ChangeBar {
            added_marks: added_lines,
            removed_marks: removed_lines,
        };
    }
    let scaled = |lines: usize| match lines {
        0 => 0,
        _ => (lines * bar_width / largest_change).max(1),
    };
    ChangeBar {
        added_marks: scaled(added_lines),
        removed_marks: scaled(removed_lines),
    }
}

/// The most lines any one of `files` changed, added and removed together.
pub fn largest_change(files: &[TouchedFile]) -> usize {
    files
        .iter()
        .map(|file| file.added_lines + file.removed_lines)
        .max()
        .unwrap_or(0)
}

/// The total line as git words it, such as `15 files changed, 209 insertions(+), 129 deletions(-)`.
/// A side with no lines is left out.
pub fn total_line(file_count: usize, added_lines: usize, removed_lines: usize) -> String {
    let counted = |count: usize, singular: &str| match count {
        1 => format!("1 {singular}"),
        _ => format!("{count} {singular}s"),
    };
    let mut total = format!("{} changed", counted(file_count, "file"));
    if added_lines > 0 {
        total.push_str(&format!(", {}(+)", counted(added_lines, "insertion")));
    }
    if removed_lines > 0 {
        total.push_str(&format!(", {}(-)", counted(removed_lines, "deletion")));
    }
    total
}
