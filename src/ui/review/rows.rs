//! The review screen's rows: the header (breadcrumb and queue chips), the
//! progress hairline, the card's footer, the compact merge of those, the
//! question recap, the deck breadcrumb, and the grade and reveal pills.

use super::layout::PILL_ROWS;
use crate::render::Theme;
use crate::ui::chrome::{queue_chips, split_row, PANEL_LEFT, RAIL};
use crate::ui::text::{cell_width, clamp_spans, cut_to_cells, progress_cells};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use std::collections::HashSet;

/// Header row: the card's deck as a breadcrumb on the left, Anki's three queue
/// counts on the right as raised chips. The counts are a fixed-width fact, so
/// the breadcrumb gets whatever is left over and is clamped to it.
///
/// The roomy layout only: compact merges the header with the progress into
/// [`compact_line`], which has the state word and the card type to carry too.
pub(super) fn header_line(
    deck: &str,
    queue: (u32, u32, u32),
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    /// Indent that lines the breadcrumb up with the card's body text.
    const INDENT: usize = PANEL_LEFT as usize;
    /// A breadcrumb cut below this says nothing, so the chips stand down
    /// before it is squeezed past it.
    const MIN_CRUMB: usize = 8;

    let chips = queue_chips(queue, theme);
    let chips_w: usize = chips.iter().map(|s| s.width()).sum();
    let width = width as usize;
    // All or nothing: a clamped count run would render "DUE 33" as "DUE 3",
    // and a wrong number is worse than an absent one.
    let chips = if width >= INDENT + chips_w + 2 + MIN_CRUMB {
        chips
    } else {
        Vec::new()
    };
    let budget = width.saturating_sub(INDENT + if chips.is_empty() { 0 } else { chips_w + 2 });
    let mut crumb: Vec<Span<'static>> = Vec::new();
    for (i, (current, name)) in breadcrumb(deck, budget).into_iter().enumerate() {
        if i > 0 {
            crumb.push(Span::styled(" \u{203a} ", theme.dim));
        }
        crumb.push(Span::styled(
            name,
            if current { theme.bold } else { theme.dim },
        ));
    }
    let mut left = vec![Span::raw(" ".repeat(INDENT))];
    left.extend(clamp_spans(crumb, budget));
    split_row(left, chips, width as u16)
}

/// The progress hairline: a filled `━` in the accent over a `─` track, the
/// whole width of the column. An unknown total (`0`) shows an empty track
/// rather than a full one.
pub(super) fn hairline(reviewed: u32, total: u32, width: u16, theme: &Theme) -> Line<'static> {
    let (fill, track) = progress_cells(reviewed, total, width);
    Line::from(vec![
        Span::styled("\u{2501}".repeat(fill as usize), theme.accent),
        Span::styled("\u{2500}".repeat(track as usize), theme.rule),
    ])
}

/// The card's footer, right-aligned: `n/total` and the session clock. An
/// unknown total (`0`) drops the `/total` rather than claiming `n/0`.
///
/// The clock is the first thing to stand down and then the count itself,
/// rather than being clamped: `12/4` for `12/40` is a wrong number, where an
/// absent count is only a missing one.
pub(super) fn card_footer_line(
    reviewed: u32,
    total: u32,
    elapsed: &str,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let count = if total == 0 {
        reviewed.to_string()
    } else {
        format!("{reviewed}/{total}")
    };
    let width = width as usize;
    let count_w = cell_width(&count);
    if count_w > width {
        return Line::default();
    }
    let clock_run = 3 + cell_width(elapsed);
    let clock = count_w + clock_run <= width;
    let run = count_w + if clock { clock_run } else { 0 };
    let mut spans = vec![
        Span::raw(" ".repeat(width - run)),
        Span::styled(reviewed.to_string(), theme.dim),
    ];
    if total > 0 {
        spans.push(Span::styled(format!("/{total}"), theme.dim));
    }
    if clock {
        spans.push(Span::styled(format!("   {elapsed}"), theme.dim));
    }
    Line::from(spans)
}

