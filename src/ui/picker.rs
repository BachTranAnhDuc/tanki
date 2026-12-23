//! The deck picker: `Screen::Picker`. A tree of decks with three
//! right-aligned queue-count columns, in an outline only as tall as the list,
//! under the synthetic "All due" row.

use crate::anki::AnkiClient;
use crate::app::{App, DeckRow, Screen};
use crate::render::Theme;
use crate::ui::chrome::{column, edge, hint_line, outline, COLUMN_MAX, PAD};
use crate::ui::text::clamp_spans;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use ratatui::Frame;

/// The names of the count columns, each over the end of its numbers.
const COLUMNS: &str = "new   lrn   due";

/// Cells in one count column.
const COLUMN_W: usize = 6;

/// A deck name cut below this says nothing, so the counts stand down before it
/// is squeezed past it.
const MIN_NAME: usize = 8;

/// Whether a list `width` cells wide has room for the counts beside the names.
fn shows_counts(width: u16) -> bool {
    width as usize >= 2 * PAD as usize + MIN_NAME + 3 * COLUMN_W
}

/// The three right-aligned count columns in Anki's queue colours. A zero is a
/// dim dot, so a queue with nothing in it recedes.
fn count_cols(counts: (u32, u32, u32), theme: &Theme) -> [Span<'static>; 3] {
    let col = |n: u32, hot: Style| {
        if n == 0 {
            Span::styled(format!("{:>COLUMN_W$}", "\u{b7}"), theme.dim)
        } else {
            Span::styled(format!("{n:>COLUMN_W$}"), hot)
        }
    };
    [
        col(counts.0, theme.queue_new),
        col(counts.1, theme.queue_learn),
        col(counts.2, theme.queue_review),
    ]
}

/// One picker row: a name and the three count columns.
///
/// `name` arrives with a deck row's indent and expand marker already on it;
/// the synthetic `All due` row passes its label alone, having no deck to
/// expand. The counts are a fixed-width fact, so the name is the elastic part
/// and is the only thing truncated -- a clipped count digit would render a
/// wrong number, which is worse than a shortened deck name -- and a cut is
/// marked with `…` so it reads as one.
///
/// Too narrow for the columns at all and the trade reverses: the name takes
/// the whole row and the counts stand down.
fn picker_row_line(
    name: Vec<Span<'static>>,
    counts: (u32, u32, u32),
    selected: bool,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let cols = count_cols(counts, theme);
    let counts_w: usize = cols.iter().map(|s| s.width()).sum();
    let pad = PAD as usize;
    let cells = width as usize;
    let room = cells.saturating_sub(2 * pad);
    let budget = if shows_counts(width) {
        room.saturating_sub(counts_w)
    } else {
        room
    };
    let wanted: usize = name.iter().map(|s| s.width()).sum();
    let name = if wanted > budget && budget >= 2 {
        let mut cut = clamp_spans(name, budget - 1);
        cut.push(Span::raw("\u{2026}"));
        cut
    } else {
        clamp_spans(name, budget)
    };
    // Re-measured, not assumed: a wide character dropped at the cut boundary
    // leaves the name a cell short of its budget, and the fill below is what
    // has to absorb that.
    let used: usize = name.iter().map(|s| s.width()).sum();
    let mut spans = vec![Span::raw(" ".repeat(pad))];
    spans.extend(name);
    if shows_counts(width) {
        spans.push(Span::raw(" ".repeat(budget - used)));
        spans.extend(cols);
    }
    let mut line = Line::from(clamp_spans(spans, cells));
    if selected {
        for span in &mut line.spans {
            span.style = theme.on_selected(span.style);
        }
        line = line.style(theme.selected);
    }
    line
}

/// A row's own text, bold when it is the selected one.
fn row_name(text: &str, selected: bool, theme: &Theme) -> Span<'static> {
    let style = if selected {
        theme.bold
    } else {
        Style::default()
    };
    Span::styled(text.to_string(), style)
}

/// A deck's row: two cells of indent per level, an expand marker on a deck
/// that has subdecks, the leaf name, then the shared count columns.
fn deck_row_line(row: &DeckRow, selected: bool, width: u16, theme: &Theme) -> Line<'static> {
    let marker = match (row.has_children, row.expanded) {
        (false, _) => " ",
        (true, true) => "\u{25be}",
        (true, false) => "\u{25b8}",
    };
    let name = vec![
        Span::raw("  ".repeat(row.depth)),
        Span::raw(format!("{marker} ")),
        row_name(&row.leaf, selected, theme),
    ];
    let counts = (row.new, row.learn, row.review);
    picker_row_line(name, counts, selected, width, theme)
}

