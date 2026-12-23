//! The review screen's rows: the header (breadcrumb and queue counts), the
//! outline's bottom edge with the progress on it, the compact merge of those,
//! the question recap, the deck breadcrumb, and the grade buttons.

use crate::render::{RenderedSide, Theme, RULE_SENTINEL, TABLE_SENTINEL, TYPE_SENTINEL};
use crate::ui::chrome::{button, split_row, GRADES};
use crate::ui::text::{cell_width, clamp_spans, cut_to_cells, progress_cells};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};

/// Anki's three queue counts, `new 29  lrn 6  due 0`: dim words, and numbers in
/// their queue's colour unless there is nothing in it.
fn queue_counts(counts: (u32, u32, u32), theme: &Theme) -> Vec<Span<'static>> {
    [
        ("new ", counts.0, theme.queue_new),
        ("  lrn ", counts.1, theme.queue_learn),
        ("  due ", counts.2, theme.queue_review),
    ]
    .into_iter()
    .flat_map(|(word, n, hot)| {
        [
            Span::styled(word, theme.dim),
            Span::styled(n.to_string(), if n == 0 { theme.dim } else { hot }),
        ]
    })
    .collect()
}

/// Header row: the card's deck as a breadcrumb on the left, Anki's three queue
/// counts on the right. The counts are a fixed-width fact, so the breadcrumb
/// gets whatever is left over and is clamped to it.
///
/// The roomy layout only: compact merges the header with the progress into
/// [`compact_line`], which has the state word and the card type to carry too.
pub(super) fn header_line(
    deck: &str,
    queue: (u32, u32, u32),
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    /// Cells kept clear before the breadcrumb.
    const MARGIN: usize = 1;
    /// A breadcrumb cut below this says nothing, so the counts stand down
    /// before it is squeezed past it.
    const MIN_CRUMB: usize = 8;

    let counts = queue_counts(queue, theme);
    let counts_w: usize = counts.iter().map(|s| s.width()).sum();
    let width = width as usize;
    // All or nothing: a clamped count run would render "due 33" as "due 3",
    // and a wrong number is worse than an absent one.
    let (counts, budget) = if width >= MARGIN + MIN_CRUMB + 2 + counts_w {
        (counts, width - MARGIN - 2 - counts_w)
    } else {
        (Vec::new(), width.saturating_sub(MARGIN))
    };
    let mut left = vec![Span::raw(" ".repeat(MARGIN))];
    left.extend(clamp_spans(crumb_spans(deck, budget, theme), budget));
    split_row(left, counts, width as u16)
}

/// The outline's bottom edge, `width` cells between its corners:
/// `─ 12/35 ━━━━──────── ↓ 14 more ─ 3:20 ─`. The line itself is the progress
/// bar, filled in the accent over a quiet track, and `line` colours the ends the
/// bar does not reach. An unknown total (`0`) claims no progress and drops the
/// `/total`. `below` is how many rows of the card are out of sight under it.
///
/// The clock is the first thing to stand down, then what is below and then the
/// count, rather than being clamped: `12/4` for `12/40` is a wrong number,
/// where an absent count is only a missing one.
pub(super) fn progress_edge(
    (reviewed, total): (u32, u32),
    elapsed: &str,
    below: usize,
    width: u16,
    line: Style,
    theme: &Theme,
) -> Line<'static> {
    /// A bar shorter than this is a dash rather than a proportion.
    const MIN_BAR: usize = 8;

    let count = count_text(reviewed, total);
    let width = width as usize;
    // A line cell at the corner and a space either side.
    let count_run = cell_width(&count) + 3;
    let clock_run = cell_width(elapsed) + 3;
    let more = more_below(below, theme);
    let more_run = more.as_ref().map_or(0, |m| m.width() + 3);
    let count_fits = count_run <= width;
    let more_fits = more_run > 0 && count_run + MIN_BAR + more_run <= width;
    let taken = count_run + if more_fits { more_run } else { 0 };
    let clock_fits = taken + MIN_BAR + clock_run <= width;
    let run = |glyph: &str, n: usize, style: Style| Span::styled(glyph.repeat(n), style);

    let mut spans = Vec::new();
    let mut bar = width;
    if count_fits {
        spans.push(run("\u{2500}", 1, line));
        spans.push(Span::styled(format!(" {count} "), theme.dim));
        bar -= count_run;
    }
    if more_fits {
        bar -= more_run;
    }
    if clock_fits {
        bar -= clock_run;
    }
    let (fill, track) = progress_cells(reviewed, total, bar as u16);
    spans.push(run("\u{2501}", fill as usize, theme.accent));
    spans.push(run("\u{2500}", track as usize, theme.rule));
    if let Some(more) = more.filter(|_| more_fits) {
        spans.extend([Span::raw(" "), more, Span::raw(" ")]);
        spans.push(run("\u{2500}", 1, line));
    }
    if clock_fits {
        spans.push(Span::styled(format!(" {elapsed} "), theme.dim));
        spans.push(run("\u{2500}", 1, line));
    }
    Line::from(spans)
}

