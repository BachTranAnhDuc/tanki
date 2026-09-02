# `src/ui/done.rs` + `src/ui/error.rs`

Two files within the `ui` module (see [UI dispatch](/walkthrough/ui/index)), one per screen that ends a session — `done.rs`'s per-grade summary and `error.rs`'s retry prompt — sharing the frame and hint primitives from [Layout helpers](/walkthrough/ui/layout-helpers). They are documented together because they are the same shape: a `framed()` box, a fixed row plan inside it, and a keymap row. See also [Picker screen](/walkthrough/ui/picker) and [Review screen](/walkthrough/ui/review) for the screens `draw()` reaches for the other two `Screen` variants.

## Public surface

The two screen entry points are `pub(super)`, so `ui::draw`'s dispatcher can reach them and nothing outside `ui` can. `done.rs`'s three helpers below them are plain private `fn`s used only within that file, as are its `GRADE_BAR` and `GRADE_LABEL_W` constants. `error.rs` has no helpers at all.

| Signature | File | Purpose |
|---|---|---|
| `pub(super) fn draw_done(frame: &mut Frame, reviewed: u32, elapsed: &str, grades: &[u32; 4], theme: &Theme, area: Rect)` | `done.rs` | draws the session-complete screen: summary line, one bar per grade, keymap |
| `pub(super) fn draw_error(frame: &mut Frame, message: &str, theme: &Theme, area: Rect)` | `error.rs` | draws the error screen: Anki's message verbatim, retry/quit keymap |
| `fn average_secs(reviewed: u32, elapsed: &str) -> Option<u64>` | `done.rs` | seconds-per-card, derived from the session's own `m:ss` elapsed string |
| `fn done_summary_line(reviewed: u32, elapsed: &str, width: u16, theme: &Theme) -> Line<'static>` | `done.rs` | `40 cards · 6:12 · avg 9s / card` |
| `fn grade_bar_line(i: usize, label: &str, count: u32, reviewed: u32, width: u16, theme: &Theme) -> Line<'static>` | `done.rs` | one grade's row: label, filled bar, count, share of session |

## Internal walkthrough

`draw_done` takes its numbers as plain arguments (`reviewed`, `elapsed`, `grades: &[u32; 4]`), not `App`, because — per the doc comment — every one of them was already tallied locally as grades were pressed during the session; the screen itself makes no call to Anki and needs nothing beyond what `draw()`'s `Screen::Done { .. }` match arm already destructured. It frames the whole area with `framed()` titled `"session complete"` (no right title), then splits the inner area into a fixed seven-row plan: gap, one summary line, gap, a 4-row block for the grade bars (exactly one row per `LABELS` entry — `again`/`hard`/`good`/`easy`, in that fixed order matching `grade_row`'s labels on [Review screen](/walkthrough/ui/review)), a flexible fill, the keymap hint, and a trailing gap. The four bars are built by mapping `LABELS.iter().enumerate()` straight into `grade_bar_line` calls and rendering them as one multi-line `Paragraph` rather than four separate widgets.

`draw_error` mirrors the same `framed()`-plus-inset-rows shape but with different content: title `"error"` in the bad-state color (the only screen with a colored *title*, everything else keeps color on the border's title word too but this one leans on it to carry the whole screen's tone), then a five-row plan (gap, a flexible message area, gap, keymap, gap). The doc comment is explicit about a design decision worth noting for anyone extending this screen: the title says `"error"`, never a guessed cause like `"not connected"`, because this one screen catches *every* action failure in the app, and naming a specific cause the actual message might contradict would be worse than naming none. The message body is inset by up to 3 cells to align with the hint row's own indent below it, and wrapped (`Wrap { trim: false }`) rather than clamped to one line — a long AnkiConnect error's tail is often the part that actually names the cause, so it must not be clipped.

`average_secs` is the one piece of arithmetic on this page that reads back its own previously-formatted output: rather than dividing a live elapsed `Duration` by `reviewed`, it re-parses the `elapsed: &str` argument's `m:ss` format (`split_once(':')`) that was itself already rendered as a snapshot when the session ended. The doc comment explains why: this keeps the average's numerator in exact agreement with the elapsed time printed right next to it, instead of drifting off a `Duration` that (if read from a still-ticking clock) could disagree by the time the Done screen is actually drawn. Rounding uses the `(2 * secs + reviewed) / (2 * reviewed)` add-half-then-floor-divide trick to round to the nearest integer without floating point. `reviewed == 0` returns `None` outright — the comment is explicit that `avg 0s` would misrepresent a session where nothing happened, so the average is omitted entirely rather than shown as a degenerate zero.

