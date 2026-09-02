//! The failure screen: `Screen::Error`. The message is Anki's own words and
//! is reproduced verbatim, so the colour goes on the title instead.

use crate::render::Theme;
use crate::ui::chrome::{framed, hint_line};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::Span;
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

/// A failed action, with a way out of it. The message is Anki's own words and
/// is reproduced verbatim -- it is the whole diagnostic -- so the colour goes
/// on the title instead.
///
/// The title says `error`, not `not connected`: this screen catches every
/// action failure, and naming a cause the message may contradict would be
/// worse than naming none.
pub(super) fn draw_error(frame: &mut Frame, message: &str, theme: &Theme, area: Rect) {
    let block = framed(
        Span::styled("error", theme.type_bad),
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
            Constraint::Min(1),    // message
            Constraint::Length(1), // gap
            Constraint::Length(1), // keymap
            Constraint::Length(1), // gap
        ])
        .split(inner);

    // Indented to the same rail as the hint row below it. A long AnkiConnect
    // error is wrapped rather than clipped: the tail of it is often the part
    // that names the cause.
    let body = Rect {
        x: rows[1].x + u16::min(3, rows[1].width),
        width: rows[1].width.saturating_sub(4),
        ..rows[1]
    };
    frame.render_widget(
        Paragraph::new(message.to_string()).wrap(Wrap { trim: false }),
        body,
    );
    frame.render_widget(
        Paragraph::new(hint_line(
            &[("r", "retry"), ("q", "quit")],
            rows[3].width,
            theme,
        )),
        rows[3],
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
}