/// Compact mode's one merged row:
///
/// ```text
///  ANSWER  2.2 - Taste  ·  cloze 2/3  ·  12/40  ▰▰▱▱▱▱   1:19
/// ```
///
/// With no card panel to carry the state word or the card type, and no second
/// row left to carry the progress, everything the roomy layout spreads over
/// the header, the hairline and the card's header and footer arrives here.
///
/// The deck name is the elastic part, truncated from the left by
/// [`breadcrumb`] like the roomy header's. Everything else is reserved
/// ahead of it and stands down in turn once the name would be squeezed past
/// legibility: the clock first, then the gauge, which is a shape rather than
/// a measurement, then the chip. The count run is never cut -- `12/4` for
/// `12/40` is a wrong number, where an absent count is only a missing one.
pub(super) fn compact_line(
    state: Span<'static>,
    deck: &str,
    chip: &str,
    progress: (u32, u32),
    elapsed: &str,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    /// Cells in the `  ·  ` connective between this row's segments.
    const SEP: usize = 5;
    /// A deck name cut below this says nothing, so everything optional stands
    /// down before the name is squeezed past it.
    const MIN_DECK: usize = 8;
    /// The compact gauge is a glance, not the roomy layout's full-width
    /// hairline: the row has five other things to carry.
    const GAUGE: usize = 8;

    let (reviewed, total) = progress;
    let count = if total == 0 {
        reviewed.to_string()
    } else {
        format!("{reviewed}/{total}")
    };
    let width = width as usize;
    let count_w = cell_width(&count);
    // The mandatory run: leading margin, state word, the `  ·  ` before the
    // count, the count itself, and the trailing margin.
    let fixed = 1 + state.width() + 2 + SEP + count_w + 1;
    let mut chip_run = SEP + cell_width(chip);
    let mut gauge_run = 2 + GAUGE;
    let mut clock_run = 2 + cell_width(elapsed);
    if fixed + chip_run + gauge_run + clock_run + MIN_DECK > width {
        clock_run = 0;
    }
    if fixed + chip_run + gauge_run + MIN_DECK > width {
        gauge_run = 0;
    }
    if fixed + chip_run + MIN_DECK > width {
        chip_run = 0;
    }

    let mut spans = vec![Span::raw(" "), state, Span::raw("  ")];
    let mut used: usize = spans.iter().map(|s| s.width()).sum();
    let budget = width.saturating_sub(fixed + chip_run + gauge_run + clock_run);
    let mut crumb: Vec<Span<'static>> = Vec::new();
    for (i, (current, name)) in breadcrumb(deck, budget).into_iter().enumerate() {
        if i > 0 {
            crumb.push(Span::styled(" \u{203a} ", theme.dim));
        }
        crumb.push(Span::styled(
            name,
            if current { theme.bold } else { theme.dim },
        ));
    }
    // Re-measured, not assumed: `breadcrumb` keeps an over-long leaf on
    // purpose, and a wide character dropped at the cut boundary can leave the
    // name a cell short of its budget.
    let crumb = clamp_spans(crumb, budget);
    used += crumb.iter().map(|s| s.width()).sum::<usize>();
    spans.extend(crumb);
    if chip_run > 0 {
        spans.push(Span::styled("  \u{b7}  ", theme.dim));
        spans.push(Span::styled(chip.to_string(), theme.dim));
        used += chip_run;
    }
    // Strict, because the trailing margin is the cell past the count run.
    if used + SEP + count_w < width {
        spans.push(Span::styled("  \u{b7}  ", theme.dim));
        spans.push(Span::styled(reviewed.to_string(), theme.bold));
        if total > 0 {
            spans.push(Span::styled(format!("/{total}"), theme.dim));
        }
        used += SEP + count_w;
        if gauge_run > 0 {
            let (fill, rest) = progress_cells(reviewed, total, GAUGE as u16);
            spans.push(Span::raw("  "));
            spans.push(Span::styled("\u{25b0}".repeat(fill as usize), theme.accent));
            spans.push(Span::styled("\u{25b1}".repeat(rest as usize), theme.rule));
            used += gauge_run;
        }
        if clock_run > 0 {
            // The clock is right-aligned, so whatever the elastic name gave
            // back lands in the fill in front of it.
            spans.push(Span::raw(
                " ".repeat(width - used - cell_width(elapsed) - 1),
            ));
            spans.push(Span::styled(elapsed.to_string(), theme.dim));
            spans.push(Span::raw(" "));
        }
    }
    Line::from(clamp_spans(spans, width))
}

