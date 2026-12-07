//! Chrome shared by every screen: the centred reading column, tinted panels,
//! letter-spaced micro-labels, count chips, keycap hint rows, and the thin
//! frame the image pane keeps.

use crate::render::Theme;
use crate::ui::text::clamp_spans;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

/// Widest the review and picker columns grow. Past this, line length stops
/// being readable and the count columns drift away from their names.
pub(super) const COLUMN_MAX: u16 = 88;

/// Widest the summary and error panels grow.
pub(super) const NARROW_MAX: u16 = 72;

/// Cells a panel spends on its left rail and padding before text starts.
pub(super) const PANEL_LEFT: u16 = 3;

/// Cells a panel keeps clear on its right.
pub(super) const PANEL_RIGHT: u16 = 2;

/// The one-cell rail drawn down the left edge of a panel, a pill, or the
/// selected picker row: the state or grade cue in a colour.
pub(super) const RAIL: &str = "\u{258e}";

/// `area` narrowed to at most `max` cells and centred horizontally.
pub(super) fn column(area: Rect, max: u16) -> Rect {
    let width = area.width.min(max);
    Rect {
        x: area.x + (area.width - width) / 2,
        width,
        ..area
    }
}

/// `area` cut to `rows` and centred vertically, or the whole of it when it is
/// not taller than that.
pub(super) fn centred_block(area: Rect, rows: u16) -> Rect {
    if area.height <= rows {
        return area;
    }
    Rect {
        y: area.y + (area.height - rows) / 2,
        height: rows,
        ..area
    }
}

/// `QUESTION` -> `Q U E S T I O N`: uppercase, one space between letters and
/// three between words. The micro-label voice every screen's chrome shares.
pub(super) fn spaced(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for (w, word) in text.split_whitespace().enumerate() {
        if w > 0 {
            out.push_str("   ");
        }
        for (i, ch) in word.chars().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.extend(ch.to_uppercase());
        }
    }
    out
}

/// A micro-label span in `style`.
pub(super) fn label(text: &str, style: Style) -> Span<'static> {
    Span::styled(spaced(text), style)
}

/// [`label`], but plain uppercase when the letter-spaced form cannot fit
/// `width`: a state word cut in half is worse than one set tighter.
pub(super) fn label_fit(text: &str, style: Style, width: u16) -> Span<'static> {
    let wide = label(text, style);
    if wide.width() <= width as usize {
        wide
    } else {
        Span::styled(text.to_uppercase(), style)
    }
}

/// Paints `area` with `style` (a background tint) without touching the text
/// already there.
pub(super) fn paint(frame: &mut Frame, area: Rect, style: Style) {
    frame.render_widget(Block::default().style(style), area);
}

/// A tinted panel: the surface background over `area`, plus an optional
/// one-cell rail down its left edge in `rail`'s colour. Returns the area text
/// belongs in, inset by [`PANEL_LEFT`] and [`PANEL_RIGHT`] (less on a terminal
/// too narrow to pay for them).
///
/// The rail is the state cue down the card's left edge. A coloured column,
/// unlike a filled background alone, stays legible beside kitty graphics.
pub(super) fn panel(frame: &mut Frame, area: Rect, rail: Option<Style>, theme: &Theme) -> Rect {
    paint(frame, area, theme.surface);
    if let Some(style) = rail {
        if area.width > 0 && area.height > 0 {
            let bar = vec![Line::from(Span::styled(RAIL, style)); area.height as usize];
            frame.render_widget(Paragraph::new(bar), Rect { width: 1, ..area });
        }
    }
    let left = PANEL_LEFT.min(area.width);
    let right = PANEL_RIGHT.min(area.width - left);
    Rect {
        x: area.x + left,
        width: area.width - left - right,
        ..area
    }
}

/// One row with `left` against the start and `right` against the end, the
/// fill between them blank. When both cannot fit with a two-cell gap, `right`
/// is the one that goes: `left` names what the row is for.
///
/// Measured off the built spans, so renaming a label cannot leave the guard
/// lying.
pub(super) fn split_row(
    left: Vec<Span<'static>>,
    right: Vec<Span<'static>>,
    width: u16,
) -> Line<'static> {
    let width = width as usize;
    let left_w: usize = left.iter().map(|s| s.width()).sum();
    let right_w: usize = right.iter().map(|s| s.width()).sum();
    let mut spans = left;
    if !right.is_empty() && left_w + 2 + right_w <= width {
        spans.push(Span::raw(" ".repeat(width - left_w - right_w)));
        spans.extend(right);
    }
    Line::from(clamp_spans(spans, width))
}

