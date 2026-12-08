//! The review screen: `Screen::Review`.

mod layout;
mod rows;
mod typing;

use crate::anki::AnkiClient;
use crate::app::{App, Screen, Side};
use crate::render::{Theme, RULE_SENTINEL};
use crate::ui::chrome::{column, framed, hint_line, label_fit, paint, panel, split_row};
use crate::ui::text::clamp_spans;
use layout::{
    card_body, card_regions, column_cap, expand_rules, image_area_and_body, review_rows,
    state_label,
};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;
use ratatui_image::FilterType;
use rows::{
    card_footer_line, compact_line, grade_pills, grade_row, hairline, header_line, recap_line,
    reveal_pill,
};
use typing::type_strip_lines;

/// The keys row under the pills (roomy) or in place of them (compact and
/// narrow). With pills the grades are already on screen, so this row is only
/// the keys that are not the main action; without them it carries the main
/// action itself.
fn keys_line(
    side: &Side,
    type_front: bool,
    pills: bool,
    buttons: usize,
    intervals: &[String],
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    match (side, pills) {
        (Side::Front, true) => hint_line(
            &[
                ("r", "replay"),
                ("s", "suspend"),
                ("esc", "decks"),
                ("q", "quit"),
            ],
            width,
            theme,
        ),
        (Side::Back, true) => hint_line(
            &[
                ("r", "replay"),
                ("u", "undo"),
                ("s", "suspend"),
                ("esc", "decks"),
                ("q", "quit"),
            ],
            width,
            theme,
        ),
        (Side::Back, false) => {
            let mut spans = grade_row(buttons, intervals, theme).spans;
            let used: usize = spans.iter().map(|s| s.width()).sum();
            // The tail is a convenience, not a fact about the card: it goes on
            // only when the grades leave room for it.
            let tail = hint_line(&[("esc", "decks"), ("u", "undo")], u16::MAX, theme);
            let tail_w = tail.width();
            if used + tail_w + 4 <= width as usize {
                spans.push(Span::raw(" ".repeat(width as usize - used - tail_w)));
                spans.extend(tail.spans);
            }
            Line::from(clamp_spans(spans, width as usize))
        }
        (Side::Front, false) => {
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
                width,
                theme,
            )
        }
    }
}

