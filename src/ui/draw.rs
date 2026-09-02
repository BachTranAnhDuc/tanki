use crate::anki::AnkiClient;
use crate::app::{App, Screen, Side, TypeAnswerState};
use crate::render::{DiffKind, DiffSpan, Theme, RULE_SENTINEL};
use crate::ui::chrome::{framed, hint_line};
use crate::ui::done::draw_done;
use crate::ui::error::draw_error;
use crate::ui::picker::draw_picker;
use crate::ui::text::{cell_width, clamp_spans, cut_to_cells, progress_cells};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui::Frame;
use ratatui_image::FilterType;

/// Splits a review body area into `(text_area, image_area)` when an image
/// pane should be shown, giving the image `width_percent` of the width.
/// Kept as a standalone helper so layout math is testable independent of
/// `App` state.
///
/// `width_percent` is clamped to 10..=60: the caller's value comes from
/// config, and neither a pane too narrow to frame a picture nor one that
/// starves the card text is worth honouring literally.
pub fn image_area_and_body(area: Rect, width_percent: u16) -> (Rect, Rect) {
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
const COMPACT_ROWS: u16 = 20;

fn state_label(side: &Side) -> &'static str {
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
fn review_constraints(height: u16, strip_rows: u16) -> Vec<Constraint> {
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
fn card_block(side: &Side, chip: &str, width: u16, theme: &Theme) -> Block<'static> {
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
fn card_body(area: Rect, framed: bool) -> Rect {
    let left = u16::min(if framed { 4 } else { 3 }, area.width);
    let top = u16::from(framed && area.height >= 3);
    Rect {
        x: area.x + left,
        y: area.y + top,
        width: area.width.saturating_sub(left + 1),
        height: area.height - top,
    }
}

/// Status row: the card's deck as a breadcrumb on the left, Anki's three queue
/// counts on the right. The counts are a fixed-width fact, so the breadcrumb
/// gets whatever is left over and is clamped to it.
///
/// The roomy layout only: compact merges this row with the progress row into
/// [`compact_line`], which has the state word and the card type to carry too.
fn status_line(deck: &str, queue: (u32, u32, u32), width: u16, theme: &Theme) -> Line<'static> {
    let (new, learn, review) = queue;
    let counts_len = cell_width(&format!("new {new} \u{b7} lrn {learn} \u{b7} due {review}"));
    let width = width as usize;
    let mut spans = vec![Span::raw("  ")];
    let mut used = 2;
    let budget = width.saturating_sub(used + counts_len + 4);
    let mut crumb: Vec<Span<'static>> = Vec::new();
    for (i, (current, name)) in breadcrumb(deck, budget).into_iter().enumerate() {
        if i > 0 {
            crumb.push(Span::styled(" \u{203a} ", theme.dim));
        }
        crumb.push(Span::styled(
            name,
            if current { theme.bold } else { theme.dim },
        ));
    }
    let crumb = clamp_spans(crumb, budget);
    used += crumb.iter().map(|s| s.width()).sum::<usize>();
    spans.extend(crumb);
    // All or nothing: a clamped count run would render "due 33" as "due 3",
    // and a wrong number is worse than an absent one.
    if width >= used + counts_len + 2 {
        spans.push(Span::raw(" ".repeat(width - used - counts_len - 2)));
        spans.push(Span::styled("new ", theme.dim));
        spans.push(Span::styled(new.to_string(), theme.queue_new));
        spans.push(Span::styled(" \u{b7} lrn ", theme.dim));
        spans.push(Span::styled(learn.to_string(), theme.queue_learn));
        spans.push(Span::styled(" \u{b7} due ", theme.dim));
        spans.push(Span::styled(review.to_string(), theme.queue_review));
        spans.push(Span::raw("  "));
    }
    Line::from(clamp_spans(spans, width))
}

/// Progress row: a filled hairline over a grey track, then `n/total` and the
/// session clock. An unknown total (`0`) drops the `/total` rather than
/// claiming `n/0`.
///
/// The bar is the elastic part, and once it has shrunk to nothing the clock
/// and then the count itself stand down rather than being clamped: `12/4` for
/// `12/40` is a wrong number, where an absent count is only a missing one.
fn progress_line(
    reviewed: u32,
    total: u32,
    elapsed: &str,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let count = if total == 0 {
        reviewed.to_string()
    } else {
        format!("{reviewed}/{total}")
    };
    let width = width as usize;
    // Two cells of margin, three between the bar and the count.
    let count_run = 2 + 3 + cell_width(&count);
    let clock_run = 3 + cell_width(elapsed);
    let count_fits = count_run <= width;
    let clock_fits = count_run + clock_run <= width;
    let bar = if count_fits {
        width - count_run - if clock_fits { clock_run } else { 0 }
    } else {
        // Nothing to report, so the row is all track: a bar with no number
        // still says how far along the session is.
        width.saturating_sub(2)
    } as u16;
    let mut spans = vec![Span::raw("  ")];
    if bar > 0 {
        let (fill, track) = progress_cells(reviewed, total, bar);
        spans.push(Span::styled(
            "\u{2501}".repeat(fill as usize),
            theme.type_good,
        ));
        spans.push(Span::styled("\u{254c}".repeat(track as usize), theme.rule));
    }
    if count_fits {
        spans.push(Span::raw("   "));
        spans.push(Span::styled(reviewed.to_string(), theme.bold));
        if total > 0 {
            spans.push(Span::styled(format!("/{total}"), theme.dim));
        }
        if clock_fits {
            spans.push(Span::styled(format!("   {elapsed}"), theme.dim));
        }
    }
    Line::from(clamp_spans(spans, width))
}

/// Compact mode's one merged row, as the design's compact frame draws it:
///
/// ```text
///  answer  2.2 - Taste  ·  cloze 2/3  ·  12/40  ▰▰▱▱▱▱   1:19
/// ```
///
/// The dissolved card frame can no longer carry the state word or the card
/// type, and there is no second row left to carry the progress, so everything
/// the design says survives inline arrives here.
///
/// The deck name is the elastic part, truncated from the left by
/// [`breadcrumb`] like the roomy status row's. Everything else is reserved
/// ahead of it and stands down in turn once the name would be squeezed past
/// legibility: the clock first (the design's compact list does not even name
/// it), then the gauge, which is a shape rather than a measurement, then the
/// chip. The count run is never cut -- `12/4` for `12/40` is a wrong number,
/// where an absent count is only a missing one.
fn compact_line(
    state: Span<'static>,
    deck: &str,
    chip: &str,
    progress: (u32, u32),
    elapsed: &str,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    /// Cells in the `  ·  ` connective between this row's segments.
    const SEP: usize = 5;
    /// A deck name cut below this says nothing, so everything optional stands
    /// down before the name is squeezed past it.
    const MIN_DECK: usize = 8;
    /// The compact gauge is a glance, not the roomy layout's full-width
    /// hairline: the row has five other things to carry.
    const GAUGE: usize = 8;

    let (reviewed, total) = progress;
    let count = if total == 0 {
        reviewed.to_string()
    } else {
        format!("{reviewed}/{total}")
    };
    let width = width as usize;
    let count_w = cell_width(&count);
    // The mandatory run: leading margin, state word, the `  ·  ` before the
    // count, the count itself, and the trailing margin.
    let fixed = 1 + state.width() + 2 + SEP + count_w + 1;
    let mut chip_run = SEP + cell_width(chip);
    let mut gauge_run = 2 + GAUGE;
    let mut clock_run = 2 + cell_width(elapsed);
    if fixed + chip_run + gauge_run + clock_run + MIN_DECK > width {
        clock_run = 0;
    }
    if fixed + chip_run + gauge_run + MIN_DECK > width {
        gauge_run = 0;
    }
    if fixed + chip_run + MIN_DECK > width {
        chip_run = 0;
    }

    let mut spans = vec![Span::raw(" "), state, Span::raw("  ")];
    let mut used: usize = spans.iter().map(|s| s.width()).sum();
    let budget = width.saturating_sub(fixed + chip_run + gauge_run + clock_run);
    let mut crumb: Vec<Span<'static>> = Vec::new();
    for (i, (current, name)) in breadcrumb(deck, budget).into_iter().enumerate() {
        if i > 0 {
            crumb.push(Span::styled(" \u{203a} ", theme.dim));
        }
        crumb.push(Span::styled(
            name,
            if current { theme.bold } else { theme.dim },
        ));
    }
    // Re-measured, not assumed: `breadcrumb` keeps an over-long leaf on
    // purpose, and a wide character dropped at the cut boundary can leave the
    // name a cell short of its budget.
    let crumb = clamp_spans(crumb, budget);
    used += crumb.iter().map(|s| s.width()).sum::<usize>();
    spans.extend(crumb);
    if chip_run > 0 {
        spans.push(Span::styled("  \u{b7}  ", theme.dim));
        spans.push(Span::styled(chip.to_string(), theme.dim));
        used += chip_run;
    }
    // Strict, because the trailing margin is the cell past the count run.
    if used + SEP + count_w < width {
        spans.push(Span::styled("  \u{b7}  ", theme.dim));
        spans.push(Span::styled(reviewed.to_string(), theme.bold));
        if total > 0 {
            spans.push(Span::styled(format!("/{total}"), theme.dim));
        }
        used += SEP + count_w;
        if gauge_run > 0 {
            let (fill, rest) = progress_cells(reviewed, total, GAUGE as u16);
            spans.push(Span::raw("  "));
            spans.push(Span::styled(
                "\u{25b0}".repeat(fill as usize),
                theme.type_good,
            ));
            spans.push(Span::styled("\u{25b1}".repeat(rest as usize), theme.rule));
            used += gauge_run;
        }
        if clock_run > 0 {
            // The clock is right-aligned, so whatever the elastic name gave
            // back lands in the fill in front of it.
            spans.push(Span::raw(
                " ".repeat(width - used - cell_width(elapsed) - 1),
            ));
            spans.push(Span::styled(elapsed.to_string(), theme.dim));
            spans.push(Span::raw(" "));
        }
    }
    Line::from(clamp_spans(spans, width))
}

/// The question, reduced to one dim line to head the answer. The first line
/// carrying any text wins: rendered HTML routinely opens with a blank line,
/// and a blank recap would read as the question having been thrown away.
fn recap_line(front: &Text<'static>, width: u16, theme: &Theme) -> Line<'static> {
    let text = front
        .lines
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        })
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default();
    let text = text.trim();
    let width = width as usize;
    let out = if cell_width(text) <= width {
        text.to_string()
    } else if width >= 3 {
        format!("{} \u{2026}", cut_to_cells(text, width - 2))
    } else {
        cut_to_cells(text, width)
    };
    Line::from(Span::styled(out, theme.dim))
}