pub(super) fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect) {
    let Screen::Picker { tree, selected } = &app.screen else {
        return;
    };
    let theme = app.theme();
    let rows = tree.visible_rows();
    // "All due" belongs to no deck, so its columns are the sum over the roots
    // -- the same arithmetic `App` uses for that row's session total. Deeper
    // rows are already counted in their root's aggregate.
    let roots = || rows.iter().filter(|r| r.depth == 0);
    let totals = (
        roots().map(|r| r.new).sum::<u32>(),
        roots().map(|r| r.learn).sum::<u32>(),
        roots().map(|r| r.review).sum::<u32>(),
    );

    let area = column(area, COLUMN_MAX);
    // The two lines, "All due", the blank under it, and a row per deck. A
    // longer list scrolls inside the outline.
    let tall = u16::try_from(rows.len() + 4).unwrap_or(u16::MAX);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(tall.min(area.height.saturating_sub(2))),
            Constraint::Length(1), // gap
            Constraint::Length(1), // keys
            Constraint::Min(0),
        ])
        .split(area);

    let width = chunks[0].width.saturating_sub(2);
    let columns = if shows_counts(width) { COLUMNS } else { "" };
    let count = match rows.len() {
        1 => "1 deck".to_string(),
        n => format!("{n} decks"),
    };
    let line = theme.accent;
    let list = outline(
        frame,
        chunks[0],
        line,
        edge(
            vec![Span::styled("Decks", theme.key)],
            vec![Span::styled(columns, theme.dim)],
            width,
            line,
        ),
        edge(vec![Span::styled(count, theme.dim)], vec![], width, line),
    );

    // One item, two lines: the blank keeps "All due" clear of the tree
    // without costing the list an index, so `selected` still maps straight
    // onto the item list.
    let mut items: Vec<ListItem> = vec![ListItem::new(vec![
        picker_row_line(
            vec![row_name("All due", *selected == 0, theme)],
            totals,
            *selected == 0,
            width,
            theme,
        ),
        Line::raw(""),
    ])];
    for (i, row) in rows.iter().enumerate() {
        let line = deck_row_line(row, *selected == i + 1, width, theme);
        items.push(ListItem::new(line));
    }
    // The selection is painted into the rows themselves: `ListState` stays for
    // the scrolling it owns on a large collection.
    let mut state = ListState::default();
    state.select(Some(*selected));
    frame.render_stateful_widget(List::new(items), list, &mut state);

    frame.render_widget(
        Paragraph::new(hint_line(
            &[
                ("j/k", "move"),
                ("space", "review"),
                ("l/h", "open/close"),
                ("q", "quit"),
            ],
            chunks[2].width,
            theme,
        )),
        chunks[2],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_lines_never_exceed_their_width() {
        // The rows the columns can break: a deep indent, a long leaf, and
        // counts wide enough to crowd the name out entirely. Every width, not
        // just the roomy one — the review header overflowed exactly here.
        let theme = Theme::default();
        let row = DeckRow {
            path: "Word Skills::02 - SENSES::2.2 - Taste and Smell".into(),
            leaf: "2.2 - Taste and Smell Vocabulary".into(),
            depth: 4,
            due: 0,
            new: 12345,
            learn: 678,
            review: 9012,
            has_children: true,
            expanded: true,
        };
        for width in 1u16..=80 {
            for selected in [false, true] {
                let line = deck_row_line(&row, selected, width, &theme);
                let n = line.width();
                assert!(n <= width as usize, "row at width {width}: {n} cells");
                // Fitting is not enough: a clamp that ate the count columns
                // instead of the name would fit too, and would print a wrong
                // number. From the width that holds the columns upward, the
                // row must end with every count digit intact.
                if shows_counts(width) {
                    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
                    assert!(
                        text.ends_with(" 12345   678  9012"),
                        "counts truncated at width {width}: {text:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn narrow_deck_row_keeps_the_name_over_the_counts() {
        // Regression: at inner widths too small for the count columns the row
        // rendered nothing but its margins, so the whole deck list went blank
        // under a header that still named the columns. The
        // name is what the picker exists to show, so below that width the
        // counts stand down and the name takes the row.
        let theme = Theme::default();
        let row = DeckRow {
            path: "Word Skills::03 - MOVEMENT AND POSTURE".into(),
            leaf: "03 - MOVEMENT AND POSTURE".into(),
            depth: 0,
            due: 4,
            new: 2,
            learn: 2,
            review: 20,
            has_children: false,
            expanded: false,
        };
        for width in 4u16..30 {
            let line = deck_row_line(&row, false, width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                line.width() <= width as usize,
                "row overflows at width {width}: {text:?}"
            );
            // The leaf cannot fit any of these widths, so every row here is a
            // cut and every cut must read as one.
            if width >= 6 {
                assert!(
                    text.ends_with('\u{2026}'),
                    "cut not marked at width {width}: {text:?}"
                );
            }
        }
    }

    #[test]
    fn cjk_deck_name_cannot_clip_the_counts() {
        // A CJK character is two terminal cells wide. Measured with
        // `chars().count()` the name under-counts, the computed fill runs
        // long, the row exceeds its area, and the renderer clips the
        // right-hand end — the tail of the `due` column, i.e. a wrong number. Japanese decks are this tool's whole point.
        let theme = Theme::default();
        let row = DeckRow {
            path: "\u{65e5}\u{672c}\u{8a9e}::\u{8a9e}\u{5f59}".into(),
            leaf: "\u{8a9e}\u{5f59}\u{30fb}N1\u{6f22}\u{5b57}\u{306e}\u{8aad}\u{307f}".into(),
            depth: 1,
            due: 0,
            new: 12,
            learn: 345,
            review: 6789,
            has_children: false,
            expanded: false,
        };
        for width in 30u16..=80 {
            let line = deck_row_line(&row, false, width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert_eq!(
                line.width(),
                (width - PAD) as usize,
                "CJK row is {} cells at width {width}: {text:?}",
                line.width()
            );
            assert!(
                text.ends_with("    12   345  6789"),
                "counts clipped by a wide name at width {width}: {text:?}"
            );
        }
    }
}
