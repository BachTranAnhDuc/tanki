//! The failure screen: `Screen::Error`. A tinted panel holding the message
//! Anki sent, with the way out of it below.

use crate::render::Theme;
use crate::ui::chrome::{
    centred_block, column, hint_line, label_fit, panel, NARROW_MAX, PANEL_LEFT, PANEL_RIGHT,
};
use crate::ui::text::cell_width;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

/// Rows the panel spends on everything but the message: padding, the title
/// and a gap above it, padding below.
const PANEL_CHROME: u16 = 4;

/// Rows `line` takes when word-wrapped to `width` cells: words fill a row
/// greedily, and a word wider than a row is broken across as many as it
/// needs. Slightly generous is fine; short is not, because the tail of an
/// AnkiConnect message is often the part that names the cause.
fn wrapped_rows(line: &str, width: usize) -> usize {
    let width = width.max(1);
    let mut rows = 1;
    let mut used = 0;
    for word in line.split(' ') {
        let w = cell_width(word);
        let need = if used == 0 { w } else { used + 1 + w };
        if need <= width {
            used = need;
            continue;
        }
        if used > 0 {
            rows += 1;
        }
        rows += w.saturating_sub(1) / width;
        used = if w == 0 { 0 } else { (w - 1) % width + 1 };
    }
    rows
}

/// A failed action, with a way out of it. The message is Anki's own words and
/// is reproduced verbatim -- it is the whole diagnostic -- so the colour goes
/// on the title and the rail instead.
///
/// The title says `ERROR`, not `not connected`: this screen catches every
/// action failure, and naming a cause the message may contradict would be
/// worse than naming none.
pub(super) fn draw_error(frame: &mut Frame, message: &str, theme: &Theme, area: Rect) {
    let area = column(area, NARROW_MAX);
    // A long AnkiConnect error is wrapped rather than clipped. The panel is
    // sized to the wrapped message, with a row of slack.
    let text_width = usize::from(area.width.saturating_sub(PANEL_LEFT + PANEL_RIGHT));
    let message_rows: usize = message
        .lines()
        .map(|l| wrapped_rows(l, text_width))
        .sum::<usize>()
        .max(1)
        + 1;
    let message_rows = u16::try_from(message_rows).unwrap_or(u16::MAX);
    let panel_rows = message_rows.saturating_add(PANEL_CHROME);
    let area = centred_block(area, panel_rows.saturating_add(2));

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),    // panel
            Constraint::Length(1), // gap
            Constraint::Length(1), // keymap
        ])
        .split(area);
    let inner = panel(frame, chunks[0], Some(theme.type_bad), theme);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // padding
            Constraint::Length(1), // title
            Constraint::Length(1), // gap
            Constraint::Min(1),    // message
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(Line::from(label_fit(
            "error",
            theme.type_bad.add_modifier(Modifier::BOLD),
            rows[1].width,
        ))),
        rows[1],
    );
    frame.render_widget(
        Paragraph::new(message.to_string()).wrap(Wrap { trim: false }),
        rows[3],
    );
    frame.render_widget(
        Paragraph::new(hint_line(
            &[("r", "retry"), ("q", "quit")],
            chunks[2].width,
            theme,
        )),
        chunks[2],
    );
}

#[cfg(test)]
mod tests {
    use crate::app::fake::{app_with, some_card};
    use crate::app::Screen;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::buffer_text;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn error_screen_offers_retry() {
        let mut a = app_with(vec![some_card(1)]);
        a.screen = Screen::Error {
            message: "Anki did not answer".into(),
        };
        let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("Anki did not answer"),
            "message lost:\n{text}"
        );
        assert!(text.contains("retry"), "no retry hint:\n{text}");
    }

    #[test]
    fn a_long_message_is_wrapped_to_its_last_word_not_clipped() {
        // The tail of an AnkiConnect error is the part that names the cause,
        // so the panel must grow to hold every wrapped row of it. Word wrap
        // breaks earlier than a character count would, which is what a
        // `ceil(width / columns)` estimate gets wrong.
        let message = format!("{} ROOTCAUSE", "connection-refused-by-anki ".repeat(14));
        let mut a = app_with(vec![some_card(1)]);
        a.screen = Screen::Error { message };
        let mut term = Terminal::new(TestBackend::new(60, 40)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("ROOTCAUSE"),
            "tail of the message clipped:\n{text}"
        );
        assert!(text.contains("retry"), "no retry hint:\n{text}");
    }
}
