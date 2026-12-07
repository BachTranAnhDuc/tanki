//! The review screen's geometry: the vertical row split, the horizontal
//! text/image split, the card panel's regions and body inset, and the
//! rule-sentinel expansion that needs the drawn body width.

use crate::app::Side;
use crate::render::RULE_SENTINEL;
use crate::ui::chrome::{COLUMN_MAX, PANEL_LEFT};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span, Text};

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

/// Width of the centred review column. Text keeps [`COLUMN_MAX`] cells; a
/// card with a picture grows the column so the picture gets its configured
/// share on top of that rather than out of the reading width.
pub(super) fn column_cap(has_image: bool, image_width_percent: u16) -> u16 {
    if !has_image {
        return COLUMN_MAX;
    }
    let image = u32::from(image_width_percent.clamp(10, 60));
    (u32::from(COLUMN_MAX) * 100 / (100 - image)) as u16
}

/// Terminals shorter than this lose the card's panel, the gap rows, the grade
/// pills and the separate progress row. The panel, a progress hairline, the
/// pills and their hints are nine rows of chrome; below this the card needs
/// the rows back.
pub(super) const COMPACT_ROWS: u16 = 22;

/// Narrowest column that can hold four grade pills; narrower columns get the
/// single-row grade list instead.
pub(super) const PILLS_MIN_WIDTH: u16 = 50;

/// Rows a grade (or reveal) pill occupies.
pub(super) const PILL_ROWS: u16 = 3;

pub(super) fn state_label(side: &Side) -> &'static str {
    match side {
        Side::Front => "question",
        Side::Back => "answer",
    }
}

/// Where each part of the review screen sits.
pub(super) struct ReviewRows {
    /// Frameless card, one merged header row, rule above the keys.
    pub compact: bool,
    pub header: Rect,
    /// The progress hairline; roomy layouts only (compact merges it into the
    /// header).
    pub progress: Option<Rect>,
    pub card: Rect,
    pub strip: Option<Rect>,
    /// Hairline above the keys; compact only.
    pub rule: Option<Rect>,
    /// Grade pills (back) or the reveal pill (front).
    pub pills: Option<Rect>,
    pub keys: Rect,
}

#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Header,
    Progress,
    Card,
    Strip,
    Rule,
    Pills,
    Keys,
}

/// Vertical split for the review screen. Roomy: header, progress hairline,
/// gap, card, gap, [strip, gap], pills, gap, keys. A column too narrow for
/// pills drops them and their gap. `strip_rows` is 0 on a non-type card,
/// which has nothing to put between the card and the footer, and 2 when the
/// back's diff needs a row each for `you` and `ans`.
///
/// Compact spends four rows of chrome, not nine: header, rule, keys and the
/// strip; the card is the only thing that takes the slack.
pub(super) fn review_rows(area: Rect, strip_rows: u16) -> ReviewRows {
    let compact = area.height < COMPACT_ROWS;
    let pills = !compact && area.width >= PILLS_MIN_WIDTH;
    let gap = || (None, Constraint::Length(1));
    let mut slots: Vec<(Option<Slot>, Constraint)> =
        vec![(Some(Slot::Header), Constraint::Length(1))];
    if compact {
        slots.push((Some(Slot::Card), Constraint::Min(3)));
        if strip_rows > 0 {
            slots.push((Some(Slot::Strip), Constraint::Length(strip_rows)));
        }
        slots.push((Some(Slot::Rule), Constraint::Length(1)));
    } else {
        slots.push((Some(Slot::Progress), Constraint::Length(1)));
        slots.push(gap());
        slots.push((Some(Slot::Card), Constraint::Min(3)));
        slots.push(gap());
        if strip_rows > 0 {
            slots.push((Some(Slot::Strip), Constraint::Length(strip_rows)));
            slots.push(gap());
        }
        if pills {
            slots.push((Some(Slot::Pills), Constraint::Length(PILL_ROWS)));
            slots.push(gap());
        }
    }
    slots.push((Some(Slot::Keys), Constraint::Length(1)));

    let rects = Layout::default()
        .direction(Direction::Vertical)
        .constraints(slots.iter().map(|(_, c)| *c))
        .split(area);
    let find = |wanted: Slot| {
        slots
            .iter()
            .position(|(slot, _)| *slot == Some(wanted))
            .map(|i| rects[i])
    };
    ReviewRows {
        compact,
        header: find(Slot::Header).unwrap_or(area),
        progress: find(Slot::Progress),
        card: find(Slot::Card).unwrap_or(area),
        strip: find(Slot::Strip),
        rule: find(Slot::Rule),
        pills: find(Slot::Pills),
        keys: find(Slot::Keys).unwrap_or(area),
    }
}

/// The three parts of a panel card: a header for the state word, the body
/// proper, and a footer for the progress. Whichever cannot be afforded comes
/// back zero-height and the body takes the rows.
pub(super) struct CardRegions {
    pub header: Rect,
    pub body: Rect,
    pub footer: Rect,
}

