use crate::anki::AnkiClient;
use crate::app::{App, Screen};
use crate::ui::done::draw_done;
use crate::ui::error::draw_error;
use crate::ui::picker::draw_picker;
use crate::ui::review::draw_review;
use ratatui::Frame;

pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    // A light theme paints the whole screen first, so every cell it does not
    // draw over is paper and ink rather than the terminal's own colours.
    if let Some(canvas) = app.theme().canvas {
        frame.render_widget(ratatui::widgets::Block::default().style(canvas), area);
    }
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
    use crate::app::fake::{app_with, app_with_config, some_card, some_type_card};
    use crate::config::{Action, Config};
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;
    use ratatui::Terminal;

    fn corner_bg(theme: &str) -> (Color, Color) {
        let mut a = app_with_config(
            vec![some_card(1)],
            Config {
                theme: theme.into(),
                ..Config::default()
            },
        );
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let buf = term.backend().buffer();
        // A cell no screen puts anything in: the far corner.
        let cell = &buf[(99, 29)];
        let canvas = a.theme().canvas.and_then(|c| c.bg).unwrap_or(Color::Reset);
        (cell.bg, canvas)
    }

    #[test]
    fn the_light_theme_paints_every_cell_and_the_dark_ones_leave_the_terminal_alone() {
        let (bg, canvas) = corner_bg("paper");
        assert_ne!(canvas, Color::Reset, "paper has no canvas colour");
        assert_eq!(bg, canvas, "paper left a cell unpainted");
        for dark in ["catppuccin", "tokyo-night"] {
            let (bg, _) = corner_bg(dark);
            assert_eq!(bg, Color::Reset, "{dark} painted the terminal's background");
        }
    }

    /// The layout code is a stack of `width - n` and `height - n` sums; a
    /// terminal smaller than any of them must degrade, not underflow.
    #[test]
    fn no_screen_panics_on_any_small_terminal() {
        let review = |card, reveal: bool| {
            let mut a = app_with(vec![card]);
            a.handle(Action::ScrollDown).unwrap();
            a.handle(Action::Reveal).unwrap();
            if reveal {
                a.handle(Action::Reveal).unwrap();
            }
            a
        };
        let mut apps = vec![
            ("picker", app_with(vec![])),
            ("front", review(some_card(1), false)),
            ("back", review(some_card(1), true)),
            ("type front", review(some_type_card(1), false)),
        ];
        let mut done = app_with(vec![]);
        done.screen = Screen::Done {
            reviewed: 40,
            elapsed: "6:12".into(),
            grades: [4, 6, 24, 6],
        };
        apps.push(("done", done));
        let mut error = app_with(vec![]);
        error.screen = Screen::Error {
            message: "AnkiConnect did not answer: connection refused".into(),
        };
        apps.push(("error", error));

        // Every width and height below the largest fixed sum the layouts
        // make, plus the sizes where a layout switches mode (50 wide: pills;
        // 22 tall: compact) and a roomy one.
        let widths: Vec<u16> = (1..=16).chain([49, 50, 51, 88]).collect();
        let heights: Vec<u16> = (1..=16).chain([21, 22, 30]).collect();
        for (name, app) in &mut apps {
            for &width in &widths {
                for &height in &heights {
                    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
                    term.draw(|f| draw(f, app))
                        .unwrap_or_else(|e| panic!("{name} at {width}x{height}: {e}"));
                }
            }
        }
    }
}
