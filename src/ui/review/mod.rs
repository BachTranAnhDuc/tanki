//! The review screen: `Screen::Review`.

mod layout;
mod rows;
mod typing;

use crate::anki::AnkiClient;
use crate::app::{App, Screen, Side};
use crate::render::RULE_SENTINEL;
use crate::ui::chrome::{framed, hint_line};
use crate::ui::text::clamp_spans;
use layout::{
    card_block, card_body, expand_rules, image_area_and_body, review_constraints, state_label,
    COMPACT_ROWS,
};
use ratatui::layout::{Direction, Layout, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;
use ratatui_image::FilterType;
use rows::{compact_line, grade_row, progress_line, recap_line, status_line};
use typing::type_strip_lines;

pub(super) fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect) {
    // Only a *supported* type-answer front is actually in typing mode
    // (matches `App::is_typing`); cloze / missing-field cards fall back to
    // the normal reveal keymap, so their hint row must not claim
    // "enter check".
    let type_front = app.is_typing();
    let theme = app.theme().clone();
    let elapsed = app.elapsed();
    let queue = (app.queue_new, app.queue_learn, app.queue_review);

    let Screen::Review {
        card,
        side,
        front,
        back,
        type_answer,
    } = &app.screen
    else {
        return;
    };
    let deck_name = card.deck_name.clone();
    let buttons = card.buttons.len();
    let intervals = card.next_reviews.clone();
    let mut chip = card.model_name.to_lowercase();
    if type_front {
        chip.push_str(" \u{b7} type-in");
    }
    let body_text = match (side, back) {
        (Side::Back, Some(b)) => b.text.clone(),
        _ => front.text.clone(),
    };
    // Only the back recaps the question, and this is a deep clone on a 200 ms
    // redraw loop, so the front must not pay for it.
    let front_text = (*side == Side::Back).then(|| front.text.clone());
    // Measured before the split: a diff that cannot share one row takes two,
    // and that decides the strip's constraint.
    let strip = match type_answer {
        Some(ta) => type_strip_lines(ta, side, &theme, area.width),
        None => Vec::new(),
    };
    let side = side.clone();

    let compact = area.height < COMPACT_ROWS;
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(review_constraints(area.height, strip.len() as u16))
        .split(area);
    let card_i = if compact { 1 } else { 3 };
    let keys_i = chunks.len() - 1;
    let rule_i = chunks.len() - 2;
    let strip_i = if strip.is_empty() {
        None
    } else {
        Some(chunks.len() - 3)
    };

    if compact {
        // The card has no frame to carry the state word or the card type, and
        // no second row to carry the progress, so one merged row carries all
        // of it. The queue split is what that row cannot also hold; the
        // session's own progress outranks a snapshot of the queue it started
        // from.
        let state = Span::styled(
            state_label(&side),
            match side {
                Side::Front => theme.state_front,
                Side::Back => theme.state_back,
            },
        );
        frame.render_widget(
            Paragraph::new(compact_line(
                state,
                &deck_name,
                &chip,
                (app.reviewed, app.session_total),
                &elapsed,
                chunks[0].width,
                &theme,
            )),
            chunks[0],
        );
    } else {
        frame.render_widget(
            Paragraph::new(status_line(&deck_name, queue, chunks[0].width, &theme)),
            chunks[0],
        );
        frame.render_widget(
            Paragraph::new(progress_line(
                app.reviewed,
                app.session_total,
                &elapsed,
                chunks[1].width,
                &theme,
            )),
            chunks[1],
        );
    }

    // Card: text on the left, image (if any) on the right.
    let (text_area, image_area) = if app.image.is_some() {
        let (t, i) = image_area_and_body(chunks[card_i], app.image_width_percent());
        (t, Some(i))
    } else {
        (chunks[card_i], None)
    };
    let body = if compact {
        card_body(text_area, false)
    } else {
        let block = card_block(&side, &chip, text_area.width, &theme);
        let inner = block.inner(text_area);
        frame.render_widget(block, text_area);
        // The rail is the state cue repeated down the card's left edge. A
        // coloured column, unlike a filled background, stays legible beside
        // kitty graphics.
        if inner.width > 0 && inner.height > 0 {
            let style = match side {
                Side::Front => theme.state_front,
                Side::Back => theme.state_back,
            };
            let rail = vec![Line::from(Span::styled("\u{258f}", style)); inner.height as usize];
            frame.render_widget(Paragraph::new(rail), Rect { width: 1, ..inner });
        }
        card_body(inner, true)
    };

    let mut lines = Vec::with_capacity(body_text.lines.len() + 2);
    if let Some(question) = &front_text {
        // Revealing used to throw the question away; a dim recap and a rule
        // keep it above the answer.
        lines.push(recap_line(question, body.width, &theme));
        lines.push(Line::from(Span::styled(RULE_SENTINEL, theme.rule)));
    }
    lines.extend(body_text.lines);
    frame.render_widget(
        Paragraph::new(expand_rules(Text::from(lines), body.width))
            .wrap(Wrap { trim: false })
            .scroll((app.scroll, 0)),
        body,
    );

    // The image is a pane of its own, not card chrome, so it keeps its frame
    // even in the compact layout where the card has none. Grey border, grey
    // label; the picture supplies all the colour this region needs.
    if let (Some(img_area), Some(proto)) = (image_area, app.image.as_mut()) {
        // Two titles on one edge: the protocol/size label is dropped rather
        // than left to collide with `image` on a narrow pane -- `framed`
        // measures both before attaching either.
        let block = framed(
            Span::styled("image", theme.dim),
            app.image_label
                .as_deref()
                .map(|label| Span::styled(label.to_string(), theme.dim)),
            img_area.width,
            &theme,
        );
        let inner = block.inner(img_area);
        frame.render_widget(block, img_area);
        // `StatefulImage::new()` defaults to `Resize::Fit(None)`, and `None`
        // means nearest-neighbour -- which turns the pane-fitting downscale
        // of a diagram into ragged strokes. Lanczos3 costs a few ms once per
        // pane size (the protocol caches the encoded result until the area
        // changes) and is the difference between a legible cube and a smear.
        frame.render_stateful_widget(
            ratatui_image::StatefulImage::new()
                .resize(ratatui_image::Resize::Fit(Some(FilterType::Lanczos3))),
            inner,
            proto,
        );
    }

    // Type-answer strip: input line (front) or provided/correct diff (back).
    if let Some(i) = strip_i {
        let width = chunks[i].width as usize;
        let lines: Vec<Line<'static>> = strip
            .into_iter()
            .map(|l| Line::from(clamp_spans(l.spans, width)))
            .collect();
        frame.render_widget(Paragraph::new(lines), chunks[i]);
    }

    // Hairline separating the card's business from the keymap.
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::raw(" "),
            Span::styled(
                "\u{2500}".repeat(chunks[rule_i].width.saturating_sub(2) as usize),
                theme.rule,
            ),
        ])),
        chunks[rule_i],
    );

    let keys_w = chunks[keys_i].width;
    let keys = if side == Side::Back {
        let mut spans = grade_row(buttons, &intervals, &theme).spans;
        let used: usize = spans.iter().map(|s| s.width()).sum();
        // The tail is a convenience, not a fact about the card: it goes on
        // only when the grades leave room for it.
        const TAIL: usize = 18; // "esc decks   u undo"
        if used + TAIL + 8 <= keys_w as usize {
            spans.push(Span::raw(" ".repeat(keys_w as usize - used - TAIL - 2)));
            spans.push(Span::styled("esc", theme.key));
            spans.push(Span::styled(" decks   ", theme.dim));
            spans.push(Span::styled("u", theme.key));
            spans.push(Span::styled(" undo", theme.dim));
        }
        Line::from(clamp_spans(spans, keys_w as usize))
    } else {
        let lead = if type_front {
            ("enter", "check")
        } else {
            ("space", "reveal")
        };
        hint_line(
            &[
                lead,
                ("r", "replay"),
                ("s", "suspend"),
                ("esc", "decks"),
                ("q", "quit"),
            ],
            keys_w,
            &theme,
        )
    };
    frame.render_widget(Paragraph::new(keys), chunks[keys_i]);
}