/// `↓ 14 more`, or nothing when the card ends on screen.
pub(super) fn more_below(rows: usize, theme: &Theme) -> Option<Span<'static>> {
    (rows > 0).then(|| Span::styled(format!("\u{2193} {rows} more"), theme.key))
}

/// `12/35`, or `12` when the total is unknown (`0`).
fn count_text(reviewed: u32, total: u32) -> String {
    if total == 0 {
        reviewed.to_string()
    } else {
        format!("{reviewed}/{total}")
    }
}

/// Compact mode's one merged row:
///
/// ```text
///  Answer  2.2 - Taste  ·  Cloze Vocab  ·  12/40  ▰▰▱▱▱▱▱▱   1:19
/// ```
///
/// With no outline to carry the state word, the card type or the progress,
/// everything the roomy layout spreads over the header and the outline's two
/// edges arrives here.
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
    /// The compact gauge is a glance, not the roomy layout's full-width bar:
    /// the row has five other things to carry.
    const GAUGE: usize = 8;

    let (reviewed, total) = progress;
    let width = width as usize;
    let count_w = cell_width(&count_text(reviewed, total));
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
    // Re-measured, not assumed: `breadcrumb` keeps an over-long leaf on
    // purpose, and a wide character dropped at the cut boundary can leave the
    // name a cell short of its budget.
    let crumb = clamp_spans(crumb_spans(deck, budget, theme), budget);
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

/// The question, reduced to one dim line to head an answer that does not show
/// it: the first line of it that the answer lacks. `None` when the answer
/// repeats the question, which is then already on screen.
///
/// Many templates open *both* sides with the same header, so a line the back
/// repeats is not a recap. A line with a blank in it is the question, whatever
/// else the front carries, and the back repeats it when it has the same line
/// with the blank filled in.
pub(super) fn recap_line(
    front: &RenderedSide,
    back: &Text<'static>,
    width: u16,
    theme: &Theme,
) -> Option<Line<'static>> {
    let plain = |l: &Line<'static>| -> String {
        let text: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
        text.trim().to_string()
    };
    let shown: Vec<String> = back.lines.iter().map(plain).collect();
    let asked: Vec<String> = front
        .text
        .lines
        .iter()
        .enumerate()
        .filter(|(i, _)| !front.hints.iter().any(|h| h.contains(i)))
        .map(|(_, l)| plain(l))
        .filter(|l| {
            !l.is_empty() && ![RULE_SENTINEL, TYPE_SENTINEL, TABLE_SENTINEL].contains(&l.as_str())
        })
        .collect();
    let is_blank = |l: &&String| front.blanks.iter().any(|b| l.contains(b.as_str()));
    let text = if asked.iter().any(|l| is_blank(&l)) {
        let repeated = |l: &&String| shown.iter().any(|s| fills(l, &front.blanks, s));
        asked.iter().filter(is_blank).find(|l| !repeated(l))?
    } else {
        asked.iter().find(|l| !shown.contains(l))?
    };
    let width = width as usize;
    let out = if cell_width(text) <= width {
        text.clone()
    } else if width >= 3 {
        format!("{} \u{2026}", cut_to_cells(text, width - 2))
    } else {
        cut_to_cells(text, width)
    };
    Some(Line::from(Span::styled(out, theme.dim)))
}

