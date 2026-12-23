//! The session summary: `Screen::Done`. A count of what was answered and
//! how long it took, over one bar per grade.

use crate::render::Theme;
use crate::ui::chrome::{
    centred_block, column, edge, hint_line, outline, padded, GRADES, NARROW_MAX,
};
use crate::ui::text::{cell_width, clamp_spans, progress_cells};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

/// Seconds per card, rounded, read back out of the summary's own `m:ss`
/// string. That string is the snapshot taken when the session ended, so the
/// average agrees with the elapsed time next to it instead of drifting off a
/// clock that keeps running behind a finished screen.
///
/// `None` when no card was answered: there is no denominator, and an average
/// of `0s` would describe a session that never happened.
fn average_secs(reviewed: u32, elapsed: &str) -> Option<u64> {
    if reviewed == 0 {
        return None;
    }
    let (mins, secs) = elapsed.split_once(':')?;
    let secs = mins.parse::<u64>().ok()? * 60 + secs.parse::<u64>().ok()?;
    let reviewed = u64::from(reviewed);
    Some((2 * secs + reviewed) / (2 * reviewed))
}

/// The session in one row: cards answered, elapsed time, and the average per
/// card. Numbers are the facts, so they carry the weight and the words recede.
///
/// A stat that does not fit `width` is dropped whole, with every one after it,
/// because a clamped `40` is `4`.
fn stat_line(reviewed: u32, elapsed: &str, width: u16, theme: &Theme) -> Line<'static> {
    const GAP: usize = 6;
    let noun = if reviewed == 1 { " card" } else { " cards" };
    let mut stats = vec![(reviewed.to_string(), noun), (elapsed.to_string(), "")];
    if let Some(secs) = average_secs(reviewed, elapsed) {
        stats.push((format!("{secs}s"), " per card"));
    }
    let mut spans = Vec::new();
    let mut used = 0;
    for (value, words) in stats {
        let gap = if used > 0 { GAP } else { 0 };
        used += gap + cell_width(&value) + cell_width(words);
        if used > width as usize {
            break;
        }
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(Span::styled(value, theme.bold));
        spans.push(Span::styled(words, theme.dim));
    }
    Line::from(spans)
}

/// Track a grade bar gets on a terminal wide enough to pay for it.
const GRADE_BAR: u16 = 28;

/// Cells the grade label column takes before a bar's track.
const GRADE_LABEL_W: usize = 7;

/// One grade's row: label, a bar filled in the grade's colour over a grey
/// track, then the count and its share of the session.
///
/// The bars are a shape to compare, not a measurement, so the track is what
/// shrinks on a narrow terminal. Once it has shrunk to nothing the percentage
/// and then the count stand down in turn, because clamping the row instead
/// cuts them from the right -- and `1` for a count of `12`, or `4 %` for
/// `40 %`, is a wrong number where an absent one is only missing.
fn grade_bar_line(
    i: usize,
    label: &str,
    count: u32,
    reviewed: u32,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    // An empty session has nothing to divide by, and every bar is empty
    // anyway; `max(1)` keeps the arithmetic total.
    let denominator = u64::from(reviewed.max(1));
    let pct = (200 * u64::from(count) + denominator) / (2 * denominator);
    // Measured off the formatted columns rather than their nominal widths, so
    // a count or a share too big for its column widens the guard with it.
    let count_col = format!("{count:>5}");
    let pct_col = format!("{pct:>5} %");
    let count_run = GRADE_LABEL_W + cell_width(&count_col);
    let pct_run = cell_width(&pct_col);
    let width = width as usize;
    let mut spans = vec![Span::styled(format!("{label:<7}"), theme.grades[i])];
    let track = GRADE_BAR.min((width.saturating_sub(count_run + pct_run)) as u16);
    if track > 0 {
        let (fill, rest) = progress_cells(count, reviewed.max(1), track);
        spans.push(Span::styled(
            "\u{2501}".repeat(fill as usize),
            theme.grades[i],
        ));
        spans.push(Span::styled("\u{2500}".repeat(rest as usize), theme.rule));
    }
    if count_run <= width {
        spans.push(Span::styled(
            count_col,
            if count == 0 { theme.dim } else { theme.bold },
        ));
        if count_run + pct_run <= width {
            spans.push(Span::styled(pct_col, theme.dim));
        }
    }
    Line::from(clamp_spans(spans, width))
}

/// Rows of the box: its two lines, the stats, a gap, and a bar per grade.
const BOX_ROWS: u16 = 8;

/// The session summary: what was answered, how long it took, and how the
/// grades fell. Every number here was tallied locally as the grades were
/// pressed, so the screen costs no call to Anki.
pub(super) fn draw_done(
    frame: &mut Frame,
    reviewed: u32,
    elapsed: &str,
    grades: &[u32; 4],
    theme: &Theme,
    area: Rect,
) {
    let area = centred_block(column(area, NARROW_MAX), BOX_ROWS + 2);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),    // box
            Constraint::Length(1), // gap
            Constraint::Length(1), // keys
        ])
        .split(area);
    let between = chunks[0].width.saturating_sub(2);
    let title = vec![Span::styled("Session complete", theme.key)];
    let line = theme.accent;
    let inner = padded(outline(
        frame,
        chunks[0],
        line,
        edge(title, vec![], between, line),
        edge(vec![], vec![], between, line),
    ));

    let mut lines = vec![
        stat_line(reviewed, elapsed, inner.width, theme),
        Line::default(),
    ];
    for (i, label) in GRADES.iter().enumerate() {
        lines.push(grade_bar_line(
            i,
            label,
            grades[i],
            reviewed,
            inner.width,
            theme,
        ));
    }
    frame.render_widget(Paragraph::new(Text::from(lines)), inner);
    frame.render_widget(
        Paragraph::new(hint_line(
            &[("esc", "pick another deck"), ("q", "quit")],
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
    fn a_stat_that_does_not_fit_is_dropped_whole() {
        let theme = Theme::default();
        for width in 0u16..=50 {
            let line = stat_line(1234, "12:34", width, &theme);
            assert!(line.width() <= width as usize, "overflow at {width}");
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            assert!(
                matches!(digits.as_str(), "" | "1234" | "12341234" | "123412341"),
                "a number was cut at width {width}: {text:?}"
            );
        }
    }

    #[test]
    fn grade_bars_stand_their_numbers_down_rather_than_truncate_them() {
        // Below the width that pays for label, count and share the track
        // saturated to nothing and the clamp then ate the row from the right:
        // at width 18 a share of 40 % printed as `40`, and at 11 a count of
        // 12 printed as `1`. Both are wrong numbers, which is worse than
        // absent ones.
        let theme = Theme::default();
        for width in 1u16..=60 {
            // 12 of 30 is exactly 40 %, so every digit on the row is known.
            let line = grade_bar_line(2, "good", 12, 30, width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                line.width() <= width as usize,
                "row is {} cells at width {width}: {text:?}",
                line.width()
            );
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            assert!(
                matches!(digits.as_str(), "" | "12" | "1240"),
                "a number was cut at width {width}: {text:?} left {digits:?}"
            );
            // Standing the numbers down must not cost the label naming the
            // grade, which is the one thing that identifies the row.
            if width as usize >= GRADE_LABEL_W {
                assert!(
                    text.contains("good"),
                    "label lost at width {width}: {text:?}"
                );
            }
        }
    }
}
