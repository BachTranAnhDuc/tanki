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
}
