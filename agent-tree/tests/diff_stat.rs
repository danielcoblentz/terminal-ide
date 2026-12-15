use agent_tree::diff_stat::{ChangeBar, change_bar, largest_change, total_line};
use agent_tree::touched_files::TouchedFile;

fn file(added_lines: usize, removed_lines: usize) -> TouchedFile {
    TouchedFile {
        path: "src/lib.rs".to_string(),
        added_lines,
        removed_lines,
    }
}

#[test]
fn small_changes_get_one_mark_per_line() {
    let bar = change_bar(5, 2, 7, 40);
    assert_eq!(
        bar,
        ChangeBar {
            added_marks: 5,
            removed_marks: 2
        }
    );
}

#[test]
fn large_changes_are_scaled_to_the_bar_and_a_small_side_keeps_one_mark() {
    let largest = change_bar(60, 26, 86, 20);
    assert_eq!(
        largest,
        ChangeBar {
            added_marks: 13,
            removed_marks: 6
        }
    );
    assert!(largest.added_marks + largest.removed_marks <= 20);

    let mostly_added = change_bar(85, 1, 86, 20);
    assert_eq!(
        mostly_added.removed_marks, 1,
        "one removed line still shows"
    );

    let only_removed = change_bar(0, 4, 86, 20);
    assert_eq!(
        only_removed,
        ChangeBar {
            added_marks: 0,
            removed_marks: 1
        }
    );
}

#[test]
fn the_largest_change_counts_added_and_removed_lines_together() {
    assert_eq!(largest_change(&[file(3, 1), file(50, 36), file(0, 19)]), 86);
    assert_eq!(largest_change(&[]), 0);
}

#[test]
fn the_total_reads_like_git_and_leaves_out_a_side_with_no_lines() {
    assert_eq!(
        total_line(15, 209, 129),
        "15 files changed, 209 insertions(+), 129 deletions(-)"
    );
    assert_eq!(
        total_line(1, 1, 1),
        "1 file changed, 1 insertion(+), 1 deletion(-)"
    );
    assert_eq!(total_line(2, 7, 0), "2 files changed, 7 insertions(+)");
    assert_eq!(total_line(1, 0, 3), "1 file changed, 3 deletions(-)");
}
