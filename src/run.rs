use crate::anki::AnkiClient;
use crate::anki::HttpAnkiClient;
use crate::app::App;
use crate::config::Action;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::ui::draw;
use crossterm::event::{self, Event};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use ratatui_image::picker::Picker;
use std::path::PathBuf;
use std::time::Duration;

pub fn preflight<C: AnkiClient>(client: &C) -> Result<PathBuf> {
    let v = client.version()?;
    if v < 6 {
        return Err(Error::BadResponse(format!("AnkiConnect version {v} < 6")));
    }
    client.media_dir()
}

pub fn run() -> Result<()> {
    let config = Config::load()?;
    let client = HttpAnkiClient::new(config.anki_url.clone());

    let media_dir = match preflight(&client) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("tanki: {e}");
            eprintln!("Start Anki (with the AnkiConnect add-on) and try again.");
            return Err(e);
        }
    };

    // Detect the terminal graphics protocol before entering the alt screen.
    let picker = Picker::from_query_stdio().ok();

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Restore the terminal even on panic.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(std::io::stdout(), LeaveAlternateScreen);
        default_hook(info);
    }));

    let mut app = App::new(client, config, media_dir)?;
    app.picker = picker;
    let loop_result = event_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    loop_result
}

/// Ctrl-C is the universal exit — it must quit even while typing an answer,
/// where every printable key is captured as literal text.
fn is_ctrl_c(key: crossterm::event::KeyEvent) -> bool {
    use crossterm::event::{KeyCode, KeyModifiers};
    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App<HttpAnkiClient>,
) -> Result<()> {
    app.start()?;
    loop {
        terminal.draw(|f| draw(f, app))?;
        if event::poll(Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == event::KeyEventKind::Press {
                    let result = if is_ctrl_c(key) {
                        app.handle(Action::Quit)
                    } else if app.is_typing() {
                        app.type_key(key)
                    } else if let Some(action) = app.config_keymap_action(key) {
                        app.handle(action)
                    } else {
                        Ok(())
                    };
                    if let Err(e) = result {
                        app.screen = crate::app::Screen::Error {
                            message: e.to_string(),
                        };
                    }
                }
            }
        }
        if app.should_quit() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::FakeClient;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn preflight_returns_media_dir() {
        let client = FakeClient::new(vec![], vec![]);
        let dir = preflight(&client).unwrap();
        assert_eq!(dir, PathBuf::from("/tmp"));
    }

    #[test]
    fn ctrl_c_is_a_hard_quit() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(is_ctrl_c(ctrl_c));
        let plain_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE);
        assert!(!is_ctrl_c(plain_c));
    }
}
