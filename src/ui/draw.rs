use crate::anki::AnkiClient;
use crate::app::{App, Screen, Side};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

/// Splits a review body area into `(text_area, image_area)` when an image
/// pane should be shown. Kept as a standalone helper so layout math is
/// testable independent of `App` state.
pub fn image_area_and_body(area: Rect) -> (Rect, Rect) {
    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);
    (split[0], split[1])
}

pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    match &app.screen {
        Screen::Picker { .. } => draw_picker(frame, app, area),
        Screen::Review { .. } => draw_review(frame, app, area),
        Screen::Done { reviewed } => {
            let msg = format!("Done — {reviewed} cards reviewed.\n\nPress space or q to exit.");
            frame.render_widget(Paragraph::new(msg).block(bordered("tanki")), area);
        }
        Screen::Error { message } => {
            let p = Paragraph::new(message.clone())
                .wrap(Wrap { trim: false })
                .block(bordered("Error"));
            frame.render_widget(p, area);
        }
    }
}

fn bordered(title: &str) -> Block<'_> {
    Block::default()
        .borders(Borders::ALL)
        .title(title.to_string())
}

fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect) {
    if let Screen::Picker { entries, selected } = &app.screen {
        let items: Vec<ListItem> = entries
            .iter()
            .map(|e| ListItem::new(e.label.clone()))
            .collect();
        let list = List::new(items)
            .block(bordered("Pick a deck  (j/k move · space select · q quit)"))
            .highlight_style(Style::default().reversed());
        let mut state = ListState::default();
        state.select(Some(*selected));
        frame.render_stateful_widget(list, area, &mut state);
    }
}

fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(3),
        ])
        .split(area);

    // Header
    if let Screen::Review { card, side, .. } = &app.screen {
        let hint = match side {
            Side::Front => "space: reveal",
            Side::Back => "1 Again · 2 Hard · 3 Good · 4 Easy",
        };
        let header = Line::from(format!(
            " {}  —  reviewed {}   [{hint}]",
            card.deck_name, app.reviewed
        ));
        frame.render_widget(
            Paragraph::new(header).style(Style::default().reversed()),
            chunks[0],
        );
    }

    // Body: text on the left, image (if any) on the right.
    let body = chunks[1];
    let (text_area, image_area) = if app.image.is_some() {
        let (t, i) = image_area_and_body(body);
        (t, Some(i))
    } else {
        (body, None)
    };

    let text: Text = match &app.screen {
        Screen::Review {
            side: Side::Front,
            front,
            ..
        } => front.text.clone(),
        Screen::Review {
            side: Side::Back,
            back: Some(b),
            ..
        } => b.text.clone(),
        Screen::Review { front, .. } => front.text.clone(),
        _ => Text::default(),
    };
    let para = Paragraph::new(text)
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0))
        .block(bordered(""));
    frame.render_widget(para, text_area);

    if let (Some(img_area), Some(proto)) = (image_area, app.image.as_mut()) {
        let widget = ratatui_image::StatefulImage::new();
        frame.render_stateful_widget(widget, img_area, proto);
    }

    // Footer: grade buttons + next intervals (Back only).
    if let Screen::Review {
        side: Side::Back,
        card,
        ..
    } = &app.screen
    {
        let labels = ["Again", "Hard", "Good", "Easy"];
        // Fix D: only render as many grade buttons as this card actually
        // has (usually 4 on the v3 scheduler, but not guaranteed).
        let mut spans: Vec<Line> = Vec::new();
        for (i, label) in labels.iter().take(card.buttons.len()).enumerate() {
            let interval = card.next_reviews.get(i).cloned().unwrap_or_default();
            spans.push(Line::from(format!(" [{}] {label} {interval} ", i + 1)));
        }
        let footer = Paragraph::new(spans).block(bordered("grade"));
        frame.render_widget(footer, chunks[2]);
    } else {
        frame.render_widget(
            Paragraph::new(" space: show answer ").block(bordered("")),
            chunks[2],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{some_card, FakeClient};
    use crate::config::{Action, Config};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn buffer_text(t: &Terminal<TestBackend>) -> String {
        t.backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    fn app(queue: Vec<Option<crate::anki::CurrentCard>>) -> App<FakeClient> {
        let decks = vec![DeckStat {
            name: "Spanish".into(),
            new_count: 0,
            learn_count: 0,
            review_count: 3,
        }];
        let mut a = App::new(
            FakeClient::new(decks, queue),
            Config::default(),
            std::path::PathBuf::from("/tmp"),
        );
        a.start().unwrap();
        a
    }

    #[test]
    fn picker_lists_deck_names() {
        let mut a = app(vec![]);
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("All due"));
        assert!(text.contains("Spanish"));
    }

    #[test]
    fn review_footer_shows_interval_labels() {
        let mut a = app(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck
        a.handle(Action::Reveal).unwrap(); // reveal answer
        let mut term = Terminal::new(TestBackend::new(80, 16)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("Again"));
        assert!(text.contains("Good"));
    }
}
