//! The review screen: `Screen::Review`.

mod layout;
mod rows;
mod typing;

use crate::anki::AnkiClient;
use crate::app::{App, Screen, Side};
use crate::render::{Theme, RULE_SENTINEL, TYPE_SENTINEL};
use crate::ui::chrome::{column, edge, hint_line, outline, text_area};
use layout::{
    column_cap, compact_body, expand_rules, expand_tables, is_mark, review_rows, state_label,
    text_and_picture,
};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;
use ratatui_image::FilterType;
use rows::{
    compact_grades, compact_line, grade_line, header_line, more_below, progress_edge, recap_line,
    reveal_line,
};
use typing::typed_lines;

/// The key that turns the card over and what it does there.
fn reveal_hint(type_front: bool) -> (&'static str, &'static str) {
    if type_front {
        ("enter", "check answer")
    } else {
        ("space", "show answer")
    }
}

/// The keys that work on a front. Under the row that says how to turn the card
/// over that is all but that one; compact has no such row, so there it leads.
fn front_keys(type_front: bool, hint: bool, compact: bool) -> Vec<(&'static str, &'static str)> {
    let mut keys = Vec::new();
    if compact {
        keys.push(reveal_hint(type_front));
    }
    if hint {
        keys.push(("tab", "hint"));
    }
    // Letters are the answer while there is one to type.
    let [replay, suspend, quit] = if type_front {
        ["ctrl+r", "ctrl+s", "ctrl+c"]
    } else {
        ["r", "s", "q"]
    };
    keys.extend([
        (replay, "replay"),
        (suspend, "suspend"),
        ("esc", "decks"),
        (quit, "quit"),
    ]);
    keys
}

