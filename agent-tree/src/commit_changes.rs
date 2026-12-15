//! What changed in each repo since its last commit, read with Windows git (`git.exe`): Linux git on a
//! /mnt/c checkout takes seconds and reports every file as changed (line endings, file modes).
//! When a repo has no uncommitted change and a commit is checked out on its own (detached HEAD),
//! the changes of that commit are shown instead, so loading a commit back lists what it did.

use std::path::{Path, PathBuf};

use crate::touched_files::TouchedFiles;

/// Whether a repo's files are its uncommitted work or the changes of the commit checked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeScope {
    Uncommitted,
    CheckedOutCommit { short_hash: String, subject: String },
}

/// One repo's changed files, with paths absolute in WSL so nvim can open them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoChanges {
    pub display_name: String,
    pub branch: String,
    pub scope: ChangeScope,
    pub files: TouchedFiles,
}

/// One `git diff --numstat` line: lines added, lines removed, path relative to the repo root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumstatLine {
    pub added_lines: usize,
    pub removed_lines: usize,
    pub path: String,
}

// PUBLIC API

/// Reads every `added<TAB>removed<TAB>path` line; binary files (`-` counts) count as 0 lines.
pub fn parse_numstat(text: &str) -> Vec<NumstatLine> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let added = fields.next()?;
            let removed = fields.next()?;
            let path = fields.next()?.trim();
            if path.is_empty() {
                return None;
            }
            Some(NumstatLine {
                added_lines: added.parse().unwrap_or(0),
                removed_lines: removed.parse().unwrap_or(0),
                path: renamed_to(path),
            })
        })
        .collect()
}

/// `/mnt/c/mm-dev` -> `C:/mm-dev`, the form `git.exe -C` takes; `None` outside /mnt/<drive>.
pub fn windows_path(linux_path: &Path) -> Option<String> {
    let text = linux_path.to_str()?;
    let rest = text.strip_prefix("/mnt/")?;
    let mut parts = rest.splitn(2, '/');
    let drive = parts.next().filter(|drive| drive.len() == 1)?;
    let tail = parts.next().unwrap_or("");
    Some(format!("{}:/{tail}", drive.to_uppercase()))
}

/// `C:/mm-dev` (as `git.exe rev-parse --show-toplevel` prints it) -> `/mnt/c/mm-dev`.
pub fn linux_path(windows_path: &str) -> PathBuf {
    let trimmed = windows_path.trim();
    let mut chars = trimmed.chars();
    match (chars.next(), chars.next()) {
        (Some(drive), Some(':')) if drive.is_ascii_alphabetic() => {
            let tail = trimmed[2..].replace('\\', "/");
            PathBuf::from(format!(
                "/mnt/{}{}",
                drive.to_ascii_lowercase(),
                if tail.starts_with('/') { tail } else { format!("/{tail}") }
            ))
        }
        _ => PathBuf::from(trimmed),
    }
}

/// Builds a repo's files from numstat lines, joining each path onto the repo root.
pub fn files_from_numstat(repo_root: &Path, lines: &[NumstatLine]) -> TouchedFiles {
    let mut files = TouchedFiles::default();
    for line in lines {
        let path = repo_root.join(&line.path);
        files.record_counts(&path.to_string_lossy(), line.added_lines, line.removed_lines);
    }
    files
}

/// `src/{old => new}.rs` or `old => new` (a rename) -> the new path.
fn renamed_to(path: &str) -> String {
    if let (Some(open), Some(close)) = (path.find('{'), path.find('}'))
        && let Some(arrow) = path[open..close].find(" => ")
    {
        let new_part = &path[open + arrow + 4..close];
        let joined = format!("{}{}{}", &path[..open], new_part, &path[close + 1..]);
        return joined.replace("//", "/");
    }
    match path.split_once(" => ") {
        Some((_, new_path)) => new_path.to_string(),
        None => path.to_string(),
    }
}
