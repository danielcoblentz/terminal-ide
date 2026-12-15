use std::path::Path;
use std::time::SystemTime;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::agent_discovery::AgentNode;
use crate::agent_status::AgentStatus;
use crate::app_state::AppState;
use crate::commit_changes::{ChangeScope, RepoChanges};
use crate::diff_stat::{BAR_WIDTH_LIMIT, change_bar, largest_change, total_line};
use crate::rose_pine_palette::{FOAM, GOLD, HIGHLIGHT, IRIS, LOVE, MUTED, SUBTLE, TEXT, status_color};
use crate::text_fit::{short_age, truncate};
use crate::touched_files::{TouchedFile, TouchedFiles};
use crate::tree_rows::{TreeRow, agent_at};

/// Where a drawn row landed on screen, so mouse clicks can be mapped back to it.
#[derive(Debug, Clone)]
pub struct RowHitArea {
    pub screen_row: u16,
    pub tree_row: usize,
}

const INDENT_WIDTH: usize = 2;
const NAME_WIDTH_LIMIT: usize = 40;
const KEY_HELP: &str = " enter: files or diff · enter twice: go to session · n: new session · esc close ";
const REPO_DEPTH: usize = 1;

// PUBLIC API

/// Draws the visible slice of the tree and returns where each row was drawn.
pub fn render_tree(frame: &mut Frame, area: Rect, state: &AppState) -> Vec<RowHitArea> {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(MUTED))
        .title(Span::styled(" agents ", Style::default().fg(IRIS)))
        .title_bottom(Span::styled(
            state
                .status_message
                .as_deref()
                .unwrap_or(KEY_HELP)
                .to_string(),
            Style::default().fg(MUTED),
        ));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if state.rows.is_empty() {
        let empty = Paragraph::new("no Claude sessions open and no changes since the last commit")
            .style(Style::default().fg(MUTED));
        frame.render_widget(empty, inner);
        return Vec::new();
    }

    let visible_rows = inner.height as usize;
    // The total under the last file can't be selected, so it is kept in view with that file.
    let total_follows = matches!(
        state.rows.get(state.selected_row + 1),
        Some(TreeRow::FileTotal { .. } | TreeRow::RepoTotal { .. })
    );
    let last_shown_row = state.selected_row + usize::from(total_follows);
    let first_row = last_shown_row.saturating_sub(visible_rows.saturating_sub(1));
    let mut lines = Vec::new();
    let mut hit_areas = Vec::new();
    let now = SystemTime::now();
    let width = usize::from(inner.width);
    for (offset, row) in state
        .rows
        .iter()
        .enumerate()
        .skip(first_row)
        .take(visible_rows)
    {
        let is_selected = offset == state.selected_row;
        let line = match row {
            TreeRow::Section { title, hint } => section_line(title, hint),
            TreeRow::Agent { depth, agent_path } => match agent_at(&state.agents, agent_path) {
                Some(agent) => {
                    let layout = RowLayout {
                        depth: *depth,
                        is_selected,
                        width,
                        now,
                    };
                    agent_line(agent, &layout, state.is_unfolded(agent))
                }
                None => Line::default(),
            },
            TreeRow::File {
                depth, agent_path, ..
            } => match (state.file_at(row), agent_at(&state.agents, agent_path)) {
                (Some(file), Some(agent)) => {
                    let columns = StatColumns::fitting(&agent.summary.touched_files, *depth, width);
                    file_line(file, *depth, is_selected, &columns)
                }
                _ => Line::default(),
            },
            TreeRow::FileTotal { depth, agent_path } => match agent_at(&state.agents, agent_path) {
                Some(agent) => file_total_line(&agent.summary.touched_files, *depth),
                None => Line::default(),
            },
            TreeRow::RepoHeading { repo_index } => match state.repos.get(*repo_index) {
                Some(repo) => repo_heading_line(repo, width),
                None => Line::default(),
            },
            TreeRow::RepoFile { repo_index, .. } => match (state.file_at(row), state.repos.get(*repo_index)) {
                (Some(file), Some(repo)) => {
                    let columns = StatColumns::fitting(&repo.files, REPO_DEPTH, width);
                    file_line(file, REPO_DEPTH, is_selected, &columns)
                }
                _ => Line::default(),
            },
            TreeRow::RepoTotal { repo_index } => match state.repos.get(*repo_index) {
                Some(repo) => file_total_line(&repo.files, REPO_DEPTH),
                None => Line::default(),
            },
        };
        let line = if is_selected {
            line.style(Style::default().bg(HIGHLIGHT))
        } else {
            line
        };
        hit_areas.push(RowHitArea {
            screen_row: inner.y + lines.len() as u16,
            tree_row: offset,
        });
        lines.push(line);
    }
    frame.render_widget(Paragraph::new(lines), inner);
    hit_areas
}

