//! The failure screen: `Screen::Error`. A red box holding the message Anki
//! sent, with the way out of it below.

use crate::render::Theme;
use crate::ui::chrome::{centred_block, column, edge, hint_line, outline, padded, NARROW_MAX, PAD};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::Span;
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

/// A failed action, with a way out of it. The message is Anki's own words and
/// is reproduced verbatim -- it is the whole diagnostic -- so the colour goes
/// on the outline instead.
///
/// The title says `Error`, not `not connected`: this screen catches every
/// action failure, and naming a cause the message may contradict would be
/// worse than naming none.
pub(super) fn draw_error(frame: &mut Frame, message: &str, theme: &Theme, area: Rect) {
    let area = column(area, NARROW_MAX);
    // A long AnkiConnect error is wrapped rather than clipped, and the box is
    // as tall as the wrapped message: its tail is often the part that names
    // the cause.
    let message = Paragraph::new(message.to_string()).wrap(Wrap { trim: false });
    let rows = message.line_count(area.width.saturating_sub(2 + 2 * PAD));
    let rows = u16::try_from(rows).unwrap_or(u16::MAX).max(1);
    let area = centred_block(area, rows.saturating_add(4));

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),    // box
            Constraint::Length(1), // gap
            Constraint::Length(1), // keys
        ])
        .split(area);
    let between = chunks[0].width.saturating_sub(2);
    let line = theme.wrong;
    let title = vec![Span::styled("Error", line.add_modifier(Modifier::BOLD))];
    let inner = padded(outline(
        frame,
        chunks[0],
        line,
        edge(title, vec![], between, line),
        edge(vec![], vec![], between, line),
    ));
    frame.render_widget(message, inner);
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
