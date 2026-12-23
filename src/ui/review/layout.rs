//! The review screen's geometry: the vertical row split, the horizontal
//! text/picture split, and the rule-sentinel expansion that needs the drawn
//! body width.

use crate::app::Side;
use crate::render::{CardTable, RULE_SENTINEL, TABLE_SENTINEL};
use crate::ui::chrome::{COLUMN_MAX, PAD};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span, Text};

/// Splits the area inside a card into `(text, picture)`, giving the picture
/// `width_percent` of the width and keeping it clear of the text. Kept as a
/// standalone helper so layout math is testable independent of `App` state.
///
/// `width_percent` is clamped to 10..=60: the caller's value comes from
/// config, and neither a picture too narrow to make out nor one that starves
/// the card text is worth honouring literally.
pub(super) fn text_and_picture(area: Rect, width_percent: u16) -> (Rect, Rect) {
    let picture = width_percent.clamp(10, 60);
    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(100 - picture),
            Constraint::Percentage(picture),
        ])
        .split(area);
    let text = Rect {
        width: split[0].width.saturating_sub(PAD),
        ..split[0]
    };
    (text, split[1])
}

/// Width of the centred review column. Text keeps [`COLUMN_MAX`] cells; a
/// card with a picture grows the column so the picture gets its configured
/// share on top of that rather than out of the reading width.
pub(super) fn column_cap(has_picture: bool, width_percent: u16) -> u16 {
    if !has_picture {
        return COLUMN_MAX;
    }
    let picture = u32::from(width_percent.clamp(10, 60));
    (u32::from(COLUMN_MAX) * 100 / (100 - picture)) as u16
}

/// Terminals shorter than this lose the outline, the gap rows and the row of
/// buttons, and merge the header with what the outline carried: together those
/// are eight rows, and below this the card needs them back. At 16 the longest
/// of 27 fronts taken from real decks still fits whole on a full-width column;
/// at 15 it does not.
pub(super) const COMPACT_ROWS: u16 = 16;

pub(super) fn state_label(side: &Side) -> &'static str {
    match side {
        Side::Front => "Question",
        Side::Back => "Answer",
    }
}

/// Where each part of the review screen sits.
pub(super) struct ReviewRows {
    /// No outline, one merged header row, a rule above the keys.
    pub compact: bool,
    pub header: Rect,
    pub card: Rect,
    /// Rule above the keys; compact only.
    pub rule: Option<Rect>,
    /// The grades (back) or the key that turns the card over (front); compact
    /// puts them in the keys row.
    pub actions: Option<Rect>,
    pub keys: Rect,
}

/// Vertical split for the review screen. Roomy: header, gap, card, gap,
/// actions, gap, keys. Compact: header, card, rule, keys. The card is the only
/// thing that takes the slack.
pub(super) fn review_rows(area: Rect) -> ReviewRows {
    let split = |rows: &[Constraint]| {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints(rows)
            .split(area)
    };
    let row = Constraint::Length(1);
    let card = Constraint::Min(3);
    if area.height < COMPACT_ROWS {
        let r = split(&[row, card, row, row]);
        return ReviewRows {
            compact: true,
            header: r[0],
            card: r[1],
            rule: Some(r[2]),
            actions: None,
            keys: r[3],
        };
    }
    let r = split(&[row, row, card, row, row, row, row]);
    ReviewRows {
        compact: false,
        header: r[0],
        card: r[2],
        rule: None,
        actions: Some(r[4]),
        keys: r[6],
    }
}

/// Insets a compact card's text to where it would sit inside an outline, less
/// on the right, which has no line to keep clear of.
pub(super) fn compact_body(area: Rect) -> Rect {
    let left = (PAD + 1).min(area.width);
    Rect {
        x: area.x + left,
        width: area.width.saturating_sub(left + 1),
        ..area
    }
}

/// Whether `line` is nothing but `sentinel`, one of the placeholders the card
/// renderer leaves for things it cannot draw itself.
pub(super) fn is_mark(line: &Line, sentinel: &str) -> bool {
    line.spans.len() == 1 && line.spans[0].content == sentinel
}

/// Lays out each table where its [`TABLE_SENTINEL`] line is, in `width` cells.
pub(super) fn expand_tables(
    lines: Vec<Line<'static>>,
    tables: &[CardTable],
    width: u16,
) -> Vec<Line<'static>> {
    let mut tables = tables.iter();
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        match tables.as_slice().first() {
            Some(table) if is_mark(&line, TABLE_SENTINEL) => {
                out.extend(table.lines(width));
                tables.next();
            }
            _ => out.push(line),
        }
    }
    out
}

/// Replaces each [`RULE_SENTINEL`] line with a rule of the real inner width.
/// `render_side` emits the sentinel because it cannot know how wide the body
/// will be drawn, and the width changes on every terminal resize.
pub(super) fn expand_rules(text: Text<'static>, width: u16) -> Text<'static> {
    let lines = text
        .lines
        .into_iter()
        .map(|line| {
            if !is_mark(&line, RULE_SENTINEL) {
                return line;
            }
            let style = line.spans[0].style;
            Line::from(Span::styled("\u{2500}".repeat(width as usize), style))
        })
        .collect::<Vec<_>>();
    Text::from(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_takes_its_configured_share_of_the_width() {
        let area = Rect::new(0, 0, 100, 20);
        let (text, picture) = text_and_picture(area, 30);
        assert_eq!((text.width, picture.x, picture.width), (68, 70, 30));
        // Config is a text file: absurd values must land on a usable picture
        // rather than a 1-cell sliver or a card with no room for text.
        let (text, picture) = text_and_picture(area, 0);
        assert_eq!((text.width, picture.width), (88, 10));
        let (text, picture) = text_and_picture(area, 95);
        assert_eq!((text.width, picture.width), (38, 60));
    }

    #[test]
    fn rule_sentinel_expands_to_the_body_width() {
        let text = Text::from(vec![
            Line::from("above"),
            Line::from(Span::raw(RULE_SENTINEL)),
            Line::from("below"),
        ]);
        let out = expand_rules(text, 10);
        assert_eq!(
            out.lines[1].spans[0].content.as_ref(),
            "\u{2500}".repeat(10)
        );
        assert_eq!(out.lines[0].spans[0].content.as_ref(), "above");
    }

    #[test]
    fn the_column_grows_when_a_picture_joins_it() {
        assert_eq!(column_cap(false, 30), 88);
        // 30 % of the column is the picture, so the text keeps about what it
        // has without one.
        assert_eq!(column_cap(true, 30), 125);
    }
}
