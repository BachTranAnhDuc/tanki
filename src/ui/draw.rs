use crate::anki::AnkiClient;
use crate::app::{App, DeckRow, Screen, Side, TypeAnswerState};
use crate::render::{DiffKind, DiffSpan, Theme, RULE_SENTINEL};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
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
fn framed(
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

/// Display width of a slice in terminal cells, via the same `unicode-width`
/// metric `Span::width` uses.
///
/// `chars().count()` is *not* this number: a CJK character occupies two cells,
/// so a Japanese or Chinese deck name — the archetypal case for a
/// language-learning tool, not an edge case — under-measures, every padding
/// sum built on it runs long, and the renderer clips the right-hand end of the
/// row. What gets cut there is the count run, i.e. a wrong number.
///
/// One residual gap, so the invariant is not read as unconditional: this is
/// `unicode-width`'s metric, and ratatui's own `cell_width` — the one the
/// buffer measures with when it writes — adds a cell for each halfwidth
/// katakana voiced or semi-voiced sound mark (`U+FF9E` / `U+FF9F`), which
/// `unicode-width` reports as zero-width because it carries
/// `Grapheme_Extend`. Halfwidth katakana written with separate marks (`ｶﾞ`)
/// therefore measures one cell narrow here per mark, and a row built entirely
/// out of that text can still run over by that much.
fn cell_width(s: &str) -> usize {
    Span::raw(s).width()
}

/// Cuts `s` to at most `width` cells, on a character boundary. A wide
/// character that would straddle the last cell is dropped rather than
/// half-drawn, so the result may come up one cell short of `width`; callers
/// re-measure what they got rather than assuming they got all of it.
fn cut_to_cells(s: &str, width: usize) -> String {
    let mut used = 0usize;
    let mut end = 0usize;
    for (i, ch) in s.char_indices() {
        let next = i + ch.len_utf8();
        let w = cell_width(&s[i..next]);
        if used + w > width {
            break;
        }
        used += w;
        end = next;
    }
    s[..end].to_string()
}

/// Truncates a span run to `width` cells. Row builders take a width budget but
/// cannot always honour it — `breadcrumb` keeps an over-long leaf on purpose,
/// and a `…` segment on top of it — so every row is clamped before it renders.
fn clamp_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>> {
    let mut out = Vec::with_capacity(spans.len());
    let mut used = 0usize;
    for span in spans {
        if used >= width {
            break;
        }
        let len = span.width();
        if used + len <= width {
            used += len;
            out.push(span);
        } else {
            let cut = cut_to_cells(&span.content, width - used);
            out.push(Span::styled(cut, span.style));
            // Dropping a wide char at the boundary can leave one cell spare,
            // but admitting the next span's first cell into it would splice
            // an unrelated run onto a truncated one. Stop instead.
            break;
        }
    }
    out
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

/// One row of `key word` pairs: the key letter coloured, the word dim.
fn hint_line(pairs: &[(&str, &str)], width: u16, theme: &Theme) -> Line<'static> {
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

/// Splits a progress track into `(filled, remaining)` cells. `total == 0`
/// means the session total is unknown, which shows as an empty track rather
/// than a full or panicking one.
fn progress_cells(done: u32, total: u32, width: u16) -> (u16, u16) {
    if total == 0 {
        return (0, width);
    }
    let done = done.min(total) as u64;
    let filled = ((done * width as u64) / total as u64) as u16;
    (filled, width - filled)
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

/// Seconds per card, rounded, read back out of the summary's own `m:ss`
/// string. That string is the snapshot taken when the session ended, so the
/// average agrees with the elapsed time next to it instead of drifting off a
/// clock that keeps running behind a finished screen.
///
/// `None` when no card was answered: there is no denominator, and `avg 0s`
/// would describe a session that never happened.
fn average_secs(reviewed: u32, elapsed: &str) -> Option<u64> {
    if reviewed == 0 {
        return None;
    }
    let (mins, secs) = elapsed.split_once(':')?;
    let secs = mins.parse::<u64>().ok()? * 60 + secs.parse::<u64>().ok()?;
    let reviewed = u64::from(reviewed);
    Some((2 * secs + reviewed) / (2 * reviewed))
}

/// `40 cards · 6:12 · avg 9s / card`. Numbers are the facts, so they carry
/// the weight and the connectives recede.
fn done_summary_line(reviewed: u32, elapsed: &str, width: u16, theme: &Theme) -> Line<'static> {
    let noun = if reviewed == 1 { " card" } else { " cards" };
    let mut spans = vec![
        Span::raw("   "),
        Span::styled(reviewed.to_string(), theme.bold),
        Span::styled(noun, theme.dim),
        Span::styled("   \u{b7}   ", theme.dim),
        Span::styled(elapsed.to_string(), theme.bold),
    ];
    if let Some(avg) = average_secs(reviewed, elapsed) {
        spans.push(Span::styled("   \u{b7}   ", theme.dim));
        spans.push(Span::styled(format!("avg {avg}s"), theme.bold));
        spans.push(Span::styled(" / card", theme.dim));
    }
    Line::from(clamp_spans(spans, width as usize))
}

/// Track a grade bar gets on a terminal wide enough to pay for it.
const GRADE_BAR: u16 = 28;

/// Margin and label columns before a grade bar's track.
const GRADE_LABEL_W: usize = 3 + 7;

/// One grade's row: label, a bar filled in the grade's colour over a grey
/// track, then the count and its share of the session.
///
/// The bars are a shape to compare, not a measurement, so the track is what
/// shrinks on a narrow terminal. Once it has shrunk to nothing the percentage
/// and then the count stand down in turn, because clamping the row instead
/// cuts them from the right -- and `1` for a count of `12`, or `4 %` for
/// `40 %`, is a wrong number where an absent one is only missing.
fn grade_bar_line(
    i: usize,
    label: &str,
    count: u32,
    reviewed: u32,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    // An empty session has nothing to divide by, and every bar is empty
    // anyway; `max(1)` keeps the arithmetic total.
    let denominator = u64::from(reviewed.max(1));
    let pct = (200 * u64::from(count) + denominator) / (2 * denominator);
    // Measured off the formatted columns rather than their nominal widths, so
    // a count or a share too big for its column widens the guard with it.
    let count_col = format!("{count:>5}");
    let pct_col = format!("{pct:>5} %");
    let count_run = GRADE_LABEL_W + cell_width(&count_col);
    let pct_run = cell_width(&pct_col);
    let width = width as usize;
    let mut spans = vec![
        Span::raw("   "),
        Span::styled(format!("{label:<7}"), theme.grades[i]),
    ];
    let track = GRADE_BAR.min((width.saturating_sub(count_run + pct_run)) as u16);
    if track > 0 {
        let (fill, rest) = progress_cells(count, reviewed.max(1), track);
        spans.push(Span::styled(
            "\u{25ac}".repeat(fill as usize),
            theme.grades[i],
        ));
        spans.push(Span::styled("\u{25ac}".repeat(rest as usize), theme.rule));
    }
    if count_run <= width {
        spans.push(Span::styled(
            count_col,
            if count == 0 { theme.dim } else { theme.bold },
        ));
        if count_run + pct_run <= width {
            spans.push(Span::styled(pct_col, theme.dim));
        }
    }
    Line::from(clamp_spans(spans, width))
}

/// The session summary: what was answered, how long it took, and how the
/// grades fell. Every number here was tallied locally as the grades were
/// pressed, so the screen costs no call to Anki.
fn draw_done(
    frame: &mut Frame,
    reviewed: u32,
    elapsed: &str,
    grades: &[u32; 4],
    theme: &Theme,
    area: Rect,
) {
    const LABELS: [&str; 4] = ["again", "hard", "good", "easy"];
    let block = framed(
        Span::styled("session complete", theme.dim),
        None,
        area.width,
        theme,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // gap
            Constraint::Length(1), // summary
            Constraint::Length(1), // gap
            Constraint::Length(4), // one bar per grade
            Constraint::Min(0),    // fill
            Constraint::Length(1), // keymap
            Constraint::Length(1), // gap
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(done_summary_line(reviewed, elapsed, rows[1].width, theme)),
        rows[1],
    );
    let bars: Vec<Line<'static>> = LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| grade_bar_line(i, label, grades[i], reviewed, rows[3].width, theme))
        .collect();
    frame.render_widget(Paragraph::new(Text::from(bars)), rows[3]);
    frame.render_widget(
        Paragraph::new(hint_line(
            &[("esc", "pick another deck"), ("q", "quit")],
            rows[5].width,
            theme,
        )),
        rows[5],
    );
}

/// A failed action, with a way out of it. The message is Anki's own words and
/// is reproduced verbatim -- it is the whole diagnostic -- so the colour goes
/// on the title instead.
///
/// The title says `error`, not `not connected`: this screen catches every
/// action failure, and naming a cause the message may contradict would be
/// worse than naming none.
fn draw_error(frame: &mut Frame, message: &str, theme: &Theme, area: Rect) {
    let block = framed(
        Span::styled("error", theme.type_bad),
        None,
        area.width,
        theme,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // gap
            Constraint::Min(1),    // message
            Constraint::Length(1), // gap
            Constraint::Length(1), // keymap
            Constraint::Length(1), // gap
        ])
        .split(inner);

    // Indented to the same rail as the hint row below it. A long AnkiConnect
    // error is wrapped rather than clipped: the tail of it is often the part
    // that names the cause.
    let body = Rect {
        x: rows[1].x + u16::min(3, rows[1].width),
        width: rows[1].width.saturating_sub(4),
        ..rows[1]
    };
    frame.render_widget(
        Paragraph::new(message.to_string()).wrap(Wrap { trim: false }),
        body,
    );
    frame.render_widget(
        Paragraph::new(hint_line(
            &[("r", "retry"), ("q", "quit")],
            rows[3].width,
            theme,
        )),
        rows[3],
    );
}

/// Cells the `✓` column occupies, blank on a subtree that still has cards due.
const TICK_W: usize = 4;

/// Cells before a picker row's name: a margin, the selection rail, a margin.
const RAIL_W: usize = 3;

/// Width the count header assumes, i.e. three 5-wide columns.
const COUNTS_W: usize = 15;

/// The three right-aligned count columns. A zero column goes dim so a
/// finished subtree recedes; the rest carry Anki's queue colours.
fn count_cols(counts: (u32, u32, u32), theme: &Theme) -> [Span<'static>; 3] {
    let col =
        |n: u32, hot: Style| Span::styled(format!("{n:>5}"), if n == 0 { theme.dim } else { hot });
    [
        col(counts.0, theme.queue_new),
        col(counts.1, theme.queue_learn),
        col(counts.2, theme.queue_review),
    ]
}

/// Collection summary above the deck box: the app's name, what the screen is
/// for, and the whole collection's queue split right-aligned. The counts are
/// all or nothing for the same reason [`status_line`]'s are — a clamped count
/// run renders a wrong number.
fn picker_summary_line(counts: (u32, u32, u32), width: u16, theme: &Theme) -> Line<'static> {
    let (new, learn, review) = counts;
    let tail_len = cell_width(&format!("new {new} \u{b7} lrn {learn} \u{b7} due {review}"));
    let width = width as usize;
    let mut spans = vec![
        Span::raw("  "),
        Span::styled("tanki", theme.bold),
        Span::styled("   pick a deck", theme.dim),
    ];
    let used: usize = spans.iter().map(|s| s.width()).sum();
    if width >= used + tail_len + 2 {
        spans.push(Span::raw(" ".repeat(width - used - tail_len - 2)));
        spans.push(Span::styled("new ", theme.dim));
        spans.push(Span::styled(new.to_string(), theme.queue_new));
        spans.push(Span::styled(" \u{b7} lrn ", theme.dim));
        spans.push(Span::styled(learn.to_string(), theme.queue_learn));
        spans.push(Span::styled(" \u{b7} due ", theme.dim));
        spans.push(Span::styled(review.to_string(), theme.queue_review));
    }
    Line::from(clamp_spans(spans, width))
}