/// Whether `line` is `question` with something in place of each of its
/// `blanks`.
fn fills(question: &str, blanks: &[String], line: &str) -> bool {
    const FILLED: char = '\u{1}';
    let mut question = question.to_string();
    for blank in blanks {
        question = question.replace(blank.as_str(), &FILLED.to_string());
    }
    let mut parts: Vec<&str> = question.split(FILLED).collect();
    let last = parts.pop().unwrap_or_default();
    let mut rest = line;
    for (i, part) in parts.into_iter().enumerate() {
        // The text before the first blank opens the line; after that, a part
        // comes at least a character into what is left, that being the fill.
        let at = if i == 0 {
            rest.starts_with(part).then_some(0)
        } else {
            find_after_first(rest, part)
        };
        let Some(at) = at else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.len() > last.len() && rest.ends_with(last)
}

/// Where `part` is in `text`, past its first character.
fn find_after_first(text: &str, part: &str) -> Option<usize> {
    let skip = text.chars().next()?.len_utf8();
    text[skip..].find(part).map(|at| at + skip)
}

/// [`breadcrumb`] as drawn: the ancestors and the `›` between them dim, the
/// deck itself bold.
fn crumb_spans(deck: &str, width: usize, theme: &Theme) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (i, (current, name)) in breadcrumb(deck, width).into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" \u{203a} ", theme.dim));
        }
        let style = if current { theme.bold } else { theme.dim };
        spans.push(Span::styled(name, style));
    }
    spans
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

/// The grades as buttons, `1 Again <1m`, as many as fit `width` with a cell
/// between them -- whole, or not at all: the intervals stand down first and
/// then the words, because `<1` for `<10m` is a wrong number.
///
/// Draws exactly `buttons` entries -- Anki's v3 scheduler is usually 4, but a
/// card may offer fewer, and answering a button that does not exist is an
/// error.
fn grade_buttons(
    buttons: usize,
    intervals: &[String],
    width: u16,
    theme: &Theme,
) -> Vec<Vec<Span<'static>>> {
    let row = |words: bool, times: bool| -> Vec<Vec<Span<'static>>> {
        (0..buttons.min(GRADES.len()))
            .map(|i| {
                let grade = theme.grades[i];
                let key = grade.add_modifier(Modifier::BOLD);
                let mut text = vec![Span::styled((i + 1).to_string(), key)];
                if words {
                    text.push(Span::styled(format!(" {}", GRADES[i]), grade));
                }
                if let Some(interval) = intervals.get(i).filter(|_| times) {
                    text.push(Span::styled(format!(" {interval}"), theme.dim));
                }
                button(text, theme)
            })
            .collect()
    };
    [(true, true), (true, false), (false, false)]
        .into_iter()
        .map(|(words, times)| row(words, times))
        .find(|row| row_width(row) + row.len().saturating_sub(1) <= width as usize)
        .unwrap_or_default()
}

