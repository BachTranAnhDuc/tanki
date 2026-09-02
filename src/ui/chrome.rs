//! Chrome shared by every screen: the rounded two-title frame and the
//! key/word hint row.

use crate::render::Theme;
use crate::ui::text::clamp_spans;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders};

/// Rounded, grey-bordered frame with a title on each of its top corners. The
/// title words carry the colour; the border is always `theme.rule`.
///
/// ratatui places the left and the right title independently from the same
/// titles area (`width` less the frame's own side cells), left first, and then
/// lets the right one overwrite whatever it lands on -- so two titles that do
/// not both fit garble each other rather than one of them yielding. When they
/// cannot both fit the right one is dropped: the left title carries the state
/// word the design rests on. Measured off the built lines plus the border's
/// own cells, so renaming a title or repadding a span cannot leave the guard
/// lying.
pub(super) fn framed(
    left: Span<'static>,
    right: Option<Span<'static>>,
    width: u16,
    theme: &Theme,
) -> Block<'static> {
    const BORDERS: Borders = Borders::ALL;
    // ratatui starts a title one cell after the corner, so the leading `─` is
    // what makes the frame read `╭─ question ─…` as drawn.
    let left = Line::from(vec![
        Span::styled("\u{2500} ", theme.rule),
        left,
        Span::raw(" "),
    ]);
    let border_cells = usize::from(BORDERS.contains(Borders::LEFT))
        + usize::from(BORDERS.contains(Borders::RIGHT));
    let mut block = Block::default()
        .borders(BORDERS)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(theme.rule);
    let right = right.map(|right| {
        Line::from(vec![
            Span::raw(" "),
            right,
            Span::styled(" \u{2500}", theme.rule),
        ])
        .right_aligned()
    });
    if let Some(right) = right.filter(|r| left.width() + r.width() + border_cells <= width as usize)
    {
        block = block.title_top(right);
    }
    block.title(left)
}

/// One row of `key word` pairs: the key letter coloured, the word dim.
pub(super) fn hint_line(pairs: &[(&str, &str)], width: u16, theme: &Theme) -> Line<'static> {
    let mut spans = vec![Span::raw("   ")];
    for (i, (key, word)) in pairs.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("    "));
        }
        spans.push(Span::styled((*key).to_string(), theme.key));
        spans.push(Span::styled(format!(" {word}"), theme.dim));
    }
    Line::from(clamp_spans(spans, width as usize))
}