/// A tinted `LABEL value` chip: dim label, coloured value, raised background.
pub(super) fn chip(
    label: &str,
    value: &str,
    value_style: Style,
    theme: &Theme,
) -> Vec<Span<'static>> {
    let on = |style: Style| style.patch(theme.raised);
    vec![
        Span::styled(format!(" {} ", label.to_uppercase()), on(theme.dim)),
        Span::styled(format!("{value} "), on(value_style)),
    ]
}

/// Anki's three queue counts as `NEW` / `LRN` / `DUE` chips in their queue
/// colours, one space apart. The header and the picker's wordmark row share it.
pub(super) fn queue_chips(counts: (u32, u32, u32), theme: &Theme) -> Vec<Span<'static>> {
    let (new, learn, review) = counts;
    let mut chips = chip("new", &new.to_string(), theme.queue_new, theme);
    chips.push(Span::raw(" "));
    chips.extend(chip("lrn", &learn.to_string(), theme.queue_learn, theme));
    chips.push(Span::raw(" "));
    chips.extend(chip("due", &review.to_string(), theme.queue_review, theme));
    chips
}

/// The thin rounded frame the image pane keeps (a kitty image sits better
/// inside a border than on a bare tint). The title word is the micro-label;
/// the border is always `theme.rule`.
///
/// ratatui places the left and the right title independently from the same
/// titles area (`width` less the frame's own side cells), left first, and then
/// lets the right one overwrite whatever it lands on -- so two titles that do
/// not both fit garble each other rather than one of them yielding. When they
/// cannot both fit the right one is dropped. Measured off the built lines plus
/// the border's own cells, so renaming a title or repadding a span cannot
/// leave the guard lying.
pub(super) fn framed(
    left: Span<'static>,
    right: Option<Span<'static>>,
    width: u16,
    theme: &Theme,
) -> Block<'static> {
    const BORDERS: Borders = Borders::ALL;
    // ratatui starts a title one cell after the corner, so the leading `─` is
    // what makes the frame read `╭─ title ─…` as drawn.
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

/// One keycap hint: the key as a raised chip, then its word dim.
fn keycap(key: &str, word: &str, theme: &Theme) -> Vec<Span<'static>> {
    vec![
        Span::styled(format!(" {key} "), theme.keycap),
        Span::styled(format!(" {word}"), theme.dim),
    ]
}