/// What an agent row needs to know about where and when it is drawn.
struct RowLayout {
    depth: usize,
    is_selected: bool,
    width: usize,
    now: SystemTime,
}

fn section_line(title: &str, hint: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("{title}  "),
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(hint.to_string(), Style::default().fg(MUTED)),
    ])
}

/// A repo's heading in the commit section: name, then its branch, or the commit checked out.
fn repo_heading_line(repo: &RepoChanges, width: usize) -> Line<'static> {
    let mut spans = vec![
        selection_marker(false),
        Span::styled(
            format!("{}  ", repo.display_name),
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
    ];
    match &repo.scope {
        ChangeScope::Uncommitted => {
            spans.push(Span::styled(repo.branch.clone(), Style::default().fg(IRIS)));
            spans.push(Span::styled("  uncommitted", Style::default().fg(MUTED)));
        }
        ChangeScope::CheckedOutCommit { short_hash, subject } => {
            spans.push(Span::styled(
                format!("commit {short_hash}  "),
                Style::default().fg(GOLD),
            ));
            let used: usize = spans.iter().map(Span::width).sum();
            spans.push(Span::styled(
                truncate(subject, width.saturating_sub(used)),
                Style::default().fg(MUTED),
            ));
        }
    }
    Line::from(spans)
}

fn selection_marker(is_selected: bool) -> Span<'static> {
    let marker = if is_selected { "❯ " } else { "  " };
    Span::styled(marker, Style::default().fg(IRIS))
}

/// A row in the style of Claude's agents view: marker, status mark, name, files button, activity, age.
fn agent_line(agent: &AgentNode, layout: &RowLayout, is_unfolded: bool) -> Line<'static> {
    let status_style = Style::default().fg(status_color(agent.status));
    let mut spans = vec![
        selection_marker(layout.is_selected),
        Span::raw(" ".repeat(layout.depth * INDENT_WIDTH)),
        Span::styled(format!("{} ", status_mark(agent.status)), status_style),
        Span::styled(
            format!("{}  ", truncate(&agent.display_name, NAME_WIDTH_LIMIT)),
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
    ];
    let files = &agent.summary.touched_files;
    if !files.files().is_empty() {
        let arrow = if is_unfolded { "▾" } else { "▸" };
        let button = [
            Span::styled(
                format!("[{arrow} {} files ", files.files().len()),
                Style::default().fg(SUBTLE),
            ),
            Span::styled(
                format!("+{}", files.total_added_lines()),
                Style::default().fg(FOAM),
            ),
            Span::styled(
                format!(" −{}", files.total_removed_lines()),
                Style::default().fg(LOVE),
            ),
            Span::styled("]  ", Style::default().fg(SUBTLE)),
        ];
        spans.extend(button);
    }

    let seconds = layout
        .now
        .duration_since(agent.last_write)
        .unwrap_or_default()
        .as_secs();
    let age = format!(" {}", short_age(seconds));
    let used: usize = spans.iter().map(Span::width).sum();
    // Name and age only: the activity text after the name was removed at Daniel's request.
    let padding = layout.width.saturating_sub(used + age.chars().count());
    spans.push(Span::raw(" ".repeat(padding)));
    spans.push(Span::styled(age, Style::default().fg(MUTED)));
    Line::from(spans)
}