/// Names the count columns, right-aligned by the same geometry the rows use
/// so each label sits over its own numbers.
fn picker_header_line(width: u16, theme: &Theme) -> Line<'static> {
    let width = width as usize;
    // Below this the rows spend the whole line on the name and print no
    // columns at all, so a header naming three of them would be a lie.
    if width < RAIL_W + COUNTS_W + TICK_W {
        return Line::default();
    }
    let spans = vec![
        Span::raw(" ".repeat(width - COUNTS_W - TICK_W)),
        Span::styled("  new  lrn  due", theme.dim),
    ];
    Line::from(clamp_spans(spans, width))
}

/// One picker row: the selection rail, a name, the three count columns, and a
/// `✓` for a subtree with nothing left due.
///
/// `name` arrives with a deck row's indent and expand marker already on it;
/// the synthetic `All due` row passes its label alone, having no deck to
/// expand. The counts are a fixed-width fact, so the name is the elastic part
/// and is the only thing truncated — a clipped count digit would render a
/// wrong number, which is worse than a shortened deck name — and a cut is
/// marked with `…` so it reads as one.
///
/// Too narrow for the columns at all and the trade reverses: the name takes
/// the whole row and the counts stand down, because a rail with neither a name
/// nor a number says nothing.
fn picker_row_line(
    name: Vec<Span<'static>>,
    counts: (u32, u32, u32),
    due: u32,
    selected: bool,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let cols = count_cols(counts, theme);
    let counts_w: usize = cols.iter().map(|s| s.width()).sum();
    let width = width as usize;
    let suffix = RAIL_W + counts_w + TICK_W;
    let mut spans = vec![
        Span::raw(" "),
        if selected {
            Span::styled("\u{258f}", theme.state_back)
        } else {
            Span::raw(" ")
        },
        Span::raw(" "),
    ];
    let budget = if width >= suffix {
        width - suffix
    } else {
        width.saturating_sub(RAIL_W)
    };
    let wanted: usize = name.iter().map(|s| s.width()).sum();
    let name = if wanted > budget && budget >= 2 {
        let mut cut = clamp_spans(name, budget - 1);
        cut.push(Span::raw("\u{2026}"));
        cut
    } else {
        clamp_spans(name, budget)
    };
    // Re-measured, not assumed: a wide character dropped at the cut boundary
    // leaves the name a cell short of its budget, and the fill below is what
    // has to absorb that.
    let used: usize = name.iter().map(|s| s.width()).sum();
    spans.extend(name);
    if width >= RAIL_W + used + counts_w + TICK_W {
        spans.push(Span::raw(
            " ".repeat(width - RAIL_W - used - counts_w - TICK_W),
        ));
        spans.extend(cols);
        // Always four cells wide, so a row fills its area whether or not the
        // subtree is finished.
        spans.push(if due == 0 {
            Span::styled("  \u{2713} ", theme.type_good)
        } else {
            Span::raw("    ")
        });
    }
    Line::from(clamp_spans(spans, width))
}

