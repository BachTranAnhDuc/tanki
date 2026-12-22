//! The deck picker: `Screen::Picker`. A tree of decks with three
//! right-aligned queue-count columns, a rail-marked selection, and the
//! synthetic "All due" row above it.

use crate::anki::AnkiClient;
use crate::app::{App, DeckRow, Screen};
use crate::render::Theme;
use crate::ui::chrome::{
    column, hint_line, label, label_fit, paint, queue_chips, split_row, COLUMN_MAX, RAIL,
};
use crate::ui::text::clamp_spans;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use ratatui::Frame;

/// Cells the `✓` column occupies, blank on a subtree that still has cards due.
const TICK_W: usize = 4;

/// Cells before a picker row's name: a margin, the selection rail, a margin.
const RAIL_W: usize = 3;

/// Width the count header assumes, i.e. three 5-wide columns.
const COUNTS_W: usize = 15;

/// The three right-aligned count columns. A zero column goes dim so a
/// finished subtree recedes; the rest carry Anki's queue colours.
fn count_cols(counts: (u32, u32, u32), theme: &Theme) -> [Span<'static>; 3] {
    let col =
        |n: u32, hot: Style| Span::styled(format!("{n:>5}"), if n == 0 { theme.dim } else { hot });
    [
        col(counts.0, theme.queue_new),
        col(counts.1, theme.queue_learn),
        col(counts.2, theme.queue_review),
    ]
}

/// Collection summary above the deck panel: the app's wordmark, what the
/// screen is for, and the whole collection's queue split right-aligned as
/// chips. The counts are all or nothing for the same reason the review
/// header's are — a clamped count run renders a wrong number.
fn picker_summary_line(counts: (u32, u32, u32), width: u16, theme: &Theme) -> Line<'static> {
    let left = vec![
        Span::raw("   "),
        label("tanki", theme.key),
        Span::styled("   PICK A DECK", theme.dim),
    ];
    split_row(left, queue_chips(counts, theme), width)
}

/// Names the count columns, right-aligned by the same geometry the rows use
/// so each label sits over its own numbers.
fn picker_header_line(width: u16, theme: &Theme) -> Line<'static> {
    let width = width as usize;
    // Below this the rows spend the whole line on the name and print no
    // columns at all, so a header naming three of them would be a lie.
    if width < RAIL_W + COUNTS_W + TICK_W {
        return Line::default();
    }
    let spans = vec![
        Span::raw(" ".repeat(width - COUNTS_W - TICK_W)),
        Span::styled("  new  lrn  due", theme.dim),
    ];
    Line::from(clamp_spans(spans, width))
}

/// One picker row: the selection rail, a name, the three count columns, and a
/// `✓` for a subtree with nothing left due.
///
/// `name` arrives with a deck row's indent and expand marker already on it;
/// the synthetic `All due` row passes its label alone, having no deck to
/// expand. The counts are a fixed-width fact, so the name is the elastic part
/// and is the only thing truncated — a clipped count digit would render a
/// wrong number, which is worse than a shortened deck name — and a cut is
/// marked with `…` so it reads as one.
///
/// Too narrow for the columns at all and the trade reverses: the name takes
/// the whole row and the counts stand down, because a rail with neither a name
/// nor a number says nothing.
fn picker_row_line(
    name: Vec<Span<'static>>,
    counts: (u32, u32, u32),
    due: u32,
    selected: bool,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let cols = count_cols(counts, theme);
    let counts_w: usize = cols.iter().map(|s| s.width()).sum();
    let width = width as usize;
    let suffix = RAIL_W + counts_w + TICK_W;
    let mut spans = vec![
        Span::raw(" "),
        if selected {
            Span::styled(RAIL, theme.state)
        } else {
            Span::raw(" ")
        },
        Span::raw(" "),
    ];
    let budget = if width >= suffix {
        width - suffix
    } else {
        width.saturating_sub(RAIL_W)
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
    spans.extend(name);
    if width >= RAIL_W + used + counts_w + TICK_W {
        spans.push(Span::raw(
            " ".repeat(width - RAIL_W - used - counts_w - TICK_W),
        ));
        spans.extend(cols);
        // Always four cells wide, so a row fills its area whether or not the
        // subtree is finished.
        spans.push(if due == 0 {
            Span::styled("  \u{2713} ", theme.type_good)
        } else {
            Span::raw("    ")
        });
    }
    let mut line = Line::from(clamp_spans(spans, width));
    if selected {
        for span in &mut line.spans {
            span.style = theme.on_selected(span.style);
        }
        line = line.style(theme.selected);
    }
    line
}

/// A deck's row: two cells of indent per level, an expand marker, the leaf
/// name, then the shared count columns.
fn deck_row_line(row: &DeckRow, selected: bool, width: u16, theme: &Theme) -> Line<'static> {
    let marker = if !row.has_children {
        "\u{b7}"
    } else if row.expanded {
        "\u{25be}"
    } else {
        "\u{25b8}"
    };
    let name = vec![
        Span::raw("  ".repeat(row.depth)),
        Span::raw(format!("{marker} ")),
        Span::styled(
            row.leaf.clone(),
            if selected {
                theme.bold
            } else {
                Style::default()
            },
        ),
    ];
    picker_row_line(
        name,
        (row.new, row.learn, row.review),
        row.due,
        selected,
        width,
        theme,
    )
}

