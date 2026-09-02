//! The session summary: `Screen::Done`. Every number here was tallied
//! locally as the grades were pressed, so the screen costs no call to Anki.

use crate::render::Theme;
use crate::ui::chrome::{framed, hint_line};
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
/// `None` when no card was answered: there is no denominator, and `avg 0s`
/// would describe a session that never happened.
fn average_secs(reviewed: u32, elapsed: &str) -> Option<u64> {
    if reviewed == 0 {
        return None;
    }
    let (mins, secs) = elapsed.split_once(':')?;
    let secs = mins.parse::<u64>().ok()? * 60 + secs.parse::<u64>().ok()?;
    let reviewed = u64::from(reviewed);
    Some((2 * secs + reviewed) / (2 * reviewed))
}

/// `40 cards · 6:12 · avg 9s / card`. Numbers are the facts, so they carry
/// the weight and the connectives recede.
fn done_summary_line(reviewed: u32, elapsed: &str, width: u16, theme: &Theme) -> Line<'static> {
    let noun = if reviewed == 1 { " card" } else { " cards" };
    let mut spans = vec![
        Span::raw("   "),
        Span::styled(reviewed.to_string(), theme.bold),
        Span::styled(noun, theme.dim),
        Span::styled("   \u{b7}   ", theme.dim),
        Span::styled(elapsed.to_string(), theme.bold),
    ];
    if let Some(avg) = average_secs(reviewed, elapsed) {
        spans.push(Span::styled("   \u{b7}   ", theme.dim));
        spans.push(Span::styled(format!("avg {avg}s"), theme.bold));
        spans.push(Span::styled(" / card", theme.dim));
    }
    Line::from(clamp_spans(spans, width as usize))
}

/// Track a grade bar gets on a terminal wide enough to pay for it.
const GRADE_BAR: u16 = 28;

/// Margin and label columns before a grade bar's track.
const GRADE_LABEL_W: usize = 3 + 7;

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
    let mut spans = vec![
        Span::raw("   "),
        Span::styled(format!("{label:<7}"), theme.grades[i]),
    ];
    let track = GRADE_BAR.min((width.saturating_sub(count_run + pct_run)) as u16);
    if track > 0 {
        let (fill, rest) = progress_cells(count, reviewed.max(1), track);
        spans.push(Span::styled(
            "\u{25ac}".repeat(fill as usize),
            theme.grades[i],
        ));
        spans.push(Span::styled("\u{25ac}".repeat(rest as usize), theme.rule));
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
    const LABELS: [&str; 4] = ["again", "hard", "good", "easy"];
    let block = framed(
        Span::styled("session complete", theme.dim),
        None,
        area.width,
        theme,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // gap
            Constraint::Length(1), // summary
            Constraint::Length(1), // gap
            Constraint::Length(4), // one bar per grade
            Constraint::Min(0),    // fill
            Constraint::Length(1), // keymap
            Constraint::Length(1), // gap
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(done_summary_line(reviewed, elapsed, rows[1].width, theme)),
        rows[1],
    );
    let bars: Vec<Line<'static>> = LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| grade_bar_line(i, label, grades[i], reviewed, rows[3].width, theme))
        .collect();
    frame.render_widget(Paragraph::new(Text::from(bars)), rows[3]);
    frame.render_widget(
        Paragraph::new(hint_line(
            &[("esc", "pick another deck"), ("q", "quit")],
            rows[5].width,
            theme,
        )),
        rows[5],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{app_with, some_card};
    use crate::config::Action;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::buffer_text;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn done_screen_shows_bars_counts_and_elapsed() {
        let mut a = app_with(vec![some_card(1), None]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Grade(3)).unwrap(); // good, then the queue runs dry
        let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("1 card"), "no card count:\n{text}");
        // `"1 card"` is a prefix of `"1 cards"`, so the count assertion alone
        // cannot see the plural: pin it from the other side.
        assert!(
            !text.contains("1 cards"),
            "plural noun on a single card:\n{text}"
        );
        for label in ["again", "hard", "good", "easy"] {
            assert!(text.contains(label), "missing {label}:\n{text}");
        }
        assert!(text.contains("esc"), "no exit hint:\n{text}");
    }

    #[test]
    fn grade_bars_stand_their_numbers_down_rather_than_truncate_them() {
        // Below the width that pays for margin, label, count and share the
        // track saturated to nothing and the clamp then ate the row from the
        // right: at width 21 a share of 40 % printed as `40`, and at 14 a
        // count of 12 printed as `1`. Both are wrong numbers, which is worse
        // than absent ones.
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
