use crate::anki::AnkiClient;
use crate::app::{App, Screen};
use crate::ui::done::draw_done;
use crate::ui::error::draw_error;
use crate::ui::picker::draw_picker;
use crate::ui::review::draw_review;
use ratatui::Frame;

pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    match &app.screen {
        Screen::Picker { .. } => draw_picker(frame, app, area),
        Screen::Review { .. } => draw_review(frame, app, area),
        Screen::Done {
            reviewed,
            elapsed,
            grades,
        } => draw_done(frame, *reviewed, elapsed, grades, app.theme(), area),
        Screen::Error { message } => draw_error(frame, message, app.theme(), area),
    }
    // One choke point for colours the palette does not own (highlighted
    // code, `#rrggbb` overrides, half-block images).
    app.theme().quantise(frame.buffer_mut());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{app_with_config, some_card};
    use crate::config::Config;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;
    use ratatui::Terminal;

    fn corner_bg(theme: &str) -> Color {
        let mut a = app_with_config(
            vec![some_card(1)],
            Config {
                theme: theme.into(),
                ..Config::default()
            },
        );
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        // A cell no screen puts anything in: the far corner.
        term.backend().buffer()[(99, 29)].bg
    }

    #[test]
    fn every_theme_leaves_the_terminals_own_background_alone() {
        for name in crate::render::theme_names() {
            assert_eq!(
                corner_bg(name),
                Color::Reset,
                "{name} painted the terminal's background"
            );
        }
    }
}