fn status_mark(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Working => "✶",
        AgentStatus::Waiting => "●",
        AgentStatus::Idle => "○",
        AgentStatus::Finished => "✓",
    }
}

/// The shared columns of one agent's file rows, so their dividers and bars line up.
struct StatColumns {
    path_width: usize,
    count_width: usize,
    bar_width: usize,
    largest_change: usize,
}

const DIVIDER: &str = " | ";
const MARKER_WIDTH: usize = 2;

impl StatColumns {
    /// Sizes the columns to the agent's longest path and largest change, within `row_width`.
    fn fitting(files: &TouchedFiles, depth: usize, row_width: usize) -> Self {
        let largest_change = largest_change(files.files());
        let count_width = largest_change.to_string().len();
        let lead_width = MARKER_WIDTH + depth * INDENT_WIDTH;
        let fixed_width = lead_width + DIVIDER.len() + count_width + 1;
        let room = row_width.saturating_sub(fixed_width);
        let longest_path = files
            .files()
            .iter()
            .map(|file| shorten_path(&file.path).chars().count())
            .max()
            .unwrap_or(0);
        // The path gets what it needs up to two thirds of the room, so a bar always fits.
        let path_width = longest_path.min((room * 2 / 3).max(1));
        let bar_width = room.saturating_sub(path_width).clamp(1, BAR_WIDTH_LIMIT);
        Self {
            path_width,
            count_width,
            bar_width,
            largest_change,
        }
    }
}

/// A file row in the style of `git diff --stat`: path, divider, changed lines, bar of + and -.
fn file_line(
    file: &TouchedFile,
    depth: usize,
    is_selected: bool,
    columns: &StatColumns,
) -> Line<'static> {
    let path = truncate(&shorten_path(&file.path), columns.path_width);
    let padding = columns.path_width.saturating_sub(path.chars().count());
    let changed_lines = file.added_lines + file.removed_lines;
    let bar = change_bar(
        file.added_lines,
        file.removed_lines,
        columns.largest_change,
        columns.bar_width,
    );
    Line::from(vec![
        selection_marker(is_selected),
        Span::raw(" ".repeat(depth * INDENT_WIDTH)),
        Span::styled(path, Style::default().fg(TEXT)),
        Span::raw(" ".repeat(padding)),
        Span::styled(DIVIDER, Style::default().fg(MUTED)),
        Span::styled(
            format!("{changed_lines:>width$} ", width = columns.count_width),
            Style::default().fg(SUBTLE),
        ),
        Span::styled("+".repeat(bar.added_marks), Style::default().fg(FOAM)),
        Span::styled("-".repeat(bar.removed_marks), Style::default().fg(LOVE)),
    ])
}

/// The total under an agent's files: files changed, insertions and deletions.
fn file_total_line(files: &TouchedFiles, depth: usize) -> Line<'static> {
    Line::from(vec![
        selection_marker(false),
        Span::raw(" ".repeat(depth * INDENT_WIDTH)),
        Span::styled(
            total_line(
                files.files().len(),
                files.total_added_lines(),
                files.total_removed_lines(),
            ),
            Style::default().fg(SUBTLE),
        ),
    ])
}

/// Keeps the last two path parts, like `…/api/sessions.go`.
fn shorten_path(path: &str) -> String {
    let path = Path::new(path);
    let file = path.file_name().map(|name| name.to_string_lossy());
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy());
    match (folder, file) {
        (Some(folder), Some(file)) => format!("…/{folder}/{file}"),
        _ => path.display().to_string(),
    }
}