#[cfg(test)]
mod tests {
    use crate::app::fake::{app_with, some_card, some_long_type_card, some_type_card, LONG_ANSWER};
    use crate::config::Action;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::{buffer_row, buffer_text};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn review_footer_shows_interval_labels() {
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck
        a.handle(Action::Reveal).unwrap(); // reveal answer
        let mut term = Terminal::new(TestBackend::new(80, 16)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("again"));
        assert!(text.contains("good"));
    }

    #[test]
    fn footer_shows_every_grade_button_on_one_line() {
        // Regression: one `Line` per button into a `Length(3)` footer (inner
        // height 1) drew only "1 again".
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        for label in ["again", "hard", "good", "easy"] {
            assert!(text.contains(label), "missing {label}:\n{text}");
        }
    }

    #[test]
    fn review_front_titles_the_card_question() {
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("question"), "no state title:\n{text}");
        assert!(
            !text.contains("answer"),
            "front must not say answer:\n{text}"
        );
    }

    #[test]
    fn review_back_titles_the_card_answer_and_keeps_the_question() {
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("answer"), "no state title:\n{text}");
        // `fake::card` renders question "<p>Q1</p>" and answer "<p>A1</p>", so the
        // recap is what proves the question survived the reveal.
        assert!(text.contains("Q1"), "question recap lost:\n{text}");
        assert!(text.contains("A1"), "answer body missing:\n{text}");
    }

    #[test]
    fn review_header_shows_progress_against_the_session_total() {
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("0/3"), "no n/total:\n{text}");
    }

    #[test]
    fn review_no_longer_boxes_the_type_strip() {
        let mut a = app_with(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(!text.contains("type-answer"), "strip still boxed:\n{text}");
    }

    #[test]
    fn a_compact_terminal_still_names_the_card_type() {
        // The chip was built and then only consumed in the framed branch, so
        // the card type -- and with it the `type-in` marker that says why the
        // input row is there -- vanished on every terminal short enough to
        // lose the frame.
        let mut a = app_with(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        // One row, in the design's order: state, deck, chip, count, gauge,
        // clock -- and the card body directly under it, not a second chrome
        // row.
        assert_eq!(
            buffer_row(&term, 0),
            " question  Deck  \u{b7}  typing \u{b7} type-in  \u{b7}  0/3  \
             \u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}                     0:00 "
        );
        assert!(
            buffer_row(&term, 1).starts_with("   Spell it:"),
            "the card does not start on the row under the merged one: {:?}",
            buffer_row(&term, 1)
        );
    }

    #[test]
    fn review_draws_both_rows_of_a_stacked_diff() {
        // Regression guard for the layout, not the helper: sizing the strip
        // from `!strip.is_empty()` reserves one row and clips `ans` entirely.
        let mut a = app_with(vec![some_long_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        for c in LONG_ANSWER.chars() {
            a.type_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ))
            .unwrap();
        }
        a.type_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ))
        .unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains(&format!("you  {LONG_ANSWER}")),
            "typed row missing from the buffer:\n{text}"
        );
        assert!(
            text.contains(&format!("ans  {LONG_ANSWER}")),
            "expected row clipped by the strip constraint:\n{text}"
        );
    }
}
