//! The review screen's geometry: the vertical row split, the horizontal
//! text/image split, the card's frame and body inset, and the rule-sentinel
//! expansion that needs the drawn body width.

use crate::app::Side;
use crate::render::{Theme, RULE_SENTINEL};
use crate::ui::chrome::framed;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::Block;

/// Splits a review body area into `(text_area, image_area)` when an image
/// pane should be shown, giving the image `width_percent` of the width.
/// Kept as a standalone helper so layout math is testable independent of
/// `App` state.
///
/// `width_percent` is clamped to 10..=60: the caller's value comes from
/// config, and neither a pane too narrow to frame a picture nor one that
/// starves the card text is worth honouring literally.
pub(super) fn image_area_and_body(area: Rect, width_percent: u16) -> (Rect, Rect) {
    let image = width_percent.clamp(10, 60);
    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(100 - image),
            Constraint::Percentage(image),
        ])
        .split(area);
    (split[0], split[1])
}

/// Terminals shorter than this lose the card's frame, both gap rows, and the
/// separate progress row, which merges into the status row. Seven rows of
/// chrome plus a frame leave a 20-row terminal 11 rows of card, which is
/// still worth framing; below that the frame is what the body needs back.
pub(super) const COMPACT_ROWS: u16 = 20;

pub(super) fn state_label(side: &Side) -> &'static str {
    match side {
        Side::Front => "question",
        Side::Back => "answer",
    }
}

/// Vertical split for the review screen: status, progress, gap, card, gap,
/// [strip], rule, keys. `strip_rows` is 0 on a non-type card, which has
/// nothing to put between the card and the hint row, and 2 when the back's
/// diff needs a row each for `you` and `ans`.
///
/// Compact spends four rows on chrome, not five: the status and progress rows
/// are one merged row there, as the design's compact frame draws them.
pub(super) fn review_constraints(height: u16, strip_rows: u16) -> Vec<Constraint> {
    let compact = height < COMPACT_ROWS;
    let mut c = vec![Constraint::Length(1)]; // status (merged when compact)
    if !compact {
        c.push(Constraint::Length(1)); // progress
        c.push(Constraint::Length(1)); // gap
    }
    c.push(Constraint::Min(3)); // card
    if !compact {
        c.push(Constraint::Length(1)); // gap
    }
    if strip_rows > 0 {
        c.push(Constraint::Length(strip_rows));
    }
    c.push(Constraint::Length(1)); // rule
    c.push(Constraint::Length(1)); // keys
    c
}

/// The card's frame: state word on the left, card-type chip on the right.
/// Colour lives on the title word, never on the border.
pub(super) fn card_block(side: &Side, chip: &str, width: u16, theme: &Theme) -> Block<'static> {
    let state = match side {
        Side::Front => Span::styled(state_label(side), theme.state_front),
        Side::Back => Span::styled(state_label(side), theme.state_back),
    };
    framed(
        state,
        Some(Span::styled(chip.to_string(), theme.dim)),
        width,
        theme,
    )
}

/// Insets a card's body from its area: the state rail plus a text margin and a
/// blank top row when the card is framed, a plain margin when it is not.
/// Degrades to whatever fits on a terminal too narrow to pay for them.
pub(super) fn card_body(area: Rect, framed: bool) -> Rect {
    let left = u16::min(if framed { 4 } else { 3 }, area.width);
    let top = u16::from(framed && area.height >= 3);
    Rect {
        x: area.x + left,
        y: area.y + top,
        width: area.width.saturating_sub(left + 1),
        height: area.height - top,
    }
}

/// Replaces each [`RULE_SENTINEL`] line with a rule of the real inner width.
/// `render_side` emits the sentinel because it cannot know how wide the body
/// will be drawn, and the width changes on every terminal resize.
pub(super) fn expand_rules(text: Text<'static>, width: u16) -> Text<'static> {
    let lines = text
        .lines
        .into_iter()
        .map(|line| {
            let is_rule = line.spans.len() == 1 && line.spans[0].content == RULE_SENTINEL;
            if !is_rule {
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
    fn image_pane_takes_its_configured_share_of_the_width() {
        let area = Rect::new(0, 0, 100, 20);
        let (text, image) = image_area_and_body(area, 30);
        assert_eq!((text.width, image.width), (70, 30));
        assert_eq!(image.x, 70, "image pane sits to the right of the text");
        // Config is a text file: absurd values must land on a usable pane
        // rather than a 1-cell sliver or a card with no room for text.
        let (text, image) = image_area_and_body(area, 0);
        assert_eq!((text.width, image.width), (90, 10));
        let (text, image) = image_area_and_body(area, 95);
        assert_eq!((text.width, image.width), (40, 60));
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
    fn review_constraints_are_seven_rows_of_chrome_with_a_strip() {
        let c = review_constraints(30, 1);
        assert_eq!(c.len(), 8, "status, bar, gap, card, gap, strip, rule, keys");
        assert_eq!(c[3], Constraint::Min(3), "the card takes the slack");
        // A stacked diff must reserve both its rows: sizing the strip from
        // `!strip.is_empty()` instead of its length clips the `ans` row.
        assert_eq!(review_constraints(30, 2)[5], Constraint::Length(2));
    }

    #[test]
    fn compact_drops_the_gaps_below_the_threshold_only() {
        // At the threshold the framed list still fits; one row below it the
        // card is worth more than the frame, both gaps, and a progress row of
        // its own -- four rows of chrome with a strip, not five.
        assert_eq!(review_constraints(COMPACT_ROWS, 1).len(), 8);
        assert_eq!(review_constraints(COMPACT_ROWS - 1, 1).len(), 5);
        assert_eq!(review_constraints(COMPACT_ROWS - 1, 0).len(), 4);
        // The merged row is one row, and the card is still what takes the
        // slack: a merge that left an empty second row would keep the length
        // but push the card down.
        let c = review_constraints(COMPACT_ROWS - 1, 1);
        assert_eq!(c[0], Constraint::Length(1), "merged status row");
        assert_eq!(c[1], Constraint::Min(3), "the card follows it directly");
    }

    #[test]
    fn review_constraints_drop_the_strip_when_absent() {
        let c = review_constraints(30, 0);
        assert_eq!(c.len(), 7);
    }
}