/// Splits a `::`-qualified deck path into breadcrumb segments, flagging the
/// last one as the current deck. When the joined form would exceed `width`,
/// leading segments are dropped and replaced by a single `…` segment: the
/// deepest name is the informative one, so truncation eats ancestors first.
fn breadcrumb(deck: &str, width: usize) -> Vec<(bool, String)> {
    let parts: Vec<&str> = deck.split("::").collect();
    let sep = 3; // " › "
    let joined = |from: usize| -> usize {
        parts[from..].iter().copied().map(cell_width).sum::<usize>()
            + sep * (parts.len() - from).saturating_sub(1)
    };
    let mut from = 0;
    // Keep dropping ancestors while the rest still does not fit, but never
    // drop the deepest segment: an over-long leaf is shown in full and the
    // caller's fill absorbs it.
    while from + 1 < parts.len() && joined(from) + if from > 0 { 1 + sep } else { 0 } > width {
        from += 1;
    }
    let mut out: Vec<(bool, String)> = Vec::with_capacity(parts.len() - from + 1);
    if from > 0 {
        out.push((false, "\u{2026}".to_string()));
    }
    let last = parts.len() - 1;
    for (i, part) in parts.iter().enumerate().skip(from) {
        out.push((i == last, (*part).to_string()));
    }
    out
}