/// A deck's row: two cells of indent per level, an expand marker, the leaf
/// name, then the shared count columns.
fn deck_row_line(row: &DeckRow, selected: bool, width: u16, theme: &Theme) -> Line<'static> {
    let marker = if !row.has_children {
        "\u{b7}"
    } else if row.expanded {
        "\u{25be}"
    } else {
        "\u{25b8}"
    };
    let name = vec![
        Span::raw("  ".repeat(row.depth)),
        Span::raw(format!("{marker} ")),
        Span::styled(
            row.leaf.clone(),
            if selected {
                theme.bold
            } else {
                Style::default()
            },
        ),
    ];
    picker_row_line(
        name,
        (row.new, row.learn, row.review),
        row.due,
        selected,
        width,
        theme,
    )
}

fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect) {
    let Screen::Picker { tree, selected } = &app.screen else {
        return;
    };
    let theme = app.theme();
    let rows = tree.visible_rows();
    // "All due" belongs to no deck, so its columns are the sum over the roots
    // — the same arithmetic `App` uses for that row's session total. Deeper
    // rows are already counted in their root's aggregate.
    let roots = || rows.iter().filter(|r| r.depth == 0);
    let totals = (
        roots().map(|r| r.new).sum::<u32>(),
        roots().map(|r| r.learn).sum::<u32>(),
        roots().map(|r| r.review).sum::<u32>(),
    );
    let total_due: u32 = roots().map(|r| r.due).sum();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // collection summary
            Constraint::Length(1), // gap
            Constraint::Min(3),    // deck box
            Constraint::Length(1), // gap
            Constraint::Length(1), // keymap
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new(picker_summary_line(totals, chunks[0].width, theme)),
        chunks[0],
    );

    let count = match rows.len() {
        1 => "1 deck".to_string(),
        n => format!("{n} decks"),
    };
    let block = framed(
        Span::styled("decks", theme.dim),
        // The keymap used to live here; with it moved to the hint row the
        // title can name the tree's own size instead.
        Some(Span::styled(count, theme.dim)),
        chunks[2].width,
        theme,
    );
    let inner = block.inner(chunks[2]);
    frame.render_widget(block, chunks[2]);

    let body = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // column header
            Constraint::Length(1), // gap
            Constraint::Min(0),    // rows
        ])
        .split(inner);
    frame.render_widget(
        Paragraph::new(picker_header_line(body[0].width, theme)),
        body[0],
    );

    let w = body[2].width;
    // One item, two lines: the blank keeps "All due" clear of the tree
    // without costing the list an index, so `selected` still maps straight
    // onto the item list.
    let mut items: Vec<ListItem> = vec![ListItem::new(vec![
        picker_row_line(
            vec![Span::styled(
                "All due",
                if *selected == 0 {
                    theme.bold
                } else {
                    Style::default()
                },
            )],
            totals,
            total_due,
            *selected == 0,
            w,
            theme,
        ),
        Line::raw(""),
    ])];
    for (i, row) in rows.iter().enumerate() {
        items.push(ListItem::new(deck_row_line(
            row,
            *selected == i + 1,
            w,
            theme,
        )));
    }
    // Selection is painted into the rows themselves — a rail plus a bold name
    // — because reverse-video alone renders invisibly on some terminals.
    // `ListState` stays for the scrolling it owns on a large collection.
    let mut state = ListState::default();
    state.select(Some(*selected));
    frame.render_stateful_widget(List::new(items), body[2], &mut state);

    frame.render_widget(
        Paragraph::new(hint_line(
            &[
                ("j/k", "move"),
                ("space", "review"),
                ("l/h", "open/close"),
                ("q", "quit"),
            ],
            chunks[4].width,
            theme,
        )),
        chunks[4],
    );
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
    use crate::anki::DeckStat;
    use crate::app::fake::{some_card, FakeClient};
    use crate::config::{Action, Config};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn buffer_text(t: &Terminal<TestBackend>) -> String {
        t.backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    /// One row of the test buffer, exactly as drawn. Column geometry is the
    /// whole claim of a right-aligned run, and a flattened whole-buffer string
    /// cannot see it.
    fn buffer_row(t: &Terminal<TestBackend>, y: u16) -> String {
        let buffer = t.backend().buffer();
        let w = buffer.area.width as usize;
        let y = y as usize;
        buffer.content()[y * w..(y + 1) * w]
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    /// An app parked on the picker over an arbitrary deck list.
    fn picker_app(decks: Vec<DeckStat>) -> App<FakeClient> {
        let mut a = App::new(
            FakeClient::new(decks, vec![]),
            Config::default(),
            std::path::PathBuf::from("/tmp"),
        )
        .expect("default config has no style overrides to reject");
        a.start().unwrap();
        a
    }

    fn app(queue: Vec<Option<crate::anki::CurrentCard>>) -> App<FakeClient> {
        app_with_config(queue, Config::default())
    }

    /// `app` with an explicit `Config`, for tests whose claim is arithmetic
    /// about a geometry config controls -- the image pane's width share.
    /// Those tests must pin it rather than move whenever the default is
    /// retuned.
    fn app_with_config(
        queue: Vec<Option<crate::anki::CurrentCard>>,
        config: Config,
    ) -> App<FakeClient> {
        let decks = vec![DeckStat {
            deck_id: 0,
            name: "Spanish".into(),
            new_count: 0,
            learn_count: 0,
            review_count: 3,
        }];
        let mut a = App::new(
            FakeClient::new(decks, queue),
            config,
            std::path::PathBuf::from("/tmp"),
        )
        .expect("default config has no style overrides to reject");
        a.start().unwrap();
        a
    }

    /// A config whose image pane takes 45% of the card row, which is what the
    /// title-arbitration tests below do their cell arithmetic against.
    fn wide_pane_config() -> Config {
        Config {
            image_width_percent: 45,
            ..Config::default()
        }
    }

    #[test]
    fn image_label_is_empty_without_a_picker() {
        // The test backend has no graphics protocol, so `App::picker` is None
        // and neither the pane nor its label may be invented. The card here
        // does carry an image -- otherwise the guard being named would never
        // be why this holds, and the test would pass on a build that labelled
        // every card it saw.
        let mut card = some_card(1).unwrap();
        card.question = "<p>Q1 <img src=\"muscle.png\"></p>".into();
        let mut a = app(vec![Some(card)]);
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
    fn picker_lists_deck_names() {
        let mut a = app(vec![]);
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("All due"));
        assert!(text.contains("Spanish"));
    }

    /// Puts the app on a review card with an image pane, using halfblocks so
    /// the pane renders into a plain test buffer.
    fn app_with_image() -> App<FakeClient> {
        app_with_image_config(Config::default())
    }

    fn app_with_image_config(config: Config) -> App<FakeClient> {
        let mut a = app_with_config(vec![some_card(1)], config);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let picker = ratatui_image::picker::Picker::halfblocks();
        a.image = Some(picker.new_resize_protocol(image::DynamicImage::new_rgb8(8, 8)));
        a.image_label = Some("halfblocks \u{b7} 8\u{d7}8".into());
        a.picker = Some(picker);
        a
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
        let mut a = app(vec![some_card(1)]);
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
        let mut a = app(vec![]);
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

    #[test]
    fn picker_rows_show_the_queue_split_in_columns() {
        // `new` / `lrn` / `due` all appear somewhere at width 80 whatever the
        // rows do -- `picker_summary_line` supplies the words unconditionally
        // -- so the claim has to be geometric: the header names three columns,
        // and each name has to sit over the numbers it names.
        let mut a = app(vec![]);
        let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        // Inside the deck box: header, gap, then "All due", a blank, and the
        // one deck row.
        let header = buffer_row(&term, 3);
        let all_due = buffer_row(&term, 5);
        let spanish = buffer_row(&term, 7);
        // 0 new, 0 learning, 3 review, and 3 still due so the four-cell tick
        // slot stays blank. The two tails are the same 20 cells, so matching
        // both against the end of rows of equal width *is* the alignment
        // claim: `due` sits over the review column rather than merely
        // somewhere to the right of it.
        let labels = "  new  lrn  due    \u{2502}";
        let counts = "    0    0    3    \u{2502}";
        assert_eq!(
            labels.chars().count(),
            counts.chars().count(),
            "the two runs must be the same width for this test to prove alignment"
        );
        assert!(
            header.ends_with(labels),
            "header does not name three columns at the rows' own geometry: {header:?}"
        );
        assert!(
            spanish.ends_with(counts),
            "deck row's count columns are not under the header: {spanish:?}"
        );
        assert!(
            all_due.ends_with(counts),
            "All due row's count columns are not under the header: {all_due:?}"
        );
        let text = buffer_text(&term);
        assert!(
            !text.contains("(3 due)"),
            "old single total survives:\n{text}"
        );
    }

    #[test]
    fn picker_marks_the_selected_row_with_a_rail() {
        // Regression: reverse-video alone was invisible on some terminals; the
        // replacement cue must be a printed glyph that moves with the selection.
        let mut a = app(vec![some_card(1)]);
        let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("\u{258f} All due"),
            "rail should mark All due:\n{text}"
        );

        a.handle(Action::ScrollDown).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("\u{258f}"), "rail lost after moving:\n{text}");
        assert!(
            !text.contains("\u{258f} All due"),
            "rail did not move:\n{text}"
        );
    }

    #[test]
    fn picker_lines_never_exceed_their_width() {
        // The rows the columns can break: a deep indent, a long leaf, and
        // counts wide enough to crowd the name out entirely. Every width, not
        // just the roomy one — the review status row overflowed exactly here.
        let theme = Theme::default();
        let row = DeckRow {
            path: "Word Skills::02 - SENSES::2.2 - Taste and Smell".into(),
            leaf: "2.2 - Taste and Smell Vocabulary".into(),
            depth: 4,
            due: 0,
            new: 12345,
            learn: 678,
            review: 9012,
            has_children: true,
            expanded: true,
        };
        for width in 1u16..=80 {
            for selected in [false, true] {
                let line = deck_row_line(&row, selected, width, &theme);
                let n = line.width();
                assert!(n <= width as usize, "row at width {width}: {n} cells");
                // Fitting is not enough: a clamp that ate the count columns
                // instead of the name would fit too, and would print a wrong
                // number. From the width that holds the columns upward, the
                // row must fill its area and end with every count digit and
                // the tick slot intact.
                if width as usize >= RAIL_W + COUNTS_W + TICK_W {
                    assert_eq!(n, width as usize, "row does not fill width {width}");
                    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
                    assert!(
                        text.ends_with("12345  678 9012  \u{2713} "),
                        "counts truncated at width {width}: {text:?}"
                    );
                }
            }
            let n = picker_summary_line((12345, 678, 9012), width, &theme).width();
            assert!(n <= width as usize, "summary at width {width}: {n} cells");
            let n = picker_header_line(width, &theme).width();
            assert!(n <= width as usize, "header at width {width}: {n} cells");
        }
    }

    #[test]
    fn narrow_deck_row_keeps_the_name_over_the_counts() {
        // Regression: at inner widths too small for the count columns the row
        // rendered as three cells — margin, rail, margin — so the whole deck
        // list went blank under a header that still named the columns. The
        // name is what the picker exists to show, so below that width the
        // counts stand down and the name takes the row.
        let theme = Theme::default();
        let row = DeckRow {
            path: "Word Skills::03 - MOVEMENT AND POSTURE".into(),
            leaf: "03 - MOVEMENT AND POSTURE".into(),
            depth: 0,
            due: 4,
            new: 2,
            learn: 2,
            review: 20,
            has_children: false,
            expanded: false,
        };
        for width in 4u16..(RAIL_W + COUNTS_W + TICK_W) as u16 {
            let line = deck_row_line(&row, false, width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                line.width() <= width as usize,
                "row overflows at width {width}: {text:?}"
            );
            assert!(
                line.width() > RAIL_W,
                "nothing but the rail at width {width}: {text:?}"
            );
            // The leaf cannot fit any of these widths, so every row here is a
            // cut and every cut must read as one.
            if width >= 5 {
                assert!(
                    text.ends_with('\u{2026}'),
                    "cut not marked at width {width}: {text:?}"
                );
            }
        }
    }

    #[test]
    fn cjk_deck_name_cannot_clip_the_counts() {
        // A CJK character is two terminal cells wide. Measured with
        // `chars().count()` the name under-counts, the computed fill runs
        // long, the row exceeds its area, and the renderer clips the
        // right-hand end — the ✓ slot and the tail of the `due` column, i.e.
        // a wrong number. Japanese decks are this tool's whole point.
        let theme = Theme::default();
        let row = DeckRow {
            path: "\u{65e5}\u{672c}\u{8a9e}::\u{8a9e}\u{5f59}".into(),
            leaf: "\u{8a9e}\u{5f59}\u{30fb}N1\u{6f22}\u{5b57}\u{306e}\u{8aad}\u{307f}".into(),
            depth: 1,
            due: 0,
            new: 12,
            learn: 345,
            review: 6789,
            has_children: false,
            expanded: false,
        };
        for width in (RAIL_W + COUNTS_W + TICK_W) as u16..=80 {
            let line = deck_row_line(&row, false, width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert_eq!(
                line.width(),
                width as usize,
                "CJK row is {} cells at width {width}: {text:?}",
                line.width()
            );
            assert!(
                text.ends_with("   12  345 6789  \u{2713} "),
                "counts clipped by a wide name at width {width}: {text:?}"
            );
        }
    }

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
    fn picker_summary_row_sums_the_collection() {
        // Two roots: the summary must show the collection's totals, not either
        // deck's own numbers, and not the first root it happened to see.
        let mut a = picker_app(vec![
            DeckStat {
                deck_id: 1,
                name: "Spanish".into(),
                new_count: 1,
                learn_count: 2,
                review_count: 3,
            },
            DeckStat {
                deck_id: 2,
                name: "Rubik".into(),
                new_count: 4,
                learn_count: 5,
                review_count: 6,
            },
        ]);
        let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("new 5 \u{b7} lrn 7 \u{b7} due 9"),
            "collection totals missing:\n{text}"
        );
    }

    #[test]
    fn review_footer_shows_interval_labels() {
        let mut a = app(vec![some_card(1)]);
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
        let mut a = app(vec![some_card(1)]);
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
    fn progress_cells_split_the_track() {
        assert_eq!(progress_cells(0, 40, 20), (0, 20));
        assert_eq!(progress_cells(40, 40, 20), (20, 0));
        assert_eq!(progress_cells(12, 40, 20), (6, 14));
        // Unknown total must not divide by zero, and must not claim progress.
        assert_eq!(progress_cells(3, 0, 20), (0, 20));
        // More reviewed than the entry total (daily limits shift under us).
        assert_eq!(progress_cells(50, 40, 20), (20, 0));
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
        let mut a = app(vec![some_type_card(1)]);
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
        let mut a = app(vec![some_missing_field_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> unsupported front
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(!text.contains("enter check"));
    }

    #[test]
    fn type_front_shows_input_strip_not_raw_token() {
        let mut a = app(vec![some_type_card(1)]);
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
        let mut a = app(vec![some_type_card(1)]);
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
        let mut a = app(vec![some_type_card(1)]);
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
        let mut a = app(vec![some_card(1)]);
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
        let mut a = app(vec![some_card(1)]);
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
        let mut a = app(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("0/3"), "no n/total:\n{text}");
    }

    #[test]
    fn review_no_longer_boxes_the_type_strip() {
        let mut a = app(vec![some_type_card(1)]);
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
        let mut a = app(vec![some_type_card(1)]);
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

    /// A type card whose answer is far too long to share the strip's one row
    /// with what was typed.
    fn some_long_type_card(id: i64) -> Option<crate::anki::CurrentCard> {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert(
            "Answer".to_string(),
            crate::anki::FieldValue {
                value: LONG_ANSWER.into(),
                order: 1,
            },
        );
        Some(crate::anki::CurrentCard {
            card_id: id,
            question: "<p>Recite: [[type:Answer]]</p>".into(),
            answer: format!("<p>{LONG_ANSWER} [[type:Answer]]</p>"),
            deck_name: "Deck".into(),
            buttons: vec![1, 2, 3, 4],
            next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
            fields,
            model_name: "Typing".into(),
        })
    }

    const LONG_ANSWER: &str = "the receptors for taste are found in the taste buds";

    #[test]
    fn review_draws_both_rows_of_a_stacked_diff() {
        // Regression guard for the layout, not the helper: sizing the strip
        // from `!strip.is_empty()` reserves one row and clips `ans` entirely.
        let mut a = app(vec![some_long_type_card(1)]);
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
    fn done_screen_shows_bars_counts_and_elapsed() {
        let mut a = app(vec![some_card(1), None]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Grade(3)).unwrap(); // good, then the queue runs dry
        let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("1 card"), "no card count:\n{text}");
        // `"1 card"` is a prefix of `"1 cards"`, so the count assertion alone
        // cannot see the plural: pin it from the other side.
        assert!(
            !text.contains("1 cards"),
            "plural noun on a single card:\n{text}"
        );
        for label in ["again", "hard", "good", "easy"] {
            assert!(text.contains(label), "missing {label}:\n{text}");
        }
        assert!(text.contains("esc"), "no exit hint:\n{text}");
    }

    #[test]
    fn grade_bars_stand_their_numbers_down_rather_than_truncate_them() {
        // Below the width that pays for margin, label, count and share the
        // track saturated to nothing and the clamp then ate the row from the
        // right: at width 21 a share of 40 % printed as `40`, and at 14 a
        // count of 12 printed as `1`. Both are wrong numbers, which is worse
        // than absent ones.
        let theme = Theme::default();
        for width in 1u16..=60 {
            // 12 of 30 is exactly 40 %, so every digit on the row is known.
            let line = grade_bar_line(2, "good", 12, 30, width, &theme);
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(
                line.width() <= width as usize,
                "row is {} cells at width {width}: {text:?}",
                line.width()
            );
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            assert!(
                matches!(digits.as_str(), "" | "12" | "1240"),
                "a number was cut at width {width}: {text:?} left {digits:?}"
            );
            // Standing the numbers down must not cost the label naming the
            // grade, which is the one thing that identifies the row.
            if width as usize >= GRADE_LABEL_W {
                assert!(
                    text.contains("good"),
                    "label lost at width {width}: {text:?}"
                );
            }
        }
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

    #[test]
    fn error_screen_offers_retry() {
        let mut a = app(vec![some_card(1)]);
        a.screen = Screen::Error {
            message: "Anki did not answer".into(),
        };
        let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("Anki did not answer"),
            "message lost:\n{text}"
        );
        assert!(text.contains("retry"), "no retry hint:\n{text}");
    }
}