fn row_width(buttons: &[Vec<Span<'static>>]) -> usize {
    buttons.iter().flatten().map(|s| s.width()).sum()
}

/// `buttons` spread over `width`, each centred in an equal share of it, so a
/// longer interval on one of them does not move the others. Packed a cell
/// apart when a share cannot hold its button.
fn spread(buttons: Vec<Vec<Span<'static>>>, width: u16) -> Line<'static> {
    let share = width as usize / buttons.len().max(1);
    let widths: Vec<usize> = buttons
        .iter()
        .map(|b| b.iter().map(|s| s.width()).sum())
        .collect();
    let centred = widths.iter().all(|w| *w < share);
    let mut spans = Vec::new();
    let mut at = 0;
    for (i, (button, w)) in buttons.into_iter().zip(widths).enumerate() {
        let start = if centred {
            i * share + (share - w) / 2
        } else {
            at + usize::from(i > 0)
        };
        spans.push(Span::raw(" ".repeat(start - at)));
        spans.extend(button);
        at = start + w;
    }
    Line::from(spans)
}

/// The back's row of grades under the card.
pub(super) fn grade_line(
    buttons: usize,
    intervals: &[String],
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    spread(grade_buttons(buttons, intervals, width, theme), width)
}

/// The front's one button: the key that turns the card over and what it does.
pub(super) fn reveal_line(key: &str, action: &str, width: u16, theme: &Theme) -> Line<'static> {
    let text = vec![
        Span::styled(key.to_string(), theme.key),
        Span::raw(format!(" {action}")),
    ];
    let line = spread(vec![button(text, theme)], width);
    Line::from(clamp_spans(line.spans, width as usize))
}

/// Compact's keys row on the back: the grades, then `tail` at the far end when
/// it fits, ending under the clock. The tail is a convenience, not a fact about
/// the card.
pub(super) fn compact_grades(
    buttons: usize,
    intervals: &[String],
    mut tail: Line<'static>,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    tail.spans.push(Span::raw(" "));
    let mut left = vec![Span::raw(" ")];
    let room = width.saturating_sub(1);
    for (i, button) in grade_buttons(buttons, intervals, room, theme)
        .into_iter()
        .enumerate()
    {
        if i > 0 {
            left.push(Span::raw(" "));
        }
        left.extend(button);
    }
    split_row(left, tail.spans, width)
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
            // A count run that is drawn must be drawn whole: "due 3" for a
            // deck with 33 due is a lie, where no counts at all is not.
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            if text.contains("due ") {
                assert!(
                    text.contains("new 4") && text.contains("lrn 3") && text.contains("due 33"),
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
            for state in ["Question", "Answer"] {
                let line = compact_line(
                    Span::styled(state, theme.key),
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
            Span::styled("Answer", theme.key),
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
            text.starts_with(" Answer  \u{2026} \u{203a} 02 - SENSES \u{203a} 2.2 - Taste  \u{b7}  cloze 2/3  \u{b7}  12/40  \u{25b0}\u{25b0}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}"),
            "merged row is not the design's row: {text:?}"
        );
        assert!(text.ends_with("1:19 "), "clock not right-aligned: {text:?}");
    }

    #[test]
    fn the_outlines_progress_never_overflows_and_never_cuts_a_number() {
        let theme = Theme::default();
        for width in 1u16..=60 {
            let line = progress_edge((12, 40), "1:19", 0, width, theme.accent, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert_eq!(line.width(), width as usize, "a gap in the line: {text:?}");
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            assert!(
                matches!(digits.as_str(), "" | "1240" | "1240119"),
                "a number was cut at width {width}: {text:?} left {digits:?}"
            );
        }
        // An unknown total claims no progress.
        let line = progress_edge((3, 0), "1:19", 0, 40, theme.accent, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.starts_with("\u{2500} 3 \u{2500}"), "{text:?}");
    }

    fn text_of(lines: &[&str]) -> Text<'static> {
        Text::from(
            lines
                .iter()
                .map(|l| Line::from(l.to_string()))
                .collect::<Vec<_>>(),
        )
    }

    /// A front showing `text`, with Anki's plain blank.
    fn asking(text: Text<'static>) -> RenderedSide {
        RenderedSide {
            text,
            images: Vec::new(),
            tables: Vec::new(),
            hints: Vec::new(),
            blanks: vec!["[...]".into()],
        }
    }

    fn line_text(line: &Line<'_>) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn the_recap_skips_a_header_the_answer_repeats_and_keeps_the_question() {
        // Templates open both sides with the same chip header; recapping it
        // above an answer that starts with it says the title twice.
        let theme = Theme::default();
        let front = text_of(&["3.2 \u{b7} Reactions", "", "What does it mean?"]);
        let back = text_of(&["3.2 \u{b7} Reactions", "It means bored."]);
        let recap = recap_line(&asking(front), &back, 80, &theme).expect("the question recaps");
        assert_eq!(line_text(&recap), "What does it mean?");
    }

    #[test]
    fn the_recap_is_dropped_when_the_answer_repeats_every_question_line() {
        let theme = Theme::default();
        let front = text_of(&["HEADER", "What is it?"]);
        let back = text_of(&["  HEADER", "What is it?", "An answer."]);
        assert!(recap_line(&asking(front), &back, 80, &theme).is_none());
    }

    #[test]
    fn the_recap_still_truncates_a_long_question_to_its_width() {
        let theme = Theme::default();
        let front = text_of(&["a question that is much longer than the room it has"]);
        let back = text_of(&["an answer"]);
        let recap = recap_line(&asking(front), &back, 20, &theme).unwrap();
        assert!(recap.width() <= 20, "{} cells", recap.width());
        assert!(line_text(&recap).ends_with('\u{2026}'));
    }
}