/// One row of grade choices: underlined key, coloured label, dim interval.
/// Draws exactly `buttons` entries — Anki's v3 scheduler is usually 4, but a
/// card may offer fewer, and answering a button that does not exist is an
/// error.
fn grade_row(buttons: usize, intervals: &[String], theme: &Theme) -> Line<'static> {
    const LABELS: [&str; 4] = ["again", "hard", "good", "easy"];
    let mut spans = vec![Span::raw("  ")];
    for (i, label) in LABELS.iter().take(buttons.min(4)).enumerate() {
        if i > 0 {
            spans.push(Span::raw("    "));
        }
        spans.push(Span::styled(
            (i + 1).to_string(),
            theme.grades[i].add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        ));
        spans.push(Span::raw(" "));
        spans.push(Span::styled((*label).to_string(), theme.grades[i]));
        if let Some(interval) = intervals.get(i) {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(interval.clone(), theme.dim));
        }
    }
    Line::from(spans)
}

/// Replaces each [`RULE_SENTINEL`] line with a rule of the real inner width.
/// `render_side` emits the sentinel because it cannot know how wide the body
/// will be drawn, and the width changes on every terminal resize.
fn expand_rules(text: Text<'static>, width: u16) -> Text<'static> {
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

/// Builds the input line (front) or the provided/correct diff (back) for a
/// type card. Everything is owned, so the lines carry a `'static` lifetime.
///
/// The back's diff shares one row when it fits `width` and stacks onto two
/// rows when it does not: a sentence-length cloze answer is exactly the text
/// the reviewer came for, so it must never be the thing that gets truncated.
fn type_strip_lines(
    ta: &TypeAnswerState,
    side: &Side,
    theme: &Theme,
    width: u16,
) -> Vec<Line<'static>> {
    if let Some(note) = &ta.unsupported {
        return vec![Line::from(Span::styled(note.clone(), theme.dim))];
    }
    match side {
        Side::Front => vec![Line::from(vec![
            Span::raw("   "),
            Span::styled("\u{276f} ", theme.cloze),
            Span::raw(ta.input.clone()),
            Span::styled("\u{258f}", theme.bold),
        ])],
        Side::Back => match &ta.comparison {
            Some(cmp) => {
                let you = diff_spans("you", &cmp.provided, theme);
                let ans = diff_spans("ans", &cmp.correct, theme);
                let run_w =
                    |run: &[Span<'static>]| -> usize { run.iter().map(|s| s.width()).sum() };
                // 3 cells of indent, 5 between the two runs.
                let one_row: usize = 3 + run_w(&you) + 5 + run_w(&ans);
                if one_row <= width as usize {
                    let mut spans = vec![Span::raw("   ")];
                    spans.extend(you);
                    spans.push(Span::raw("     "));
                    spans.extend(ans);
                    return vec![Line::from(spans)];
                }
                let row = |run: Vec<Span<'static>>| {
                    let mut spans = vec![Span::raw("   ")];
                    spans.extend(run);
                    Line::from(spans)
                };
                vec![row(you), row(ans)]
            }
            None => vec![Line::from(String::new())],
        },
    }
}

fn diff_spans(label: &str, spans: &[DiffSpan], theme: &Theme) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = vec![Span::styled(format!("{label}  "), theme.dim)];
    for s in spans {
        let style = match s.kind {
            DiffKind::Good => theme.type_good,
            DiffKind::Bad => theme.type_bad,
            DiffKind::Missed => theme.type_missed,
        };
        out.push(Span::styled(s.text.clone(), style));
    }
    out
}

pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    match &app.screen {
        Screen::Picker { .. } => draw_picker(frame, app, area),
        Screen::Review { .. } => draw_review(frame, app, area),
        Screen::Done {
            reviewed,
            elapsed,
            grades,
        } => draw_done(frame, *reviewed, elapsed, grades, app.theme(), area),
        Screen::Error { message } => draw_error(frame, message, app.theme(), area),
    }
}

fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect) {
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
    use super::*;
    use crate::app::fake::{app_with, some_card, some_long_type_card, LONG_ANSWER};
    use crate::config::Action;
    use crate::ui::testsupport::{buffer_row, buffer_text};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn cjk_deck_path_cannot_clip_the_status_counts() {
        // Same mis-measure on the review status row, where the breadcrumb is
        // the elastic part and the queue counts are the fact.
        let theme = Theme::default();
        let deck = "\u{65e5}\u{672c}\u{8a9e}::\u{8a9e}\u{5f59}::N1 \u{6f22}\u{5b57}";
        for width in 1u16..=80 {
            let line = status_line(deck, (4, 3, 33), width, &theme);
            assert!(
                line.width() <= width as usize,
                "status row is {} cells at width {width}",
                line.width()
            );
        }
        let line = status_line(deck, (4, 3, 33), 60, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            text.contains("due 33"),
            "count tail clipped by a wide deck name: {text:?}"
        );
        assert!(
            text.contains("\u{6f22}\u{5b57}"),
            "deepest breadcrumb segment lost: {text:?}"
        );
    }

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
    fn breadcrumb_keeps_the_deepest_segment_when_truncated() {
        let deck = "Word Skills::02 - SENSES::2.2 - Taste";
        let segs = breadcrumb(deck, 24);
        let rendered: String = segs
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join(" \u{203a} ");
        assert!(rendered.chars().count() <= 24, "overflows: {rendered:?}");
        assert!(
            rendered.contains("2.2 - Taste"),
            "deepest lost: {rendered:?}"
        );
        assert!(
            rendered.starts_with('\u{2026}'),
            "not left-truncated: {rendered:?}"
        );
        assert!(
            segs.last().unwrap().0,
            "last segment must be flagged current"
        );
    }

    #[test]
    fn breadcrumb_is_untouched_when_it_fits() {
        let segs = breadcrumb("Spanish::Verbs", 40);
        assert_eq!(
            segs,
            vec![(false, "Spanish".to_string()), (true, "Verbs".to_string())]
        );
    }

    #[test]
    fn breadcrumb_of_a_single_segment_is_current() {
        assert_eq!(
            breadcrumb("Spanish", 40),
            vec![(true, "Spanish".to_string())]
        );
    }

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
    fn grade_row_renders_one_entry_per_button() {
        let theme = Theme::default();
        let intervals: Vec<String> = ["10m", "1d", "3d", "6d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let line = grade_row(4, &intervals, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        for label in ["again", "hard", "good", "easy"] {
            assert!(text.contains(label), "missing {label}: {text:?}");
        }
        assert!(text.contains("10m") && text.contains("6d"));
        assert!(
            text.chars().count() <= 80,
            "grade row overflows 80: {text:?}"
        );
    }

    #[test]
    fn grade_row_honours_a_three_button_card() {
        let theme = Theme::default();
        let intervals: Vec<String> = ["1m", "10m", "1d"].iter().map(|s| s.to_string()).collect();
        let line = grade_row(3, &intervals, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            !text.contains("easy"),
            "4th button drawn on a 3-button card: {text:?}"
        );
        assert!(text.contains("good"));
    }

    #[test]
    fn grade_row_tolerates_missing_intervals() {
        let theme = Theme::default();
        let line = grade_row(4, &[], &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("again") && text.contains("easy"));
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

    use crate::app::fake::{some_missing_field_card, some_type_card};
    use crate::render::TypeComparison;

    #[test]
    fn supported_type_front_header_and_footer_show_enter_check() {
        let mut a = app_with(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> type front
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("enter check"));
        assert!(!text.contains("[[type:"));
    }

    #[test]
    fn unsupported_type_front_does_not_show_enter_check() {
        let mut a = app_with(vec![some_missing_field_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> unsupported front
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(!text.contains("enter check"));
    }

    #[test]
    fn type_front_shows_input_strip_not_raw_token() {
        let mut a = app_with(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> type front
        for c in "algo".chars() {
            a.type_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ))
            .unwrap();
        }
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("algo"));
        assert!(!text.contains("[[type:"));
    }

    #[test]
    fn type_front_uses_a_prompt_and_a_thin_cursor() {
        let mut a = app_with(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        for c in "algo".chars() {
            a.type_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ))
            .unwrap();
        }
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("\u{276f} algo\u{258f}"),
            "no prompt+input+thin cursor:\n{text}"
        );
        assert!(
            !text.contains("> algo"),
            "old ASCII prompt survives:\n{text}"
        );
    }

    #[test]
    fn type_back_labels_the_diff_you_and_ans_on_one_row() {
        let mut a = app_with(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        for c in "algoritm".chars() {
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
        assert!(text.contains("you"), "no typed label:\n{text}");
        assert!(
            text.contains("you  algoritm     ans  algorithm"),
            "labels and diffs must share one row:\n{text}"
        );
        assert!(!text.contains("correct"), "old label survives:\n{text}");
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
    fn review_constraints_drop_the_strip_when_absent() {
        let c = review_constraints(30, 0);
        assert_eq!(c.len(), 7);
    }

    #[test]
    fn status_line_never_overflows_a_narrow_area() {
        // `breadcrumb` pushes its `…` segment unconditionally, so at width 14
        // it still returns the 15-cell "… › 2.2 - Taste". The status row must
        // clamp what it renders rather than trust that budget was honoured.
        let theme = Theme::default();
        let deck = "Word Skills::02 - SENSES::2.2 - Taste";
        for width in 1u16..=80 {
            let line = status_line(deck, (4, 3, 33), width, &theme);
            let cells = line.width();
            assert!(
                cells <= width as usize,
                "status row is {cells} cells at width {width}"
            );
            // A count run that is drawn must be drawn whole: "due 3" for a
            // deck with 33 due is a lie, where no counts at all is not.
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            if text.contains("due ") {
                assert!(
                    text.contains("new 4 \u{b7} lrn 3 \u{b7} due 33"),
                    "counts truncated at width {width}: {text:?}"
                );
            }
        }
    }

    #[test]
    fn the_compact_row_never_overflows_and_never_cuts_its_count() {
        // The merged row carries the most of any row in the app -- state word,
        // deck, chip, count, gauge and clock -- so it is the one most likely
        // to run long. A CJK deck name doubles the cells the name costs and a
        // stock model name plus the type-in marker is 36 more, at every width.
        let theme = Theme::default();
        // Digit-free, so every digit the row prints comes from the count or
        // the clock and a cut one is visible in isolation.
        let deck =
            "\u{65e5}\u{672c}\u{8a9e}::\u{8a9e}\u{5f59}::\u{6f22}\u{5b57}\u{306e}\u{8aad}\u{307f}";
        let chip = "basic (type in the answer) \u{b7} type-in";
        for width in 1u16..=120 {
            for state in ["question", "answer"] {
                let line = compact_line(
                    Span::styled(state, theme.state_front),
                    deck,
                    chip,
                    (12, 40),
                    "1:19",
                    width,
                    &theme,
                );
                let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
                assert!(
                    line.width() <= width as usize,
                    "compact row is {} cells at width {width}: {text:?}",
                    line.width()
                );
                let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
                assert!(
                    matches!(digits.as_str(), "" | "1240" | "1240119"),
                    "a number was cut at width {width}: {text:?} left {digits:?}"
                );
                // The gauge is reserved before the elastic deck name, so a
                // gauge that is drawn is drawn whole. Letting it be clamped
                // instead would leave a two-cell stub that reads as a glyph
                // rather than a track.
                let gauge = text
                    .chars()
                    .filter(|c| *c == '\u{25b0}' || *c == '\u{25b1}')
                    .count();
                assert!(
                    gauge == 0 || gauge == 8,
                    "partial gauge ({gauge} cells) at width {width}: {text:?}"
                );
            }
        }
    }

    #[test]
    fn the_compact_row_carries_the_whole_design_frame() {
        // Wireframe frame 4: the state word, the deck, the chip, the count,
        // the gauge and the clock, in that order, on one row.
        let theme = Theme::default();
        let line = compact_line(
            Span::styled("answer", theme.state_back),
            "Word Skills::02 - SENSES::2.2 - Taste",
            "cloze 2/3",
            (12, 40),
            "1:19",
            80,
            &theme,
        );
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(
            line.width(),
            80,
            "merged row does not fill its area: {text:?}"
        );
        assert!(
            text.starts_with(" answer  \u{2026} \u{203a} 02 - SENSES \u{203a} 2.2 - Taste  \u{b7}  cloze 2/3  \u{b7}  12/40  \u{25b0}\u{25b0}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}\u{25b1}"),
            "merged row is not the design's row: {text:?}"
        );
        assert!(text.ends_with("1:19 "), "clock not right-aligned: {text:?}");
    }

    #[test]
    fn type_back_stacks_the_diff_when_one_row_cannot_hold_it() {
        // A sentence-length answer cannot share a row with what was typed, and
        // truncating it would drop exactly the text the reviewer needs.
        let theme = Theme::default();
        let long = "the receptors for taste are found in the taste buds".to_string();
        let ta = TypeAnswerState {
            field: "Text".into(),
            expected: long.clone(),
            input: long.clone(),
            comparison: Some(TypeComparison {
                provided: vec![DiffSpan {
                    kind: DiffKind::Good,
                    text: long.clone(),
                }],
                correct: vec![DiffSpan {
                    kind: DiffKind::Good,
                    text: long.clone(),
                }],
                exact: true,
            }),
            unsupported: None,
        };
        let lines = type_strip_lines(&ta, &Side::Back, &theme, 80);
        assert_eq!(lines.len(), 2, "diff must stack when it cannot share a row");
        let rendered: Vec<String> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        assert!(rendered[0].contains("you"), "typed row lost: {rendered:?}");
        assert!(
            rendered[1].contains(&long),
            "expected answer truncated: {rendered:?}"
        );
        for row in &rendered {
            assert!(row.chars().count() <= 80, "row overflows 80: {row:?}");
        }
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

    #[test]
    fn the_progress_row_stands_its_numbers_down_rather_than_truncate_them() {
        // Same shape once the hairline saturates: at width 16 the clock read
        // `1:1` for 1:19, and at 9 the count read `12/4` for 12/40.
        let theme = Theme::default();
        for width in 1u16..=60 {
            let line = progress_line(12, 40, "1:19", width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                line.width() <= width as usize,
                "row is {} cells at width {width}: {text:?}",
                line.width()
            );
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            assert!(
                matches!(digits.as_str(), "" | "1240" | "1240119"),
                "a number was cut at width {width}: {text:?} left {digits:?}"
            );
            // With both runs drawn the bar is what absorbs the slack, so the
            // row still fills its area rather than leaving a ragged right.
            if digits == "1240119" {
                assert_eq!(
                    line.width(),
                    width as usize,
                    "row does not fill width {width}"
                );
            }
        }
    }
}