/// The question, reduced to one dim line to head the answer: the first line
/// carrying any text that the answer does not already show.
///
/// Rendered HTML routinely opens with a blank line, and a blank recap would
/// read as the question having been thrown away. Many templates also open
/// *both* sides with the same chip header or title; recapping it directly
/// above an answer that starts with it would print it twice, so a question
/// line the back already repeats is not a recap -- the next one, the
/// sentence the answer fills in, is. `None` when the answer repeats every line
/// of the question, which is then already on screen.
pub(super) fn recap_line(
    front: &Text<'static>,
    back: &Text<'static>,
    width: u16,
    theme: &Theme,
) -> Option<Line<'static>> {
    let plain = |l: &Line<'static>| -> String {
        l.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
            .trim()
            .to_string()
    };
    let shown: HashSet<String> = back.lines.iter().map(plain).collect();
    let text = front
        .lines
        .iter()
        .map(plain)
        .find(|s| !s.is_empty() && !shown.contains(s))?;
    let width = width as usize;
    let out = if cell_width(&text) <= width {
        text
    } else if width >= 3 {
        format!("{} \u{2026}", cut_to_cells(&text, width - 2))
    } else {
        cut_to_cells(&text, width)
    };
    Some(Line::from(Span::styled(out, theme.dim)))
}

/// Splits a `::`-qualified deck path into breadcrumb segments, flagging the
/// last one as the current deck. When the joined form would exceed `width`,
/// leading segments are dropped and replaced by a single `…` segment: the
/// deepest name is the informative one, so truncation eats ancestors first.
pub(super) fn breadcrumb(deck: &str, width: usize) -> Vec<(bool, String)> {
    let parts: Vec<&str> = deck.split("::").collect();
    let sep = 3; // " › "
    let joined = |from: usize| -> usize {
        parts[from..].iter().copied().map(cell_width).sum::<usize>()
            + sep * (parts.len() - from).saturating_sub(1)
    };
    let mut from = 0;
    // Keep dropping ancestors while the rest still does not fit, but never
    // drop the deepest segment: an over-long leaf is shown in full and the
    // caller's fill absorbs it.
    while from + 1 < parts.len() && joined(from) + if from > 0 { 1 + sep } else { 0 } > width {
        from += 1;
    }
    let mut out: Vec<(bool, String)> = Vec::with_capacity(parts.len() - from + 1);
    if from > 0 {
        out.push((false, "\u{2026}".to_string()));
    }
    let last = parts.len() - 1;
    for (i, part) in parts.iter().enumerate().skip(from) {
        out.push((i == last, (*part).to_string()));
    }
    out
}

/// One row of grade choices: bold coloured key, coloured label, dim interval.
/// Draws exactly `buttons` entries — Anki's v3 scheduler is usually 4, but a
/// card may offer fewer, and answering a button that does not exist is an
/// error.
pub(super) fn grade_row(buttons: usize, intervals: &[String], theme: &Theme) -> Line<'static> {
    const LABELS: [&str; 4] = ["again", "hard", "good", "easy"];
    let mut spans = vec![Span::raw("  ")];
    for (i, label) in LABELS.iter().take(buttons.min(4)).enumerate() {
        if i > 0 {
            spans.push(Span::raw("    "));
        }
        spans.push(Span::styled(
            (i + 1).to_string(),
            theme.grades[i].add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::raw(" "));
        spans.push(Span::styled((*label).to_string(), theme.grades[i]));
        if let Some(interval) = intervals.get(i) {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(interval.clone(), theme.dim));
        }
    }
    Line::from(spans)
}

/// One row of a pill: the rail, then `content` centred over the raised tint
/// in the remaining `width - 1` cells.
fn pill_row(
    content: Vec<Span<'static>>,
    rail: Style,
    width: usize,
    theme: &Theme,
) -> Vec<Span<'static>> {
    if width == 0 {
        return Vec::new();
    }
    let inner = width - 1;
    let content = clamp_spans(content, inner);
    let content_w: usize = content.iter().map(|s| s.width()).sum();
    let left = (inner - content_w) / 2;
    let right = inner - content_w - left;
    let mut out = vec![
        Span::styled(RAIL, theme.raised.patch(rail)),
        Span::styled(" ".repeat(left), theme.raised),
    ];
    // The tint goes under each span's own colour, which outranks the tint's.
    out.extend(
        content
            .into_iter()
            .map(|s| Span::styled(s.content, theme.raised.patch(s.style))),
    );
    out.push(Span::styled(" ".repeat(right), theme.raised));
    out
}