#[cfg(test)]
mod tests {
    use crate::app::fake::{app_with, app_with_config, some_card, some_type_card};
    use crate::app::Screen;
    use crate::config::Action;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::{
        app_with_image, app_with_image_config, buffer_text, wide_pane_config,
    };
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn image_label_is_empty_without_a_picker() {
        // The test backend has no graphics protocol, so `App::picker` is None
        // and neither the pane nor its label may be invented. The card here
        // does carry an image -- otherwise the guard being named would never
        // be why this holds, and the test would pass on a build that labelled
        // every card it saw.
        let mut card = some_card(1).unwrap();
        card.question = "<p>Q1 <img src=\"muscle.png\"></p>".into();
        let mut a = app_with(vec![Some(card)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        match &a.screen {
            Screen::Review { front, .. } => assert_eq!(
                front.images,
                vec!["muscle.png".to_string()],
                "the card must really carry an image for this test to mean anything"
            ),
            other => panic!("expected review, got {other:?}"),
        }
        assert!(a.picker.is_none(), "a test buffer has no graphics protocol");
        assert!(a.image.is_none(), "image pane built without a picker");
        assert!(a.image_label.is_none(), "label invented without a picker");
    }

    #[test]
    fn image_pane_is_framed_and_labelled() {
        // A 45% pane at width 80 is 36 cells, which fits `image` and the
        // label with room to spare -- the label's own fitting rule is the
        // subject of the next test, not this one.
        let mut a = app_with_image_config(wide_pane_config());
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("image"), "pane title missing:\n{text}");
        assert!(
            text.contains("halfblocks \u{b7} 8\u{d7}8"),
            "protocol/size label missing:\n{text}"
        );
        // Titles alone do not prove a border. At 80x24 the layout is not
        // compact, so the card block and the image block each contribute one
        // top-left corner.
        assert!(
            text.matches('\u{256d}').count() >= 2,
            "image pane is not framed:\n{text}"
        );
    }

    #[test]
    fn narrow_image_pane_drops_the_label_but_keeps_the_title() {
        // Two titles on one short edge would collide; the label is the one
        // that goes, never the `image` word that names the pane.
        let mut a = app_with_image();
        let mut term = Terminal::new(TestBackend::new(34, 24)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("image"), "pane title missing:\n{text}");
        assert!(
            !text.contains("halfblocks"),
            "label should be dropped when it cannot fit:\n{text}"
        );
    }

    #[test]
    fn a_narrow_card_keeps_the_state_word_whole_and_drops_the_chip() {
        // ratatui places both top titles from the same titles area and lets
        // the right-aligned one overwrite the left, so at width 19 the card
        // used to read `╭─ questio basic ─╮`: the state word the whole design
        // rests on, cut in half by a chip.
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(19, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("question"), "state word garbled:\n{text}");
        assert!(
            !text.contains("basic"),
            "chip kept beside a state word it cannot fit next to:\n{text}"
        );

        // `answer` is two cells shorter than `question`, and at this width
        // that is exactly the difference between fitting and not: the guard is
        // a measurement of the two titles, not a blanket refusal below some
        // width.
        a.handle(Action::Reveal).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("\u{2500} answer  basic \u{2500}"),
            "both titles fit on the back and must both be drawn:\n{text}"
        );

        // One cell narrower and they do not: the state word still wins.
        let mut term = Terminal::new(TestBackend::new(18, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("answer"), "state word garbled:\n{text}");
        assert!(
            !text.contains("basic"),
            "chip survived on the back:\n{text}"
        );
    }

    #[test]
    fn an_image_card_drops_a_long_chip_rather_than_cutting_the_state_word() {
        // 80x24 is the stock terminal, and a 45% image pane -- pinned here,
        // since the arithmetic is the test -- leaves the card 44 cells, i.e.
        // 42 inside its border. A stock Anki model name plus the type-in
        // marker wants 39 of them beside an 11-cell `─ question `, which does
        // not fit, so the frame used to overwrite `question`.
        let mut card = some_type_card(1).unwrap();
        card.model_name = "Basic (type in the answer)".into();
        let mut a = app_with_config(vec![Some(card)], wide_pane_config());
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let picker = ratatui_image::picker::Picker::halfblocks();
        a.image = Some(picker.new_resize_protocol(image::DynamicImage::new_rgb8(8, 8)));
        a.image_label = Some("halfblocks \u{b7} 8\u{d7}8".into());
        a.picker = Some(picker);
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("question"), "state word garbled:\n{text}");
        assert!(
            !text.contains("type in the answer"),
            "chip kept beside a state word it cannot fit next to:\n{text}"
        );
        // The image pane is the other frame on this row and keeps both of its
        // titles, so the card's loss is the card's own geometry, not a global
        // stand-down.
        assert!(text.contains("halfblocks"), "image label lost too:\n{text}");
    }

    #[test]
    fn a_narrow_deck_box_keeps_its_title_and_drops_the_count() {
        // Same collision on the picker's box: at width 17 the right title
        // starts on the `s` of `decks`, so the box used to read
        // `╭─ deck 1 deck ─╮`. The word naming the box outranks its size.
        let mut a = app_with(vec![]);
        let mut term = Terminal::new(TestBackend::new(17, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("decks"), "box title garbled:\n{text}");
        assert!(
            !text.contains("1 deck"),
            "count kept beside a title it cannot fit next to:\n{text}"
        );

        // Two cells wider both titles fit, and then both are drawn: the guard
        // must be a measurement, not a blanket refusal.
        let mut term = Terminal::new(TestBackend::new(19, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("decks"), "box title lost:\n{text}");
        assert!(
            text.contains("1 deck"),
            "count dropped when it fits:\n{text}"
        );
    }
}