pub(super) fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect) {
    // Only a *supported* type-answer front is actually in typing mode
    // (matches `App::is_typing`); cloze / missing-field cards fall back to
    // the normal reveal keymap, so their hint row must not claim
    // "enter check".
    let type_front = app.is_typing();
    let theme = app.theme().clone();
    let elapsed = app.elapsed();
    let queue = (app.queue_new, app.queue_learn, app.queue_review);
    let has_image = app.image.is_some();
    let col = column(area, column_cap(has_image, app.image_width_percent()));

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
        Some(ta) => type_strip_lines(ta, side, &theme, col.width),
        None => Vec::new(),
    };
    // The front's input is a field; the unsupported-card note and the back's
    // diff are plain text.
    let field = *side == Side::Front
        && type_answer
            .as_ref()
            .is_some_and(|ta| ta.unsupported.is_none());
    let side = side.clone();
    let rail = match side {
        Side::Front => theme.state_front,
        Side::Back => theme.state_back,
    };

    let r = review_rows(col, strip.len() as u16);
    let (reviewed, total) = (app.reviewed, app.session_total);

    if r.compact {
        // The card has no panel to carry the state word or the card type, and
        // no second row to carry the progress, so one merged row carries all
        // of it. The queue split is what that row cannot also hold; the
        // session's own progress outranks a snapshot of the queue it started
        // from.
        let state = Span::styled(state_label(&side).to_uppercase(), rail);
        frame.render_widget(
            Paragraph::new(compact_line(
                state,
                &deck_name,
                &chip,
                (reviewed, total),
                &elapsed,
                r.header.width,
                &theme,
            )),
            r.header,
        );
    } else {
        frame.render_widget(
            Paragraph::new(header_line(&deck_name, queue, r.header.width, &theme)),
            r.header,
        );
        if let Some(bar) = r.progress {
            frame.render_widget(
                Paragraph::new(hairline(reviewed, total, bar.width, &theme)),
                bar,
            );
        }
    }

    // Card: text on the left, image (if any) on the right.
    let (text_area, image_area) = if has_image {
        let (t, i) = image_area_and_body(r.card, app.image_width_percent());
        (t, Some(i))
    } else {
        (r.card, None)
    };
    let body = if r.compact {
        card_body(text_area)
    } else {
        let inner = panel(frame, text_area, Some(rail), &theme);
        let regions = card_regions(inner);
        // The state word is the one title the card must keep, so the card
        // type is what yields when the two cannot share the row.
        frame.render_widget(
            Paragraph::new(split_row(
                vec![label_fit(state_label(&side), rail, regions.header.width)],
                vec![Span::styled(chip.to_uppercase(), theme.dim)],
                regions.header.width,
            )),
            regions.header,
        );
        frame.render_widget(
            Paragraph::new(card_footer_line(
                reviewed,
                total,
                &elapsed,
                regions.footer.width,
                &theme,
            )),
            regions.footer,
        );
        regions.body
    };

    let mut lines = Vec::with_capacity(body_text.lines.len() + 2);
    if let Some(question) = &front_text {
        // Revealing used to throw the question away; a dim recap and a rule
        // keep it above the answer -- unless the answer already shows it.
        if let Some(recap) = recap_line(question, &body_text, body.width, &theme) {
            lines.push(recap);
            lines.push(Line::from(Span::styled(RULE_SENTINEL, theme.rule)));
        }
    }
    lines.extend(body_text.lines);
    frame.render_widget(
        Paragraph::new(expand_rules(Text::from(lines), body.width))
            .wrap(Wrap { trim: false })
            .scroll((app.scroll, 0)),
        body,
    );

    // The image is a pane of its own, not card chrome, so it keeps a thin
    // frame even where the card has none. Grey border, grey label; the
    // picture supplies all the colour this region needs.
    if let (Some(img_area), Some(proto)) = (image_area, app.image.as_mut()) {
        // Two titles on one edge: the protocol/size label is dropped rather
        // than left to collide with `image` on a narrow pane -- `framed`
        // measures both before attaching either.
        let block = framed(
            Span::styled("IMAGE", theme.dim),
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

    // Type-answer strip: input field (front) or provided/correct diff (back).
    if let Some(strip_area) = r.strip {
        if field {
            paint(frame, strip_area, theme.raised);
        }
        let width = strip_area.width as usize;
        let lines: Vec<Line<'static>> = strip
            .into_iter()
            .map(|l| Line::from(clamp_spans(l.spans, width)))
            .collect();
        frame.render_widget(Paragraph::new(lines), strip_area);
    }

    // Compact only: a hairline separating the card's business from the keys.
    if let Some(rule) = r.rule {
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw(" "),
                Span::styled(
                    "\u{2500}".repeat(rule.width.saturating_sub(2) as usize),
                    theme.rule,
                ),
            ])),
            rule,
        );
    }

    // Pills: the grades on the back, the one key that turns the card over on
    // the front.
    if let Some(pills) = r.pills {
        let rows = match side {
            Side::Back => grade_pills(buttons, &intervals, pills.width, &theme),
            Side::Front if type_front => reveal_pill("enter", "check answer", pills.width, &theme),
            Side::Front => reveal_pill("space", "show answer", pills.width, &theme),
        };
        frame.render_widget(Paragraph::new(rows), pills);
    }

    frame.render_widget(
        Paragraph::new(keys_line(
            &side,
            type_front,
            r.pills.is_some(),
            buttons,
            &intervals,
            r.keys.width,
            &theme,
        )),
        r.keys,
    );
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
        for label in ["AGAIN", "HARD", "GOOD", "EASY"] {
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
        assert!(text.contains("Q U E S T I O N"), "no state title:\n{text}");
        assert!(
            !text.contains("A N S W E R"),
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
        assert!(text.contains("A N S W E R"), "no state title:\n{text}");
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
        // lose the panel.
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
            " QUESTION  Deck  \u{b7}  typing \u{b7} type-in  \u{b7}  0/3  \
             \u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}                     0:00 "
        );
        assert!(
            buffer_row(&term, 1).starts_with("   Spell it:"),
            "the card does not start on the row under the merged one: {:?}",
            buffer_row(&term, 1)
        );
    }

    #[test]
    fn the_back_draws_a_header_shared_with_the_front_only_once() {
        // Cloze Vocab, Oxford Grammar and Phrasal Verbs open both sides with
        // the same chip header. The dim recap used to print it, and the back
        // body then printed it again right under the rule.
        let mut card = some_card(1).unwrap();
        card.question = "<p>1A HEADER</p><p>It was [...] food.</p>".into();
        card.answer = "<p>1A HEADER</p><p>It was rotten food.</p>".into();
        let mut a = app_with(vec![Some(card)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert_eq!(
            text.matches("1A HEADER").count(),
            1,
            "title repeated:\n{text}"
        );
        // The question is still recapped: the blanked sentence, not the header.
        assert!(
            text.contains("It was [...] food."),
            "question lost:\n{text}"
        );
        assert!(text.contains("It was rotten food."), "answer lost:\n{text}");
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