/// Three rows of grade pills across `width`, one per button the card offers:
/// a rail in the grade's colour, `key  LABEL` over the interval it would
/// schedule. Draws exactly `buttons` pills, as [`grade_row`] does.
pub(super) fn grade_pills(
    buttons: usize,
    intervals: &[String],
    width: u16,
    theme: &Theme,
) -> Vec<Line<'static>> {
    const LABELS: [&str; 4] = ["AGAIN", "HARD", "GOOD", "EASY"];
    const GAP: usize = 2;
    let n = buttons.min(4);
    if n == 0 {
        return vec![Line::default(); PILL_ROWS as usize];
    }
    let width = width as usize;
    // Every cell of `width` belongs to a pill or a gap, so the row stands
    // flush with the card above it on both edges. The cells a whole division
    // leaves over go to the first pills, one each.
    let room = width.saturating_sub(GAP * (n - 1));
    let (base, extra) = (room / n, room % n);
    let pill_w = |i: usize| base + usize::from(i < extra);
    (0..PILL_ROWS as usize)
        .map(|row| {
            let mut spans = Vec::new();
            for i in 0..n {
                if i > 0 {
                    spans.push(Span::raw(" ".repeat(GAP)));
                }
                let grade = theme.grades[i];
                let content = match row {
                    1 => vec![
                        Span::styled((i + 1).to_string(), grade.add_modifier(Modifier::BOLD)),
                        Span::raw("  "),
                        Span::styled(LABELS[i], grade.add_modifier(Modifier::BOLD)),
                    ],
                    2 => intervals
                        .get(i)
                        .map(|interval| vec![Span::raw(interval.clone())])
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                spans.extend(pill_row(content, grade, pill_w(i), theme));
            }
            Line::from(spans)
        })
        .collect()
}

