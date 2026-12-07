# `src/ui/done.rs` + `src/ui/error.rs`

Two files within the `ui` module (see [UI dispatch](/walkthrough/ui/index)), one per screen that ends a session — `done.rs`'s per-grade summary and `error.rs`'s retry prompt — sharing the column, panel, label and hint primitives from [Layout helpers](/walkthrough/ui/layout-helpers). They are documented together because they are the same shape: a tinted `panel` with a coloured rail, centred in a `NARROW_MAX` (72-cell) column, a fixed row plan inside it headed by a letter-spaced title, and a keycap hint row below. See also [Picker screen](/walkthrough/ui/picker) and [Review screen](/walkthrough/ui/review) for the screens `draw()` reaches for the other two `Screen` variants.

## Public surface

The two screen entry points are `pub(super)`, so `ui::draw`'s dispatcher can reach them and nothing outside `ui` can. `done.rs`'s three helpers below them are plain private `fn`s used only within that file, as are its `GRADE_BAR`, `GRADE_LABEL_W` and `PANEL_ROWS` constants; `error.rs` likewise keeps `wrapped_rows` and its `PANEL_CHROME` constant private.

| Signature | File | Purpose |
|---|---|---|
| `pub(super) fn draw_done(frame: &mut Frame, reviewed: u32, elapsed: &str, grades: &[u32; 4], theme: &Theme, area: Rect)` | `done.rs` | draws the session-complete panel: title, three stats, one bar per grade, keymap |
| `pub(super) fn draw_error(frame: &mut Frame, message: &str, theme: &Theme, area: Rect)` | `error.rs` | draws the error panel: Anki's message verbatim, retry/quit keymap |
| `fn average_secs(reviewed: u32, elapsed: &str) -> Option<u64>` | `done.rs` | seconds-per-card, derived from the session's own `m:ss` elapsed string |
| `fn stat_lines(reviewed: u32, elapsed: &str, width: u16, theme: &Theme) -> [Line<'static>; 2]` | `done.rs` | three side-by-side stats: bold `40` / `6:12` / `9s` over dim `CARDS` / `TIME` / `AVG / CARD` |
| `fn grade_bar_line(i: usize, label: &str, count: u32, reviewed: u32, width: u16, theme: &Theme) -> Line<'static>` | `done.rs` | one grade's row: label, filled bar, count, share of session |
| `fn wrapped_rows(line: &str, width: usize) -> usize` | `error.rs` | rows one message line takes when word-wrapped to `width` cells |

## Internal walkthrough

`draw_done` takes its numbers as plain arguments (`reviewed`, `elapsed`, `grades: &[u32; 4]`), not `App`, because — per the doc comment — every one of them was already tallied locally as grades were pressed during the session; the screen itself makes no call to Anki and needs nothing beyond what `draw()`'s `Screen::Done { .. }` match arm already destructured. It narrows the area to `column(area, NARROW_MAX)` and centres a block of `PANEL_ROWS + 2` rows vertically (`centred_block`): the panel (11 rows), a gap, and the keymap. The panel is `panel(.., Some(theme.state_back), ..)` — the surface tint with a teal rail — and its inset area splits into padding, the title, a gap, two rows of stats, a gap, a 4-row block for the grade bars (exactly one row per `LABELS` entry — `AGAIN`/`HARD`/`GOOD`/`EASY`, in the same order as `grade_row`/`grade_pills` on [Review screen](/walkthrough/ui/review)), and trailing padding. The title is `label_fit("session complete", theme.state_back, ..)`, i.e. `S E S S I O N   C O M P L E T E` in teal. The four bars are built by mapping `LABELS.iter().enumerate()` straight into `grade_bar_line` calls and rendering them as one multi-line `Paragraph` rather than four separate widgets. The keymap is `hint_line` with `esc pick another deck` and `q quit`.

`draw_error` is the same panel family with different content: the rail and the title are `theme.type_bad` red, the title `label_fit("error", ..)` (`E R R O R`, bold). The doc comment is explicit about a design decision worth noting for anyone extending this screen: the title says `ERROR`, never a guessed cause like `not connected`, because this one screen catches *every* action failure in the app, and naming a specific cause the actual message might contradict would be worse than naming none. The message is Anki's own words, reproduced verbatim in the default style — the colour goes on the title and rail instead — and wrapped (`Wrap { trim: false }`) rather than clamped to one line, because a long AnkiConnect error's tail is often the part that actually names the cause. The panel is sized to fit it: `draw_error` sums `wrapped_rows` over the message's lines at the panel's text width (`area.width - PANEL_LEFT - PANEL_RIGHT`), adds one row of slack, adds `PANEL_CHROME` (padding, title, gap, padding), and centres that many rows plus the gap and hint row. `wrapped_rows` simulates greedy word wrap — words fill a row, a word wider than a row is broken across as many as it needs — because word wrap breaks earlier than a plain `ceil(width / columns)` character count would, and an estimate that comes up short clips exactly the tail that matters. The keymap is `r retry`, `q quit`.