/// One row of keycap hints. Whole hints only: a hint that does not fit is
/// dropped along with every one after it, because half a keycap reads as a
/// different key.
pub(super) fn hint_line(pairs: &[(&str, &str)], width: u16, theme: &Theme) -> Line<'static> {
    let width = width as usize;
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut used = 0usize;
    for (i, (key, word)) in pairs.iter().enumerate() {
        let hint = keycap(key, word, theme);
        let hint_w: usize = hint.iter().map(|s| s.width()).sum();
        let gap = if i > 0 { 3 } else { 0 };
        if used + gap + hint_w > width {
            break;
        }
        if gap > 0 {
            spans.push(Span::raw(" ".repeat(gap)));
        }
        spans.extend(hint);
        used += gap + hint_w;
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        // A 45% pane at width 80 is 36 cells, which fits `IMAGE` and the
        // label with room to spare -- the label's own fitting rule is the
        // subject of the next test, not this one.
        let mut a = app_with_image_config(wide_pane_config());
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("IMAGE"), "pane title missing:\n{text}");
        assert!(
            text.contains("halfblocks \u{b7} 8\u{d7}8"),
            "protocol/size label missing:\n{text}"
        );
        // The picture keeps its frame; the card beside it is a tinted panel
        // with no border of its own, so there is exactly one frame corner.
        assert_eq!(
            text.matches('\u{256d}').count(),
            1,
            "only the image pane is framed:\n{text}"
        );
    }

    #[test]
    fn narrow_image_pane_drops_the_label_but_keeps_the_title() {
        // Two titles on one short edge would collide; the label is the one
        // that goes, never the `IMAGE` word that names the pane.
        let mut a = app_with_image();
        let mut term = Terminal::new(TestBackend::new(34, 24)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("IMAGE"), "pane title missing:\n{text}");
        assert!(
            !text.contains("halfblocks"),
            "label should be dropped when it cannot fit:\n{text}"
        );
    }

    #[test]
    fn a_narrow_card_keeps_the_state_word_whole_and_drops_the_chip() {
        // The panel's inner width is the terminal's less five cells. The
        // letter-spaced `Q U E S T I O N` is 15 of them, `A N S W E R` 11,
        // and the chip (`BASIC`, 5) needs a two-cell gap on top.
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let draw_at = |a: &mut _, width: u16| {
            let mut term = Terminal::new(TestBackend::new(width, 30)).unwrap();
            term.draw(|f| draw(f, a)).unwrap();
            buffer_text(&term)
        };

        // 21 inner cells fit the question word, but not the chip beside it
        // (15 + 2 + 5 = 22).
        let text = draw_at(&mut a, 26);
        assert!(
            text.contains("Q U E S T I O N"),
            "state word garbled:\n{text}"
        );
        assert!(
            !text.contains("BASIC"),
            "chip kept beside a state word it cannot fit next to:\n{text}"
        );

        // `answer` is four cells shorter, and that is exactly the difference
        // between fitting a chip beside it and not: the guard is a
        // measurement of the two titles, not a blanket refusal below some
        // width.
        a.handle(Action::Reveal).unwrap();
        let text = draw_at(&mut a, 23);
        assert!(
            text.contains("A N S W E R") && text.contains("BASIC"),
            "both titles fit on the back and must both be drawn:\n{text}"
        );
        let text = draw_at(&mut a, 22);
        assert!(text.contains("A N S W E R"), "state word garbled:\n{text}");
        assert!(
            !text.contains("BASIC"),
            "chip survived on the back:\n{text}"
        );

        // Too narrow for the spaced form the word sets tighter instead of
        // being cut.
        let text = draw_at(&mut a, 14);
        assert!(text.contains("ANSWER"), "state word cut at 14:\n{text}");
    }

    #[test]
    fn an_image_card_drops_a_long_chip_rather_than_cutting_the_state_word() {
        // 80x24 is the stock terminal, and a 45% image pane -- pinned here,
        // since the arithmetic is the test -- leaves the card 44 cells, i.e.
        // 39 inside its panel. A stock Anki model name plus the type-in
        // marker wants 36 of them beside a 15-cell `Q U E S T I O N`, which
        // does not fit.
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
        assert!(
            text.contains("Q U E S T I O N"),
            "state word garbled:\n{text}"
        );
        assert!(
            !text.contains("TYPE IN THE ANSWER"),
            "chip kept beside a state word it cannot fit next to:\n{text}"
        );
        // The image pane is the other frame on this row and keeps both of its
        // titles, so the card's loss is the card's own geometry, not a global
        // stand-down.
        assert!(text.contains("halfblocks"), "image label lost too:\n{text}");
    }

    #[test]
    fn micro_labels_are_uppercase_and_letter_spaced() {
        assert_eq!(spaced("question"), "Q U E S T I O N");
        assert_eq!(
            spaced("session complete"),
            "S E S S I O N   C O M P L E T E"
        );
        assert_eq!(spaced(""), "");
    }

    #[test]
    fn the_column_is_centred_and_never_wider_than_its_cap() {
        let col = column(Rect::new(0, 0, 200, 40), 88);
        assert_eq!((col.x, col.width, col.height), (56, 88, 40));
        // A terminal narrower than the cap is used whole.
        let col = column(Rect::new(0, 0, 60, 40), 88);
        assert_eq!((col.x, col.width), (0, 60));
    }

    #[test]
    fn a_hint_row_drops_whole_hints_from_the_right_never_half_a_keycap() {
        let theme = Theme::default();
        let pairs = [("space", "reveal"), ("r", "replay"), ("q", "quit")];
        let text_of = |width: u16| -> (usize, String) {
            let line = hint_line(&pairs, width, &theme);
            (
                line.width(),
                line.spans.iter().map(|s| s.content.as_ref()).collect(),
            )
        };
        let (full_w, full) = text_of(200);
        assert!(full.contains("space") && full.contains("replay") && full.contains("quit"));
        for width in 0..=full_w as u16 {
            let (w, text) = text_of(width);
            assert!(w <= width as usize, "overflow at {width}: {text:?}");
            // A key is only ever on screen with its own word.
            for (key, word) in pairs {
                assert_eq!(
                    text.contains(&format!(" {key} ")),
                    text.contains(&format!(" {word}")),
                    "half a hint at width {width}: {text:?}"
                );
            }
        }
    }

    #[test]
    fn a_narrow_deck_panel_keeps_its_title_and_drops_the_count() {
        // The row holds a three-cell indent, the nine-cell `D E C K S`, a
        // two-cell gap and the count with its two-cell margin: 22 cells. The
        // word naming the panel outranks its size.
        let mut a = app_with(vec![]);
        let mut term = Terminal::new(TestBackend::new(21, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("D E C K S"), "panel title garbled:\n{text}");
        assert!(
            !text.contains("1 deck"),
            "count kept beside a title it cannot fit next to:\n{text}"
        );

        // One cell wider both fit, and then both are drawn: the guard must be
        // a measurement, not a blanket refusal.
        let mut term = Terminal::new(TestBackend::new(22, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("D E C K S"), "panel title lost:\n{text}");
        assert!(
            text.contains("1 deck"),
            "count dropped when it fits:\n{text}"
        );
    }
}