/// The front's single full-width pill: the key that turns the card over and
/// what it does, in the accent that marks a question.
pub(super) fn reveal_pill(
    key: &str,
    action: &str,
    width: u16,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let rows = [
        Vec::new(),
        vec![
            Span::styled(key.to_uppercase(), theme.key),
            Span::raw("  "),
            Span::styled(action.to_uppercase(), theme.bold),
        ],
        Vec::new(),
    ];
    rows.into_iter()
        .map(|content| Line::from(pill_row(content, theme.state, width as usize, theme)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_deck_path_cannot_clip_the_header_counts() {
        // Same mis-measure on the review header, where the breadcrumb is
        // the elastic part and the queue counts are the fact.
        let theme = Theme::default();
        let deck = "\u{65e5}\u{672c}\u{8a9e}::\u{8a9e}\u{5f59}::N1 \u{6f22}\u{5b57}";
        for width in 1u16..=80 {
            let line = header_line(deck, (4, 3, 33), width, &theme);
            assert!(
                line.width() <= width as usize,
                "header is {} cells at width {width}",
                line.width()
            );
        }
        let line = header_line(deck, (4, 3, 33), 60, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            text.contains("DUE 33"),
            "count tail clipped by a wide deck name: {text:?}"
        );
        assert!(
            text.contains("\u{6f22}\u{5b57}"),
            "deepest breadcrumb segment lost: {text:?}"
        );
    }

    #[test]
    fn breadcrumb_keeps_the_deepest_segment_when_truncated() {
        let deck = "Word Skills::02 - SENSES::2.2 - Taste";
        let segs = breadcrumb(deck, 24);
        let rendered: String = segs
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join(" \u{203a} ");
        assert!(rendered.chars().count() <= 24, "overflows: {rendered:?}");
        assert!(
            rendered.contains("2.2 - Taste"),
            "deepest lost: {rendered:?}"
        );
        assert!(
            rendered.starts_with('\u{2026}'),
            "not left-truncated: {rendered:?}"
        );
        assert!(
            segs.last().unwrap().0,
            "last segment must be flagged current"
        );
    }

    #[test]
    fn breadcrumb_is_untouched_when_it_fits() {
        let segs = breadcrumb("Spanish::Verbs", 40);
        assert_eq!(
            segs,
            vec![(false, "Spanish".to_string()), (true, "Verbs".to_string())]
        );
    }

    #[test]
    fn breadcrumb_of_a_single_segment_is_current() {
        assert_eq!(
            breadcrumb("Spanish", 40),
            vec![(true, "Spanish".to_string())]
        );
    }

    #[test]
    fn grade_row_renders_one_entry_per_button() {
        let theme = Theme::default();
        let intervals: Vec<String> = ["10m", "1d", "3d", "6d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let line = grade_row(4, &intervals, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        for label in ["again", "hard", "good", "easy"] {
            assert!(text.contains(label), "missing {label}: {text:?}");
        }
        assert!(text.contains("10m") && text.contains("6d"));
        assert!(
            text.chars().count() <= 80,
            "grade row overflows 80: {text:?}"
        );
    }

    #[test]
    fn grade_row_honours_a_three_button_card() {
        let theme = Theme::default();
        let intervals: Vec<String> = ["1m", "10m", "1d"].iter().map(|s| s.to_string()).collect();
        let line = grade_row(3, &intervals, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            !text.contains("easy"),
            "4th button drawn on a 3-button card: {text:?}"
        );
        assert!(text.contains("good"));
    }

    #[test]
    fn grade_row_tolerates_missing_intervals() {
        let theme = Theme::default();
        let line = grade_row(4, &[], &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("again") && text.contains("easy"));
    }

    #[test]
    fn header_line_never_overflows_a_narrow_area() {
        // `breadcrumb` pushes its `…` segment unconditionally, so at width 14
        // it still returns the 15-cell "… › 2.2 - Taste". The header must
        // clamp what it renders rather than trust that budget was honoured.
        let theme = Theme::default();
        let deck = "Word Skills::02 - SENSES::2.2 - Taste";
        for width in 1u16..=80 {
            let line = header_line(deck, (4, 3, 33), width, &theme);
            let cells = line.width();
            assert!(
                cells <= width as usize,
                "header is {cells} cells at width {width}"
            );
            // A count run that is drawn must be drawn whole: "DUE 3" for a
            // deck with 33 due is a lie, where no counts at all is not.
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            if text.contains("DUE ") {
                assert!(
                    text.contains("NEW 4") && text.contains("LRN 3") && text.contains("DUE 33"),
                    "counts truncated at width {width}: {text:?}"
                );
            }
        }
    }

    #[test]
    fn the_compact_row_never_overflows_and_never_cuts_its_count() {
        // The merged row carries the most of any row in the app -- state word,
        // deck, chip, count, gauge and clock -- so it is the one most likely
        // to run long. A CJK deck name doubles the cells the name costs and a
        // stock model name plus the type-in marker is 36 more, at every width.
        let theme = Theme::default();
        // Digit-free, so every digit the row prints comes from the count or
        // the clock and a cut one is visible in isolation.
        let deck =
            "\u{65e5}\u{672c}\u{8a9e}::\u{8a9e}\u{5f59}::\u{6f22}\u{5b57}\u{306e}\u{8aad}\u{307f}";
        let chip = "basic (type in the answer) \u{b7} type-in";
        for width in 1u16..=120 {
            for state in ["QUESTION", "ANSWER"] {
                let line = compact_line(
                    Span::styled(state, theme.state),
                    deck,
                    chip,
                    (12, 40),
                    "1:19",
                    width,
                    &theme,
                );
                let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
                assert!(
                    line.width() <= width as usize,
                    "compact row is {} cells at width {width}: {text:?}",
                    line.width()
                );
                let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
                assert!(
                    matches!(digits.as_str(), "" | "1240" | "1240119"),
                    "a number was cut at width {width}: {text:?} left {digits:?}"
                );
                // The gauge is reserved before the elastic deck name, so a
                // gauge that is drawn is drawn whole. Letting it be clamped
                // instead would leave a two-cell stub that reads as a glyph
                // rather than a track.
                let gauge = text
                    .chars()
                    .filter(|c| *c == '\u{25b0}' || *c == '\u{25b1}')
                    .count();
                assert!(
                    gauge == 0 || gauge == 8,
                    "partial gauge ({gauge} cells) at width {width}: {text:?}"
                );
            }
        }
    }

    #[test]
    fn the_compact_row_carries_the_whole_design_frame() {
        // The state word, the deck, the chip, the count, the gauge and the
        // clock, in that order, on one row.
        let theme = Theme::default();
        let line = compact_line(
            Span::styled("ANSWER", theme.state),
            "Word Skills::02 - SENSES::2.2 - Taste",
            "cloze 2/3",
            (12, 40),
            "1:19",
            80,
            &theme,
        );
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(
            line.width(),
            80,
            "merged row does not fill its area: {text:?}"
        );
        assert!(
            text.starts_with(" ANSWER  \u{2026} \u{203a} 02 - SENSES \u{203a} 2.2 - Taste  \u{b7}  cloze 2/3  \u{b7}  12/40  \u{25b0}\u{25b0}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}"),
            "merged row is not the design's row: {text:?}"
        );
        assert!(text.ends_with("1:19 "), "clock not right-aligned: {text:?}");
    }

    #[test]
    fn the_card_footer_stands_its_numbers_down_rather_than_truncate_them() {
        // At width 8 the clock read `1:1` for 1:19, and at 4 the count read
        // `12/4` for 12/40.
        let theme = Theme::default();
        for width in 1u16..=60 {
            let line = card_footer_line(12, 40, "1:19", width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                line.width() <= width as usize,
                "row is {} cells at width {width}: {text:?}",
                line.width()
            );
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            assert!(
                matches!(digits.as_str(), "" | "1240" | "1240119"),
                "a number was cut at width {width}: {text:?} left {digits:?}"
            );
            // Right-aligned: whatever is drawn ends on the last cell.
            if !digits.is_empty() {
                assert_eq!(line.width(), width as usize, "ragged right at {width}");
            }
        }
    }

    #[test]
    fn the_hairline_fills_its_width_in_proportion_to_progress() {
        let theme = Theme::default();
        let line = hairline(12, 40, 20, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(
            text,
            format!("{}{}", "\u{2501}".repeat(6), "\u{2500}".repeat(14))
        );
        // An unknown total claims no progress.
        let line = hairline(3, 0, 20, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "\u{2500}".repeat(20));
    }

    fn text_of(lines: &[&str]) -> Text<'static> {
        Text::from(
            lines
                .iter()
                .map(|l| Line::from(l.to_string()))
                .collect::<Vec<_>>(),
        )
    }

    fn line_text(line: &Line<'_>) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn the_recap_skips_a_header_the_answer_repeats_and_keeps_the_question() {
        // Templates open both sides with the same chip header; recapping it
        // above an answer that starts with it says the title twice.
        let theme = Theme::default();
        let front = text_of(&["[3.2] [Reactions]", "", "I was [...] by this."]);
        let back = text_of(&["[3.2] [Reactions]", "I was bored by this."]);
        let recap = recap_line(&front, &back, 80, &theme).expect("the blanked sentence recaps");
        assert_eq!(line_text(&recap), "I was [...] by this.");
    }

    #[test]
    fn the_recap_is_dropped_when_the_answer_repeats_every_question_line() {
        let theme = Theme::default();
        let front = text_of(&["HEADER", "What is it?"]);
        let back = text_of(&["  HEADER", "What is it?", "An answer."]);
        assert!(recap_line(&front, &back, 80, &theme).is_none());
    }

    #[test]
    fn the_recap_still_truncates_a_long_question_to_its_width() {
        let theme = Theme::default();
        let front = text_of(&["a question that is much longer than the room it has"]);
        let back = text_of(&["an answer"]);
        let recap = recap_line(&front, &back, 20, &theme).unwrap();
        assert!(recap.width() <= 20, "{} cells", recap.width());
        assert!(line_text(&recap).ends_with('\u{2026}'));
    }

    #[test]
    fn grade_pills_fill_the_width_and_carry_label_over_interval() {
        let theme = Theme::default();
        let intervals: Vec<String> = ["10m", "1d", "3d", "6d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        for width in [50u16, 80, 88, 121] {
            let rows = grade_pills(4, &intervals, width, &theme);
            assert_eq!(rows.len(), 3);
            let text: Vec<String> = rows
                .iter()
                .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
                .collect();
            for (row, line) in rows.iter().enumerate() {
                // Flush with the card above it on both edges: a row that
                // stops short reads as misaligned with the panel.
                assert_eq!(line.width(), width as usize, "row {row} at {width}");
            }
            for label in ["AGAIN", "HARD", "GOOD", "EASY"] {
                assert!(
                    text[1].contains(label),
                    "{label} missing at {width}: {:?}",
                    text[1]
                );
            }
            for interval in ["10m", "1d", "3d", "6d"] {
                assert!(
                    text[2].contains(interval),
                    "{interval} missing at {width}: {:?}",
                    text[2]
                );
            }
        }
    }

    #[test]
    fn grade_pills_honour_a_three_button_card_and_missing_intervals() {
        let theme = Theme::default();
        let rows = grade_pills(3, &[], 80, &theme);
        let label_row: String = rows[1].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(label_row.contains("GOOD"));
        assert!(
            !label_row.contains("EASY"),
            "4th pill drawn on a 3-button card: {label_row:?}"
        );
    }

    #[test]
    fn the_reveal_pill_names_its_key_and_action_across_the_width() {
        let theme = Theme::default();
        let rows = reveal_pill("space", "show answer", 60, &theme);
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter().all(|l| l.width() == 60),
            "pill must fill its width"
        );
        let mid: String = rows[1].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            mid.contains("SPACE") && mid.contains("SHOW ANSWER"),
            "{mid:?}"
        );
    }
}
