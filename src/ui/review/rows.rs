//! The review screen's rows: the roomy status and progress pair, their
//! compact merge, the question recap, the deck breadcrumb, and the grade
//! buttons.

use crate::render::Theme;
use crate::ui::text::{cell_width, clamp_spans, cut_to_cells, progress_cells};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};

/// Status row: the card's deck as a breadcrumb on the left, Anki's three queue
/// counts on the right. The counts are a fixed-width fact, so the breadcrumb
/// gets whatever is left over and is clamped to it.
///
/// The roomy layout only: compact merges this row with the progress row into
/// [`compact_line`], which has the state word and the card type to carry too.
pub(super) fn status_line(
    deck: &str,
    queue: (u32, u32, u32),
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let (new, learn, review) = queue;
    let counts_len = cell_width(&format!("new {new} \u{b7} lrn {learn} \u{b7} due {review}"));
    let width = width as usize;
    let mut spans = vec![Span::raw("  ")];
    let mut used = 2;
    let budget = width.saturating_sub(used + counts_len + 4);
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
    let crumb = clamp_spans(crumb, budget);
    used += crumb.iter().map(|s| s.width()).sum::<usize>();
    spans.extend(crumb);
    // All or nothing: a clamped count run would render "due 33" as "due 3",
    // and a wrong number is worse than an absent one.
    if width >= used + counts_len + 2 {
        spans.push(Span::raw(" ".repeat(width - used - counts_len - 2)));
        spans.push(Span::styled("new ", theme.dim));
        spans.push(Span::styled(new.to_string(), theme.queue_new));
        spans.push(Span::styled(" \u{b7} lrn ", theme.dim));
        spans.push(Span::styled(learn.to_string(), theme.queue_learn));
        spans.push(Span::styled(" \u{b7} due ", theme.dim));
        spans.push(Span::styled(review.to_string(), theme.queue_review));
        spans.push(Span::raw("  "));
    }
    Line::from(clamp_spans(spans, width))
}

/// Progress row: a filled hairline over a grey track, then `n/total` and the
/// session clock. An unknown total (`0`) drops the `/total` rather than
/// claiming `n/0`.
///
/// The bar is the elastic part, and once it has shrunk to nothing the clock
/// and then the count itself stand down rather than being clamped: `12/4` for
/// `12/40` is a wrong number, where an absent count is only a missing one.
pub(super) fn progress_line(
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
    // Two cells of margin, three between the bar and the count.
    let count_run = 2 + 3 + cell_width(&count);
    let clock_run = 3 + cell_width(elapsed);
    let count_fits = count_run <= width;
    let clock_fits = count_run + clock_run <= width;
    let bar = if count_fits {
        width - count_run - if clock_fits { clock_run } else { 0 }
    } else {
        // Nothing to report, so the row is all track: a bar with no number
        // still says how far along the session is.
        width.saturating_sub(2)
    } as u16;
    let mut spans = vec![Span::raw("  ")];
    if bar > 0 {
        let (fill, track) = progress_cells(reviewed, total, bar);
        spans.push(Span::styled(
            "\u{2501}".repeat(fill as usize),
            theme.type_good,
        ));
        spans.push(Span::styled("\u{254c}".repeat(track as usize), theme.rule));
    }
    if count_fits {
        spans.push(Span::raw("   "));
        spans.push(Span::styled(reviewed.to_string(), theme.bold));
        if total > 0 {
            spans.push(Span::styled(format!("/{total}"), theme.dim));
        }
        if clock_fits {
            spans.push(Span::styled(format!("   {elapsed}"), theme.dim));
        }
    }
    Line::from(clamp_spans(spans, width))
}

/// Compact mode's one merged row, as the design's compact frame draws it:
///
/// ```text
///  answer  2.2 - Taste  ·  cloze 2/3  ·  12/40  ▰▰▱▱▱▱   1:19
/// ```
///
/// The dissolved card frame can no longer carry the state word or the card
/// type, and there is no second row left to carry the progress, so everything
/// the design says survives inline arrives here.
///
/// The deck name is the elastic part, truncated from the left by
/// [`breadcrumb`] like the roomy status row's. Everything else is reserved
/// ahead of it and stands down in turn once the name would be squeezed past
/// legibility: the clock first (the design's compact list does not even name
/// it), then the gauge, which is a shape rather than a measurement, then the
/// chip. The count run is never cut -- `12/4` for `12/40` is a wrong number,
/// where an absent count is only a missing one.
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
            spans.push(Span::styled(
                "\u{25b0}".repeat(fill as usize),
                theme.type_good,
            ));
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

