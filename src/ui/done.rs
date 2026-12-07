//! The session summary: `Screen::Done`. A count of what was answered and
//! how long it took, over one bar per grade.

use crate::render::Theme;
use crate::ui::chrome::{centred_block, column, hint_line, label_fit, panel, NARROW_MAX};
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

/// The summary as three side-by-side stats, each a bold number over a dim
/// caption: cards answered, elapsed time, and the average per card. Numbers
/// are the facts, so they carry the weight and the captions recede.
///
/// Every stat gets an equal third of `width`, and one that does not fit its
/// third is dropped whole rather than clamped, because a clamped `40` is `4`.
fn stat_lines(reviewed: u32, elapsed: &str, width: u16, theme: &Theme) -> [Line<'static>; 2] {
    let noun = if reviewed == 1 { "CARD" } else { "CARDS" };
    let avg = average_secs(reviewed, elapsed);
    let stats: [(Span<'static>, &str); 3] = [
        (Span::styled(reviewed.to_string(), theme.bold), noun),
        (Span::styled(elapsed.to_string(), theme.bold), "TIME"),
        (
            match avg {
                Some(secs) => Span::styled(format!("{secs}s"), theme.bold),
                None => Span::styled("\u{2013}", theme.dim),
            },
            "AVG / CARD",
        ),
    ];
    let third = width as usize / 3;
    let mut numbers: Vec<Span<'static>> = Vec::new();
    let mut captions: Vec<Span<'static>> = Vec::new();
    for (value, caption) in stats {
        let need = value.width().max(cell_width(caption));
        if need > third {
            break;
        }
        let pad = |used: usize| Span::raw(" ".repeat(third - used));
        let value_w = value.width();
        numbers.push(value);
        numbers.push(pad(value_w));
        captions.push(Span::styled(caption.to_string(), theme.dim));
        captions.push(pad(cell_width(caption)));
    }
    [Line::from(numbers), Line::from(captions)]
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

/// Rows of tinted panel: padding, title, gap, two of stats, gap, four of
/// bars, padding.
const PANEL_ROWS: u16 = 11;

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
    const LABELS: [&str; 4] = ["AGAIN", "HARD", "GOOD", "EASY"];
    let area = centred_block(column(area, NARROW_MAX), PANEL_ROWS + 2);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),    // panel
            Constraint::Length(1), // gap
            Constraint::Length(1), // keymap
        ])
        .split(area);
    let inner = panel(frame, chunks[0], Some(theme.state_back), theme);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // padding
            Constraint::Length(1), // title
            Constraint::Length(1), // gap
            Constraint::Length(2), // stats
            Constraint::Length(1), // gap
            Constraint::Length(4), // one bar per grade
            Constraint::Min(0),    // padding
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(Line::from(label_fit(
            "session complete",
            theme.state_back,
            rows[1].width,
        ))),
        rows[1],
    );
    frame.render_widget(
        Paragraph::new(Text::from(Vec::from(stat_lines(
            reviewed,
            elapsed,
            rows[3].width,
            theme,
        )))),
        rows[3],
    );
    let bars: Vec<Line<'static>> = LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| grade_bar_line(i, label, grades[i], reviewed, rows[5].width, theme))
        .collect();
    frame.render_widget(Paragraph::new(Text::from(bars)), rows[5]);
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
        assert!(
            text.contains("S E S S I O N   C O M P L E T E"),
            "no title:\n{text}"
        );
        // The caption is the noun, so a single card is `CARD`, not `CARDS`;
        // `AVG / CARD` carries the word too, which is why the plural is
        // what has to be pinned.
        assert!(text.contains("CARD"), "no card caption:\n{text}");
        assert!(
            !text.contains("CARDS"),
            "plural noun on a single card:\n{text}"
        );
        for label in ["AGAIN", "HARD", "GOOD", "EASY"] {
            assert!(text.contains(label), "missing {label}:\n{text}");
        }
        assert!(text.contains("esc"), "no exit hint:\n{text}");
    }

    #[test]
    fn the_stats_show_cards_time_and_the_average_per_card() {
        let theme = Theme::default();
        let [numbers, captions] = stat_lines(40, "6:12", 66, &theme);
        let text =
            |l: &Line<'static>| -> String { l.spans.iter().map(|s| s.content.as_ref()).collect() };
        // 372 s over 40 cards is 9.3 s.
        let (n, c) = (text(&numbers), text(&captions));
        assert_eq!(
            n.split_whitespace().collect::<Vec<_>>(),
            ["40", "6:12", "9s"]
        );
        assert_eq!(
            c.trim_end(),
            format!("{:<22}{:<22}AVG / CARD", "CARDS", "TIME")
        );
        // No cards means no average, not `0s`.
        let [numbers, _] = stat_lines(0, "0:00", 66, &theme);
        assert!(
            !text(&numbers).contains("0s"),
            "average invented for an empty session"
        );
    }

    #[test]
    fn a_stat_that_does_not_fit_its_third_is_dropped_whole() {
        let theme = Theme::default();
        for width in 0u16..=40 {
            let [numbers, captions] = stat_lines(1234, "12:34", width, &theme);
            for line in [&numbers, &captions] {
                assert!(line.width() <= width as usize, "overflow at {width}");
            }
            let text: String = numbers.spans.iter().map(|s| s.content.as_ref()).collect();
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