pub(super) fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect) {
    let Screen::Picker { tree, selected } = &app.screen else {
        return;
    };
    let theme = app.theme();
    let rows = tree.visible_rows();
    // "All due" belongs to no deck, so its columns are the sum over the roots
    // — the same arithmetic `App` uses for that row's session total. Deeper
    // rows are already counted in their root's aggregate.
    let roots = || rows.iter().filter(|r| r.depth == 0);
    let totals = (
        roots().map(|r| r.new).sum::<u32>(),
        roots().map(|r| r.learn).sum::<u32>(),
        roots().map(|r| r.review).sum::<u32>(),
    );
    let total_due: u32 = roots().map(|r| r.due).sum();

    let area = column(area, COLUMN_MAX);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // collection summary
            Constraint::Length(1), // gap
            Constraint::Min(3),    // deck panel
            Constraint::Length(1), // gap
            Constraint::Length(1), // keymap
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new(picker_summary_line(totals, chunks[0].width, theme)),
        chunks[0],
    );

    // The panel is a tint under rows that carry their own margins, so unlike
    // the review card it is not inset.
    let panel = chunks[2];
    paint(frame, panel, theme.surface);
    let count = match rows.len() {
        1 => "1 deck".to_string(),
        n => format!("{n} decks"),
    };
    let body = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // panel title
            Constraint::Length(1), // column header
            Constraint::Length(1), // gap
            Constraint::Min(0),    // rows
        ])
        .split(Rect {
            y: panel.y + 1,
            height: panel.height.saturating_sub(1),
            ..panel
        });
    // The word naming the panel outranks its size: the count is dropped when
    // the two cannot share the row.
    frame.render_widget(
        Paragraph::new(split_row(
            vec![
                Span::raw("   "),
                label_fit(
                    "decks",
                    theme.dim.add_modifier(Modifier::BOLD),
                    body[0].width.saturating_sub(3),
                ),
            ],
            vec![Span::styled(count, theme.dim), Span::raw("  ")],
            body[0].width,
        )),
        body[0],
    );
    frame.render_widget(
        Paragraph::new(picker_header_line(body[1].width, theme)),
        body[1],
    );

    let w = body[3].width;
    // One item, two lines: the blank keeps "All due" clear of the tree
    // without costing the list an index, so `selected` still maps straight
    // onto the item list.
    let mut items: Vec<ListItem> = vec![ListItem::new(vec![
        picker_row_line(
            vec![Span::styled(
                "All due",
                if *selected == 0 {
                    theme.bold
                } else {
                    Style::default()
                },
            )],
            totals,
            total_due,
            *selected == 0,
            w,
            theme,
        ),
        Line::raw(""),
    ])];
    for (i, row) in rows.iter().enumerate() {
        items.push(ListItem::new(deck_row_line(
            row,
            *selected == i + 1,
            w,
            theme,
        )));
    }
    // Selection is painted into the rows themselves — a rail, a raised tint
    // and a bold name — because reverse-video alone renders invisibly on some
    // terminals. `ListState` stays for the scrolling it owns on a large
    // collection.
    let mut state = ListState::default();
    state.select(Some(*selected));
    frame.render_stateful_widget(List::new(items), body[3], &mut state);

    frame.render_widget(
        Paragraph::new(hint_line(
            &[
                ("j/k", "move"),
                ("space", "review"),
                ("l/h", "open/close"),
                ("q", "quit"),
            ],
            chunks[4].width,
            theme,
        )),
        chunks[4],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{app_with, picker_app, some_card};
    use crate::config::Action;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::{buffer_row, buffer_text};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn picker_lists_deck_names() {
        let mut a = app_with(vec![]);
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("All due"));
        assert!(text.contains("Spanish"));
    }

    #[test]
    fn picker_rows_show_the_queue_split_in_columns() {
        // `new` / `lrn` / `due` all appear somewhere at width 80 whatever the
        // rows do -- `picker_summary_line` supplies the words unconditionally
        // -- so the claim has to be geometric: the header names three columns,
        // and each name has to sit over the numbers it names.
        let mut a = app_with(vec![]);
        let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        // Inside the deck panel: a padding row, the title, then the column
        // header, a gap, "All due", a blank, and the one deck row.
        let header = buffer_row(&term, 4);
        let all_due = buffer_row(&term, 6);
        let spanish = buffer_row(&term, 8);
        // 0 new, 0 learning, 3 review, and 3 still due so the four-cell tick
        // slot stays blank. The two tails are the same 20 cells, so matching
        // both against the end of rows of equal width *is* the alignment
        // claim: `due` sits over the review column rather than merely
        // somewhere to the right of it.
        let labels = "  new  lrn  due    ";
        let counts = "    0    0    3    ";
        assert_eq!(
            labels.chars().count(),
            counts.chars().count(),
            "the two runs must be the same width for this test to prove alignment"
        );
        assert!(
            header.ends_with(labels),
            "header does not name three columns at the rows' own geometry: {header:?}"
        );
        assert!(
            spanish.ends_with(counts),
            "deck row's count columns are not under the header: {spanish:?}"
        );
        assert!(
            all_due.ends_with(counts),
            "All due row's count columns are not under the header: {all_due:?}"
        );
        let text = buffer_text(&term);
        assert!(
            !text.contains("(3 due)"),
            "old single total survives:\n{text}"
        );
    }

    #[test]
    fn picker_marks_the_selected_row_with_a_rail() {
        // Regression: reverse-video alone was invisible on some terminals; the
        // replacement cue must be a printed glyph that moves with the selection.
        let mut a = app_with(vec![some_card(1)]);
        let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("\u{258e} All due"),
            "rail should mark All due:\n{text}"
        );

        a.handle(Action::ScrollDown).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("\u{258e}"), "rail lost after moving:\n{text}");
        assert!(
            !text.contains("\u{258e} All due"),
            "rail did not move:\n{text}"
        );
    }

    #[test]
    fn the_selected_row_gets_the_selected_tint_and_the_others_the_panel_tint() {
        let mut a = app_with(vec![]);
        let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let theme = a.theme().clone();
        let buf = term.backend().buffer();
        // Row 6 is `All due` (selected), row 8 the one deck row.
        assert_eq!(buf[(30, 6)].bg, theme.selected.bg.unwrap());
        assert_eq!(buf[(30, 8)].bg, theme.surface.bg.unwrap());
        assert_ne!(
            theme.selected.bg, theme.surface.bg,
            "the selection would be invisible"
        );
    }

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
                // row must fill its area and end with every count digit and
                // the tick slot intact.
                if width as usize >= RAIL_W + COUNTS_W + TICK_W {
                    assert_eq!(n, width as usize, "row does not fill width {width}");
                    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
                    assert!(
                        text.ends_with("12345  678 9012  \u{2713} "),
                        "counts truncated at width {width}: {text:?}"
                    );
                }
            }
            let n = picker_summary_line((12345, 678, 9012), width, &theme).width();
            assert!(n <= width as usize, "summary at width {width}: {n} cells");
            let n = picker_header_line(width, &theme).width();
            assert!(n <= width as usize, "header at width {width}: {n} cells");
        }
    }

    #[test]
    fn narrow_deck_row_keeps_the_name_over_the_counts() {
        // Regression: at inner widths too small for the count columns the row
        // rendered as three cells — margin, rail, margin — so the whole deck
        // list went blank under a header that still named the columns. The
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
        for width in 4u16..(RAIL_W + COUNTS_W + TICK_W) as u16 {
            let line = deck_row_line(&row, false, width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                line.width() <= width as usize,
                "row overflows at width {width}: {text:?}"
            );
            assert!(
                line.width() > RAIL_W,
                "nothing but the rail at width {width}: {text:?}"
            );
            // The leaf cannot fit any of these widths, so every row here is a
            // cut and every cut must read as one.
            if width >= 5 {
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
        // right-hand end — the ✓ slot and the tail of the `due` column, i.e.
        // a wrong number. Japanese decks are this tool's whole point.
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
        for width in (RAIL_W + COUNTS_W + TICK_W) as u16..=80 {
            let line = deck_row_line(&row, false, width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert_eq!(
                line.width(),
                width as usize,
                "CJK row is {} cells at width {width}: {text:?}",
                line.width()
            );
            assert!(
                text.ends_with("   12  345 6789  \u{2713} "),
                "counts clipped by a wide name at width {width}: {text:?}"
            );
        }
    }

    #[test]
    fn picker_summary_row_sums_the_collection() {
        // Two roots: the summary must show the collection's totals, not either
        // deck's own numbers, and not the first root it happened to see.
        let mut a = picker_app(vec![
            DeckStat {
                deck_id: 1,
                name: "Spanish".into(),
                new_count: 1,
                learn_count: 2,
                review_count: 3,
            },
            DeckStat {
                deck_id: 2,
                name: "Rubik".into(),
                new_count: 4,
                learn_count: 5,
                review_count: 6,
            },
        ]);
        let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("NEW 5") && text.contains("LRN 7") && text.contains("DUE 9"),
            "collection totals missing:\n{text}"
        );
    }
}