pub(super) fn card_regions(inner: Rect) -> CardRegions {
    let row = |y: u16, height: u16| Rect {
        y: inner.y + y,
        height,
        ..inner
    };
    match inner.height {
        // A padded panel: a blank row, the header, a blank row, the body,
        // the footer and a blank row.
        h if h >= 9 => CardRegions {
            header: row(1, 1),
            body: row(3, h - 5),
            footer: row(h - 2, 1),
        },
        // Header, a blank row, the body, and a footer.
        h if h >= 6 => CardRegions {
            header: row(0, 1),
            body: row(2, h - 3),
            footer: row(h - 1, 1),
        },
        // The state word is the one thing a card must keep.
        h if h >= 3 => CardRegions {
            header: row(0, 1),
            body: row(1, h - 1),
            footer: row(h, 0),
        },
        h => CardRegions {
            header: row(0, 0),
            body: row(0, h),
            footer: row(h, 0),
        },
    }
}

/// Insets a frameless (compact) card's body: a plain margin, less on a
/// terminal too narrow to pay for it.
pub(super) fn card_body(area: Rect) -> Rect {
    let left = PANEL_LEFT.min(area.width);
    Rect {
        x: area.x + left,
        width: area.width.saturating_sub(left + 1),
        ..area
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
    fn the_column_keeps_its_reading_width_when_a_picture_joins_it() {
        assert_eq!(column_cap(false, 30), 88);
        // 30 % of the column is the picture, so the text keeps 87 cells.
        let cap = column_cap(true, 30);
        assert_eq!(cap, 125);
        let (text, _) = image_area_and_body(Rect::new(0, 0, cap, 20), 30);
        assert!(text.width >= 87, "text squeezed to {}", text.width);
    }

    #[test]
    fn a_roomy_review_is_nine_rows_of_chrome_around_the_card() {
        let r = review_rows(Rect::new(0, 0, 80, 30), 0);
        assert!(!r.compact);
        assert_eq!(r.header.y, 0);
        assert_eq!(r.progress.map(|p| p.y), Some(1));
        assert_eq!(r.card.y, 3, "header, hairline, gap, then the card");
        assert_eq!(r.card.height, 30 - 9, "the card takes the slack");
        assert_eq!(r.pills.map(|p| p.height), Some(PILL_ROWS));
        assert_eq!(r.keys.y, 29, "hints sit on the last row");
        assert!(r.rule.is_none() && r.strip.is_none());
    }

    #[test]
    fn a_stacked_diff_reserves_both_its_rows() {
        // Sizing the strip from `!strip.is_empty()` instead of its length
        // clips the `ans` row.
        let r = review_rows(Rect::new(0, 0, 80, 30), 2);
        assert_eq!(r.strip.map(|s| s.height), Some(2));
        assert_eq!(
            r.card.height,
            30 - 9 - 3,
            "strip and its gap come out of the card"
        );
    }

    #[test]
    fn compact_applies_below_the_threshold_only() {
        let at = review_rows(Rect::new(0, 0, 80, COMPACT_ROWS), 1);
        assert!(!at.compact && at.progress.is_some() && at.rule.is_none());
        let below = review_rows(Rect::new(0, 0, 80, COMPACT_ROWS - 1), 1);
        assert!(below.compact && below.progress.is_none() && below.pills.is_none());
        // Four rows of chrome plus the strip; the card follows the merged row
        // directly and takes everything else.
        assert_eq!(below.card.y, 1);
        assert_eq!(below.card.height, COMPACT_ROWS - 1 - 4);
        assert_eq!(below.rule.map(|r| r.height), Some(1));
    }

    #[test]
    fn a_column_too_narrow_for_four_pills_gets_the_single_row_footer() {
        let r = review_rows(Rect::new(0, 0, PILLS_MIN_WIDTH - 1, 30), 0);
        assert!(!r.compact);
        assert!(r.pills.is_none());
        assert_eq!(r.card.height, 30 - 5, "no pills and no gap above the keys");
        let r = review_rows(Rect::new(0, 0, PILLS_MIN_WIDTH, 30), 0);
        assert!(r.pills.is_some());
    }

    #[test]
    fn a_card_keeps_its_state_row_however_short_it_is() {
        let inner = Rect::new(3, 5, 60, 12);
        let r = card_regions(inner);
        assert_eq!(
            (r.header.y, r.header.height),
            (6, 1),
            "one padding row above"
        );
        assert_eq!((r.body.y, r.body.height), (8, 7));
        assert_eq!(
            (r.footer.y, r.footer.height),
            (15, 1),
            "one padding row below"
        );

        let snug = card_regions(Rect::new(0, 0, 40, 7));
        assert_eq!((snug.header.y, snug.body.y, snug.footer.y), (0, 2, 6));

        let short = card_regions(Rect::new(0, 0, 40, 4));
        assert_eq!(short.header.height, 1, "state word survives a short card");
        assert_eq!(short.footer.height, 0, "footer is the first thing to go");
        assert_eq!(short.body.height, 3);

        let flat = card_regions(Rect::new(0, 0, 40, 2));
        assert_eq!((flat.header.height, flat.body.height), (0, 2));
    }
}
