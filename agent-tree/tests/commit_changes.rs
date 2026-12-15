use std::path::{Path, PathBuf};

use agent_tree::commit_changes::{files_from_numstat, linux_path, parse_numstat, windows_path};

#[test]
fn reads_numstat_lines_with_binary_files_and_renames() {
    let lines = parse_numstat("12\t3\tsrc/main.rs\n-\t-\tlogo.png\n4\t4\tsrc/{old => new}/lib.rs\n1\t0\ta.rs => b.rs\n");
    let summary: Vec<(usize, usize, &str)> = lines
        .iter()
        .map(|line| (line.added_lines, line.removed_lines, line.path.as_str()))
        .collect();
    assert_eq!(
        summary,
        vec![
            (12, 3, "src/main.rs"),
            (0, 0, "logo.png"),
            (4, 4, "src/new/lib.rs"),
            (1, 0, "b.rs"),
        ]
    );
}

#[test]
fn converts_between_wsl_and_windows_paths() {
    assert_eq!(windows_path(Path::new("/mnt/c/mm-dev")), Some("C:/mm-dev".to_string()));
    assert_eq!(windows_path(Path::new("/home/danielc")), None);
    assert_eq!(linux_path("C:/mm-dev\n"), PathBuf::from("/mnt/c/mm-dev"));
    assert_eq!(linux_path("D:\\move-target"), PathBuf::from("/mnt/d/move-target"));
}

#[test]
fn file_paths_are_joined_onto_the_repo_root() {
    let files = files_from_numstat(Path::new("/mnt/c/mm-dev"), &parse_numstat("2\t1\tsrc/a.rs\n"));
    assert_eq!(files.files()[0].path, "/mnt/c/mm-dev/src/a.rs");
    assert_eq!(files.total_added_lines(), 2);
}