/// The question, reduced to one dim line to head the answer. The first line
/// carrying any text wins: rendered HTML routinely opens with a blank line,
/// and a blank recap would read as the question having been thrown away.
pub(super) fn recap_line(front: &Text<'static>, width: u16, theme: &Theme) -> Line<'static> {
    let text = front
        .lines
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        })
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default();
    let text = text.trim();
    let width = width as usize;
    let out = if cell_width(text) <= width {
        text.to_string()
    } else if width >= 3 {
        format!("{} \u{2026}", cut_to_cells(text, width - 2))
    } else {
        cut_to_cells(text, width)
    };
    Line::from(Span::styled(out, theme.dim))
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

/// One row of grade choices: underlined key, coloured label, dim interval.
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
            theme.grades[i].add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_deck_path_cannot_clip_the_status_counts() {
        // Same mis-measure on the review status row, where the breadcrumb is
        // the elastic part and the queue counts are the fact.
        let theme = Theme::default();
        let deck = "\u{65e5}\u{672c}\u{8a9e}::\u{8a9e}\u{5f59}::N1 \u{6f22}\u{5b57}";
        for width in 1u16..=80 {
            let line = status_line(deck, (4, 3, 33), width, &theme);
            assert!(
                line.width() <= width as usize,
                "status row is {} cells at width {width}",
                line.width()
            );
        }
        let line = status_line(deck, (4, 3, 33), 60, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            text.contains("due 33"),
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
    fn status_line_never_overflows_a_narrow_area() {
        // `breadcrumb` pushes its `…` segment unconditionally, so at width 14
        // it still returns the 15-cell "… › 2.2 - Taste". The status row must
        // clamp what it renders rather than trust that budget was honoured.
        let theme = Theme::default();
        let deck = "Word Skills::02 - SENSES::2.2 - Taste";
        for width in 1u16..=80 {
            let line = status_line(deck, (4, 3, 33), width, &theme);
            let cells = line.width();
            assert!(
                cells <= width as usize,
                "status row is {cells} cells at width {width}"
            );
            // A count run that is drawn must be drawn whole: "due 3" for a
            // deck with 33 due is a lie, where no counts at all is not.
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            if text.contains("due ") {
                assert!(
                    text.contains("new 4 \u{b7} lrn 3 \u{b7} due 33"),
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
            for state in ["question", "answer"] {
                let line = compact_line(
                    Span::styled(state, theme.state_front),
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
        // Wireframe frame 4: the state word, the deck, the chip, the count,
        // the gauge and the clock, in that order, on one row.
        let theme = Theme::default();
        let line = compact_line(
            Span::styled("answer", theme.state_back),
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
            text.starts_with(" answer  \u{2026} \u{203a} 02 - SENSES \u{203a} 2.2 - Taste  \u{b7}  cloze 2/3  \u{b7}  12/40  \u{25b0}\u{25b0}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}"),
            "merged row is not the design's row: {text:?}"
        );
        assert!(text.ends_with("1:19 "), "clock not right-aligned: {text:?}");
    }

    #[test]
    fn the_progress_row_stands_its_numbers_down_rather_than_truncate_them() {
        // Same shape once the hairline saturates: at width 16 the clock read
        // `1:1` for 1:19, and at 9 the count read `12/4` for 12/40.
        let theme = Theme::default();
        for width in 1u16..=60 {
            let line = progress_line(12, 40, "1:19", width, &theme);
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
            // With both runs drawn the bar is what absorbs the slack, so the
            // row still fills its area rather than leaving a ragged right.
            if digits == "1240119" {
                assert_eq!(
                    line.width(),
                    width as usize,
                    "row does not fill width {width}"
                );
            }
        }
    }
}
