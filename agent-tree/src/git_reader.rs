//! Runs `git` for the repos under the Claude pane's folder, on a background thread, so the tree
//! stays responsive while git reads four repos.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use crate::commit_changes::{
    ChangeScope, NumstatLine, RepoChanges, files_from_numstat, linux_path, parse_numstat,
};

const GIT: &str = "git";
const READ_INTERVAL: Duration = Duration::from_secs(3);

/// The latest read of every repo, or why it failed.
pub type GitRead = Result<Vec<RepoChanges>, String>;

// PUBLIC API

/// Starts reading the repos under `folder` every few seconds; each read arrives on the receiver.
pub fn watch_repos(folder: PathBuf) -> Receiver<GitRead> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        loop {
            if sender.send(read_repos(&folder)).is_err() {
                return;
            }
            thread::sleep(READ_INTERVAL);
        }
    });
    receiver
}

/// `folder` itself when it is inside a git repo, else each folder or link directly under it that is
/// one (the MOVE folder holds one link per repo).
pub fn read_repos(folder: &Path) -> GitRead {
    if let Some(root) = repo_root(folder) {
        let name = folder_name(&root);
        return Ok(read_repo(&root, name).into_iter().collect());
    }
    let entries = fs::read_dir(folder)
        .map_err(|error| format!("[agent-tree] cannot list {}: {error}", folder.display()))?;
    let mut children: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    children.sort();
    // Each repo is read on its own thread, so four repos are read in parallel.
    let readers: Vec<_> = children
        .into_iter()
        .map(|child| {
            thread::spawn(move || {
                let root = repo_root(&child)?;
                read_repo(&root, folder_name(&child))
            })
        })
        .collect();
    Ok(readers
        .into_iter()
        .filter_map(|reader| reader.join().ok().flatten())
        .collect())
}

fn read_repo(root: &Path, display_name: String) -> Option<RepoChanges> {
    let windows_root = root.to_str()?.to_string();
    let branch = git(&windows_root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|text| text.trim().to_string())
        .unwrap_or_default();

    let mut lines = parse_numstat(&git(&windows_root, &["diff", "HEAD", "--numstat"]).unwrap_or_default());
    lines.extend(untracked_files(root, &windows_root));
    if !lines.is_empty() {
        return Some(RepoChanges {
            display_name,
            branch,
            scope: ChangeScope::Uncommitted,
            files: files_from_numstat(root, &lines),
        });
    }

    let is_detached = branch == "HEAD";
    if !is_detached {
        return Some(RepoChanges {
            display_name,
            branch,
            scope: ChangeScope::Uncommitted,
            files: files_from_numstat(root, &[]),
        });
    }
    let shown = git(&windows_root, &["show", "--numstat", "--format=%h%x09%s", "HEAD"])?;
    let (header, numstat) = shown.split_once('\n').unwrap_or((&shown, ""));
    let (short_hash, subject) = header.split_once('\t').unwrap_or((header, ""));
    Some(RepoChanges {
        display_name,
        branch: "detached".to_string(),
        scope: ChangeScope::CheckedOutCommit {
            short_hash: short_hash.to_string(),
            subject: subject.to_string(),
        },
        files: files_from_numstat(root, &parse_numstat(numstat)),
    })
}

/// New files git does not track yet, counted as all lines added.
fn untracked_files(root: &Path, windows_root: &str) -> Vec<NumstatLine> {
    git(windows_root, &["ls-files", "--others", "--exclude-standard"])
        .unwrap_or_default()
        .lines()
        .filter(|path| !path.trim().is_empty())
        .map(|path| NumstatLine {
            added_lines: fs::read_to_string(root.join(path))
                .map_or(0, |content| content.lines().count()),
            removed_lines: 0,
            path: path.trim().to_string(),
        })
        .collect()
}

fn repo_root(folder: &Path) -> Option<PathBuf> {
    let windows_folder = fs::canonicalize(folder).ok()?.to_str()?.to_string();
    let top = git(&windows_folder, &["rev-parse", "--show-toplevel"])?;
    Some(linux_path(&top))
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

/// Runs `git -C <windows_root> <args>`, returning stdout when it succeeds.
fn git(windows_root: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(GIT)
        .arg("-C")
        .arg(windows_root)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).replace('\r', ""))
}