`done_summary_line` composes `reviewed`, `elapsed`, and (if `average_secs` returns `Some`) the average into one line with a singular/plural `"card"`/`"cards"` noun switch, joined by `·` separators, and clamped to `width` like every other row on the site.

`grade_bar_line` is the busiest function here: for grade `i` (0-3, indexing into `theme.grades`), it computes `pct` as the grade's percentage share of `reviewed` using the same add-half rounding trick as `average_secs` (`(200 * count + denominator) / (2 * denominator)`), guards the empty-session case by flooring the denominator to `reviewed.max(1)` (every bar is empty anyway when nothing was reviewed, so the arithmetic just needs to stay total rather than divide by zero), then lays out `margin, label, [bar track], [count], [pct]` against `width`. The degrade order under narrowing is explicit in the doc comment and mirrors the review screen's progress bar: the *track* shrinks first since a bar is a shape for comparison, not a measurement, and once it's shrunk to nothing the percentage stands down before the count does — because clamping the row from the right instead would print `1` for a true count of `12`, or `4 %` for a true `40 %`, and a wrong number is worse than an absent one.

## Key excerpt(s)

`average_secs`'s round-trip through its own formatted output — the reason the average never drifts from the elapsed time beside it:

```rust
fn average_secs(reviewed: u32, elapsed: &str) -> Option<u64> {
    if reviewed == 0 {
        return None;
    }
    let (mins, secs) = elapsed.split_once(':')?;
    let secs = mins.parse::<u64>().ok()? * 60 + secs.parse::<u64>().ok()?;
    let reviewed = u64::from(reviewed);
    Some((2 * secs + reviewed) / (2 * reviewed))
}
```

`grade_bar_line`'s stand-down-in-order degradation, matched to its doc comment's ordering (track, then percentage, then count):

```rust
let track = GRADE_BAR.min((width.saturating_sub(count_run + pct_run)) as u16);
if track > 0 {
    let (fill, rest) = progress_cells(count, reviewed.max(1), track);
    spans.push(Span::styled("\u{25ac}".repeat(fill as usize), theme.grades[i]));
    spans.push(Span::styled("\u{25ac}".repeat(rest as usize), theme.rule));
}
if count_run <= width {
    spans.push(Span::styled(count_col, if count == 0 { theme.dim } else { theme.bold }));
    if count_run + pct_run <= width {
        spans.push(Span::styled(pct_col, theme.dim));
    }
}
```

## Callers / callees

Each is called only from [UI dispatch](/walkthrough/ui/index)'s `draw()`, for `Screen::Done { reviewed, elapsed, grades }` and `Screen::Error { message }` respectively — both destructured directly out of `App::screen` before the call, so neither function touches `App` itself beyond `app.theme()`. `Screen::Done`/`Screen::Error` and the grading tally that populates `grades` live in [App state](/walkthrough/app/state) and [Review actions](/walkthrough/app/review-actions). Both files import `framed` and `hint_line` from `src/ui/chrome.rs`; `done.rs` also takes `cell_width`, `clamp_spans` and `progress_cells` from `src/ui/text.rs` — `progress_cells` being shared with the review screen's two progress rows is the reason it lives in `text.rs` rather than under `review/`. Both are covered on [Layout helpers](/walkthrough/ui/layout-helpers).

## Tests

`src/ui/done.rs`'s test module has both done-screen tests, and `src/ui/error.rs`'s has the error one; both build an `App<FakeClient>` through [app/fake.rs](/walkthrough/app/fake)'s `app_with` and read the buffer back with `buffer_text` from `src/ui/testsupport.rs`. `done_screen_shows_bars_counts_and_elapsed` drives a full session through the `App` and checks the rendered done screen shows correct per-grade bars, counts, and elapsed time. `grade_bars_stand_their_numbers_down_rather_than_truncate_them` pins the exact narrow-width degradation order in `grade_bar_line` — a share of `40 %` printing as `40` (missing the `%`) or the row truncating from the right are both treated as regressions here. `error_screen_offers_retry` checks the error screen renders Anki's message and offers the retry keymap.

## See also

- [Error & retry](/flows/error-retry)