`average_secs` is the one piece of arithmetic on this page that reads back its own previously-formatted output: rather than dividing a live elapsed `Duration` by `reviewed`, it re-parses the `elapsed: &str` argument's `m:ss` format (`split_once(':')`) that was itself already rendered as a snapshot when the session ended. The doc comment explains why: this keeps the average's numerator in exact agreement with the elapsed time printed right next to it, instead of drifting off a `Duration` that (if read from a still-ticking clock) could disagree by the time the Done screen is actually drawn. Rounding uses the `(2 * secs + reviewed) / (2 * reviewed)` add-half-then-floor-divide trick to round to the nearest integer without floating point. `reviewed == 0` returns `None` outright — `avg 0s` would describe a session that never happened, so `stat_lines` shows a dim `–` instead of a number.

`stat_lines` lays the three stats out as columns of an equal third of `width` each: a bold value on the first line, its dim caption on the second, the noun switching between `CARD` and `CARDS`. Numbers are the facts, so they carry the weight and the captions recede. A stat whose value or caption doesn't fit its third is dropped whole — along with every stat after it — rather than clamped, because a clamped `40` is `4`.

`grade_bar_line` is the busiest function here: for grade `i` (0-3, indexing into `theme.grades`), it computes `pct` as the grade's percentage share of `reviewed` using the same add-half rounding trick as `average_secs` (`(200 * count + denominator) / (2 * denominator)`), guards the empty-session case by flooring the denominator to `reviewed.max(1)` (every bar is empty anyway when nothing was reviewed, so the arithmetic just needs to stay total rather than divide by zero), then lays out `label, [bar track], [count], [pct]` against `width`. The bar is a `━` fill in the grade's colour over a `─` track in `theme.rule`, up to `GRADE_BAR` (28) cells. The degrade order under narrowing is explicit in the doc comment: the *track* shrinks first since a bar is a shape for comparison, not a measurement, and once it's shrunk to nothing the percentage stands down before the count does — because clamping the row from the right instead would print `1` for a true count of `12`, or `4 %` for a true `40 %`, and a wrong number is worse than an absent one.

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
    spans.push(Span::styled(
        "\u{2501}".repeat(fill as usize),
        theme.grades[i],
    ));
    spans.push(Span::styled("\u{2500}".repeat(rest as usize), theme.rule));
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
```

## Callers / callees

Each is called only from [UI dispatch](/walkthrough/ui/index)'s `draw()`, for `Screen::Done { reviewed, elapsed, grades }` and `Screen::Error { message }` respectively — both destructured directly out of `App::screen` before the call, so neither function touches `App` itself beyond `app.theme()`. `Screen::Done`/`Screen::Error` and the grading tally that populates `grades` live in [App state](/walkthrough/app/state) and [Review actions](/walkthrough/app/review-actions). Both files import `centred_block`, `column`, `hint_line`, `label_fit`, `panel` and `NARROW_MAX` from `src/ui/chrome.rs` (`error.rs` also `PANEL_LEFT`/`PANEL_RIGHT`); `done.rs` also takes `cell_width`, `clamp_spans` and `progress_cells` from `src/ui/text.rs`, and `error.rs` takes `cell_width` — `progress_cells` being shared with the review screen's hairline and compact gauge is the reason it lives in `text.rs` rather than under `review/`. Both are covered on [Layout helpers](/walkthrough/ui/layout-helpers).

## Tests

`src/ui/done.rs`'s test module has the done-screen tests, and `src/ui/error.rs`'s has the error ones; the screen-level ones build an `App<FakeClient>` through [app/fake.rs](/walkthrough/app/fake)'s `app_with` and read the buffer back with `buffer_text` from `src/ui/testsupport.rs`. `done_screen_shows_bars_counts_and_elapsed` drives a session through the `App` and checks the rendered done screen shows the `S E S S I O N   C O M P L E T E` title, the singular `CARD` caption, all four grade labels and the exit hint. `the_stats_show_cards_time_and_the_average_per_card` pins `stat_lines`' values, caption columns and the no-average-for-an-empty-session rule, and `a_stat_that_does_not_fit_its_third_is_dropped_whole` that no number is ever cut. `grade_bars_stand_their_numbers_down_rather_than_truncate_them` pins the exact narrow-width degradation order in `grade_bar_line` — a share of `40 %` printing as `40` (missing the `%`) or the row truncating from the right are both treated as regressions here. `error_screen_offers_retry` checks the error screen renders Anki's message and offers the retry keymap, and `a_long_message_is_wrapped_to_its_last_word_not_clipped` renders a message long enough to wrap many times and checks its last word still reaches the screen.

## See also

- [Error & retry](/flows/error-retry)