/// The keys row on a back. Compact has no row of buttons above it, so there it
/// carries the grades and has room for little else.
fn back_keys(
    compact: bool,
    buttons: usize,
    intervals: &[String],
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    if compact {
        let tail = hint_line(&[("esc", "decks"), ("u", "undo")], u16::MAX, theme);
        return compact_grades(buttons, intervals, tail, width, theme);
    }
    let keys = [
        ("r", "replay"),
        ("u", "undo"),
        ("s", "suspend"),
        ("esc", "decks"),
        ("q", "quit"),
    ];
    hint_line(&keys, width, theme)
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
    let progress = (app.reviewed, app.session_total);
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
    let card_type = card.model_name.clone();
    let has_hint = !front.hints.is_empty();
    let shown = match (side, back) {
        (Side::Back, Some(back)) => back,
        _ => front,
    };
    // The outline is the accent until there is a typed answer to judge.
    let (line, title) = match type_answer.as_ref().and_then(|ta| ta.matched()) {
        None => (theme.accent, theme.key),
        Some(right) => {
            let line = if right { theme.type_good } else { theme.wrong };
            (line, line.add_modifier(Modifier::BOLD))
        }
    };

    let r = review_rows(col);
    let state = Span::styled(state_label(side), title);
    let inside = if r.compact {
        // The card has no outline to carry the state word, the card type or
        // the progress, so one merged row carries all of it. The queue split
        // is what that row cannot also hold; the session's own progress
        // outranks a snapshot of the queue it started from.
        frame.render_widget(
            Paragraph::new(compact_line(
                state.clone(),
                &deck_name,
                &card_type,
                progress,
                &elapsed,
                r.header.width,
                &theme,
            )),
            r.header,
        );
        compact_body(r.card)
    } else {
        frame.render_widget(
            Paragraph::new(header_line(&deck_name, queue, r.header.width, &theme)),
            r.header,
        );
        text_area(r.card)
    };

    // Text on the left, picture (if any) on the right.
    let (body, picture) = if has_image {
        let (text, picture) = text_and_picture(inside, app.image_width_percent());
        (text, Some(picture))
    } else {
        (inside, None)
    };

    let mut lines = Vec::with_capacity(shown.text.lines.len() + 4);
    if *side == Side::Back {
        // Turning the card over must not throw the question away: a dim recap
        // and a rule keep it above the answer, unless that already shows it.
        if let Some(recap) = recap_line(front, &shown.text, body.width, &theme) {
            lines.push(recap);
            lines.push(Line::from(Span::styled(RULE_SENTINEL, theme.rule)));
        }
    }
    // Before anything is placed by line: a table is as many as it needs.
    let text = shown.text.lines.clone();
    lines.extend(expand_tables(text, &shown.tables, body.width));
    // Where the template asks for the typed answer, or after everything else
    // when it does not say.
    let mark = lines.iter().position(|l| is_mark(l, TYPE_SENTINEL));
    let typed = match type_answer {
        Some(ta) => typed_lines(ta, side, &theme, body.width),
        None => Vec::new(),
    };
    let at = mark.unwrap_or(lines.len());
    let input_end = at + typed.len();
    lines.splice(at..at + usize::from(mark.is_some()), typed);
    let side = side.clone();
    // Blank lines at the end of a field are not more to read.
    let is_blank = |l: &Line| l.spans.iter().all(|s| s.content.trim().is_empty());
    while lines.last().is_some_and(is_blank) {
        lines.pop();
    }
    let text = expand_rules(Text::from(lines), body.width);
    let wrapped = |text: Text<'static>| Paragraph::new(text).wrap(Wrap { trim: false });
    let rows = |text: Text<'static>| {
        u16::try_from(wrapped(text).line_count(body.width)).unwrap_or(u16::MAX)
    };
    if type_front && app.follow_input {
        let above = |line: usize| rows(Text::from(text.lines[..line].to_vec()));
        // The cursor is at the input's end, so that is the part that wins
        // when the whole of it does not fit.
        app.scroll = app
            .scroll
            .min(above(at))
            .max(above(input_end).saturating_sub(body.height));
    }
    // Only here is it known how far the card goes, so this is where scrolling
    // stops.
    let beyond = rows(text.clone()).saturating_sub(body.height);
    app.scroll = app.scroll.min(beyond);
    app.half_page = (body.height / 2).max(1);
    let below = usize::from(beyond - app.scroll);
    frame.render_widget(wrapped(text).scroll((app.scroll, 0)), body);

    if !r.compact {
        let between = r.card.width.saturating_sub(2);
        let card_type = Span::styled(card_type, theme.dim);
        outline(
            frame,
            r.card,
            line,
            edge(vec![state], vec![card_type], between, line),
            progress_edge(progress, &elapsed, below, between, line, &theme),
        );
    }

    if let (Some(area), Some(proto)) = (picture, app.image.as_mut()) {
        // `StatefulImage::new()` defaults to `Resize::Fit(None)`, and `None`
        // means nearest-neighbour -- which turns the pane-fitting downscale
        // of a diagram into ragged strokes. Lanczos3 costs a few ms once per
        // pane size (the protocol caches the encoded result until the area
        // changes) and is the difference between a legible cube and a smear.
        frame.render_stateful_widget(
            ratatui_image::StatefulImage::new()
                .resize(ratatui_image::Resize::Fit(Some(FilterType::Lanczos3))),
            area,
            proto,
        );
    }

    // Compact only: a rule separating the card's business from the keys, which
    // also says how much of the card is below, having no outline to.
    if let Some(rule) = r.rule {
        let more = more_below(below, &theme).into_iter().collect();
        let mut line = edge(vec![], more, rule.width.saturating_sub(2), theme.rule);
        line.spans.insert(0, Span::raw(" "));
        frame.render_widget(Paragraph::new(line), rule);
    }

    // The grades on the back, the one key that turns the card over on the
    // front.
    if let Some(actions) = r.actions {
        let row = match side {
            Side::Back => grade_line(buttons, &intervals, actions.width, &theme),
            Side::Front => {
                let (key, action) = reveal_hint(type_front);
                reveal_line(key, action, actions.width, &theme)
            }
        };
        frame.render_widget(Paragraph::new(row), actions);
    }

    let keys = match side {
        Side::Front => hint_line(
            &front_keys(type_front, has_hint, r.compact),
            r.keys.width,
            &theme,
        ),
        Side::Back => back_keys(r.compact, buttons, &intervals, r.keys.width, &theme),
    };
    frame.render_widget(Paragraph::new(keys), r.keys);
}

#[cfg(test)]
mod tests {
    use crate::app::fake::{app_with, some_card};
    use crate::config::Action;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::buffer_text;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn review_back_titles_the_card_answer_and_keeps_the_question() {
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("Answer"), "no state title:\n{text}");
        // `fake::card` renders question "<p>Q1</p>" and answer "<p>A1</p>", so the
        // recap is what proves the question survived the reveal.
        assert!(text.contains("Q1"), "question recap lost:\n{text}");
        assert!(text.contains("A1"), "answer body missing:\n{text}");
    }

    #[test]
    fn the_back_draws_a_header_shared_with_the_front_only_once() {
        // Cloze Vocab, Oxford Grammar and Phrasal Verbs open both sides with
        // the same chip header. The dim recap used to print it, and the back
        // body then printed it again right under the rule.
        let mut card = some_card(1).unwrap();
        card.question = "<p>1A HEADER</p><p>What was the food?</p>".into();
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
        // The question is still recapped: its own line, not the header.
        assert!(
            text.contains("What was the food?"),
            "question lost:\n{text}"
        );
        assert!(text.contains("It was rotten food."), "answer lost:\n{text}");
    }
}
