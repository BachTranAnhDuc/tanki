//! Chrome shared by every screen: the centred reading column, the outline
//! and what its edges carry, tinted buttons, and the key hint rows.

use crate::render::Theme;
use crate::ui::text::clamp_spans;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

/// Widest the review and picker columns grow. Past this, line length stops
/// being readable and the count columns drift away from their names.
pub(super) const COLUMN_MAX: u16 = 88;

/// Widest the summary and error boxes grow.
pub(super) const NARROW_MAX: u16 = 72;

/// Cells kept clear between an outline and the text inside it.
pub(super) const PAD: u16 = 2;

/// The four grades, in the order of the keys that give them.
pub(super) const GRADES: [&str; 4] = ["Again", "Hard", "Good", "Easy"];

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

/// Draws the square outline of `area` in `style`, on the terminal's own
/// background, with `top` and `bottom` between its corners (see [`edge`]).
/// Returns the area inside it.
pub(super) fn outline(
    frame: &mut Frame,
    area: Rect,
    style: Style,
    top: Line<'static>,
    bottom: Line<'static>,
) -> Rect {
    let block = Block::bordered().border_style(style);
    let inside = block.inner(area);
    frame.render_widget(block, area);
    // The top last: on a box one row high it is the edge that names it.
    for (line, y) in [(bottom, area.bottom().saturating_sub(1)), (top, area.y)] {
        let between = Rect {
            y,
            height: 1,
            ..inside
        };
        frame.render_widget(Paragraph::new(line), between.intersection(area));
    }
    inside
}

/// Where the text goes in an [`outline`] around `area`, before it is drawn.
pub(super) fn text_area(area: Rect) -> Rect {
    padded(Block::bordered().inner(area))
}

/// `inside` an outline, less the cells its text keeps clear of the lines.
pub(super) fn padded(inside: Rect) -> Rect {
    let left = PAD.min(inside.width);
    let right = PAD.min(inside.width - left);
    Rect {
        x: inside.x + left,
        width: inside.width - left - right,
        ..inside
    }
}

/// One horizontal edge of an outline, `width` cells between its corners:
/// `─ left ───── right ─`, the line in `line`.
///
/// Neither text is ever cut. When both do not fit it is `right` that goes:
/// `left` names what the box is.
pub(super) fn edge(
    left: Vec<Span<'static>>,
    right: Vec<Span<'static>>,
    width: u16,
    line: Style,
) -> Line<'static> {
    let width = width as usize;
    let cells = |text: &[Span<'static>]| match text.iter().map(|s| s.width()).sum::<usize>() {
        0 => 0,
        text => text + 3, // a line cell at the corner and a space either side
    };
    let (left_w, right_w) = (cells(&left), cells(&right));
    let has_left = left_w > 0 && left_w <= width;
    // One cell of line at least, or the two would read as one title.
    let has_right = right_w > 0 && left_w + 1 + right_w <= width;
    let run = |n: usize| Span::styled("\u{2500}".repeat(n), line);
    let mut spans = Vec::new();
    let mut rest = width;
    if has_left {
        spans.extend([run(1), Span::raw(" ")]);
        spans.extend(left);
        spans.push(Span::raw(" "));
        rest -= left_w;
    }
    spans.push(run(rest - if has_right { right_w } else { 0 }));
    if has_right {
        spans.push(Span::raw(" "));
        spans.extend(right);
        spans.extend([Span::raw(" "), run(1)]);
    }
    Line::from(spans)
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

/// `text` as a button: a cell of padding either side, all on the faint tint.
pub(super) fn button(text: Vec<Span<'static>>, theme: &Theme) -> Vec<Span<'static>> {
    let pad = || Span::raw(" ");
    std::iter::once(pad())
        .chain(text)
        .chain(std::iter::once(pad()))
        // The tint goes under each span's own colour, which outranks the
        // tint's.
        .map(|s| Span::styled(s.content, theme.raised.patch(s.style)))
        .collect()
}

/// One row of key hints, each a key on the button tint and then its word.
/// Whole hints only: a hint that does not fit is dropped along with every one
/// after it, because half a key reads as a different key.
pub(super) fn hint_line(pairs: &[(&str, &str)], width: u16, theme: &Theme) -> Line<'static> {
    const GAP: usize = 2;
    let width = width as usize;
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut used = 0usize;
    for (i, (key, word)) in pairs.iter().enumerate() {
        let mut hint = button(vec![Span::styled(key.to_string(), theme.key)], theme);
        hint.push(Span::styled(format!(" {word}"), theme.dim));
        let hint_w: usize = hint.iter().map(|s| s.width()).sum();
        let gap = if i > 0 { GAP } else { 0 };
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
                    text.contains(word),
                    "half a hint at width {width}: {text:?}"
                );
            }
        }
    }
}
