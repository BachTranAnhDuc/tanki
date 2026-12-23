# `src/ui/done.rs` + `src/ui/error.rs`

Two files within the `ui` module (see [UI dispatch](/walkthrough/ui/index)), one per screen that ends a session — `done.rs`'s summary and `error.rs`'s way out of a failure. They are documented together because they are the same shape: one outlined box, centred in a `NARROW_MAX` (72-cell) column, with its title on the top edge and a key hint row below, all from [Layout helpers](/walkthrough/ui/layout-helpers).

```text
┌─ Session complete ───────────────────────────────┐
│  40 cards      6:12      9s per card             │
│                                                  │
│  Again  ━━━─────────────────────────    4   10 % │
│  Hard   ━━━━────────────────────────    6   15 % │
│  Good   ━━━━━━━━━━━━━━━━━───────────   24   60 % │
│  Easy   ━━━━────────────────────────    6   15 % │
└──────────────────────────────────────────────────┘
```

## Public surface

The two screen entry points are `pub(super)`, so `ui::draw`'s dispatcher can reach them and nothing outside `ui` can. `done.rs`'s helpers are private to that file, as are its `GRADE_BAR`, `GRADE_LABEL_W` and `BOX_ROWS` constants.

| Signature | File | Purpose |
|---|---|---|
| `pub(super) fn draw_done(frame: &mut Frame, reviewed: u32, elapsed: &str, grades: &[u32; 4], theme: &Theme, area: Rect)` | `done.rs` | draws the summary: the stats, one bar per grade, the hints |
| `pub(super) fn draw_error(frame: &mut Frame, message: &str, theme: &Theme, area: Rect)` | `error.rs` | draws Anki's message verbatim in a red box, and the hints |
| `fn average_secs(reviewed: u32, elapsed: &str) -> Option<u64>` | `done.rs` | seconds per card, derived from the session's own `m:ss` elapsed string |
| `fn stat_line(reviewed: u32, elapsed: &str, width: u16, theme: &Theme) -> Line<'static>` | `done.rs` | `40 cards      6:12      9s per card` |
| `fn grade_bar_line(i: usize, label: &str, count: u32, reviewed: u32, width: u16, theme: &Theme) -> Line<'static>` | `done.rs` | one grade's row: label, filled bar, count, share of session |

## Internal walkthrough

`draw_done` takes its numbers as plain arguments (`reviewed`, `elapsed`, `grades: &[u32; 4]`), not `App`, because every one of them was already tallied locally as grades were pressed during the session; the screen itself makes no call to Anki and needs nothing beyond what `draw()`'s `Screen::Done { .. }` match arm already destructured. The outline and the title `Session complete` are in the accent. The four bars map `GRADES` — the same words the review screen's buttons use — into `grade_bar_line`. The hints are `esc pick another deck` and `q quit`.

`draw_error` is the same box in red: the outline is `theme.wrong` and the title the same in bold. The title says `Error`, never a guessed cause like `not connected`, because this one screen catches *every* action failure in the app, and naming a specific cause the actual message might contradict would be worse than naming none. The message is Anki's own words, reproduced verbatim in the default style and wrapped (`Wrap { trim: false }`) rather than clamped to one line, because a long AnkiConnect error's tail is often the part that actually names the cause. The box is as tall as the wrapped message: `Paragraph::line_count` counts its rows at the text's width, which is why `Cargo.toml` turns on ratatui's `unstable-rendered-line-info` feature. The hints are `r retry` and `q quit`.

`average_secs` is the one piece of arithmetic on this page that reads back its own previously-formatted output: rather than dividing a live elapsed `Duration` by `reviewed`, it re-parses the `elapsed: &str` argument's `m:ss` format (`split_once(':')`) that was itself already rendered as a snapshot when the session ended. This keeps the average's numerator in exact agreement with the elapsed time printed right next to it, instead of drifting off a `Duration` that (if read from a still-ticking clock) could disagree by the time the summary is actually drawn. Rounding uses the `(2 * secs + reviewed) / (2 * reviewed)` add-half-then-floor-divide trick to round to the nearest integer without floating point. `reviewed == 0` returns `None` outright: an average of `0s` would describe a session that never happened, so `stat_line` leaves it out.

`stat_line` sets the numbers bold and their words dim, six cells apart, and says `card` for one card. A stat that does not fit is dropped whole, along with every one after it, because a clamped `40` is `4`.

`grade_bar_line` computes the grade's share of `reviewed` with the same add-half rounding, guards the empty-session case by flooring the denominator to `reviewed.max(1)`, then lays out label, track, count and share against `width`. The bar is a `━` fill in the grade's colour over a `─` track in `theme.rule`, up to `GRADE_BAR` (28) cells. The *track* shrinks first since a bar is a shape for comparison, not a measurement, and once it has shrunk to nothing the percentage stands down before the count does — because clamping the row from the right instead would print `1` for a true count of `12`, or `4 %` for a true `40 %`, and a wrong number is worse than an absent one.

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

`grade_bar_line`'s stand-down order (track, then percentage, then count):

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

Each is called only from [UI dispatch](/walkthrough/ui/index)'s `draw()`, for `Screen::Done { reviewed, elapsed, grades }` and `Screen::Error { message }` respectively — both destructured directly out of `App::screen` before the call, so neither function touches `App` itself beyond `app.theme()`. `Screen::Done`/`Screen::Error` and the grading tally that populates `grades` live in [App state](/walkthrough/app/state) and [Review actions](/walkthrough/app/review-actions).

## Tests

`src/ui/look_tests.rs` compares both screens with the ones written out in the tests: `the_summary_is_one_box_with_a_bar_for_each_grade` (with one card and with none, too) and `an_error_is_ankis_whole_message_in_a_red_box`. In the files themselves, `a_stat_that_does_not_fit_is_dropped_whole` and `grade_bars_stand_their_numbers_down_rather_than_truncate_them` pin that no number is ever cut, at every width; `error_screen_offers_retry` checks the hints, and `a_long_message_is_wrapped_to_its_last_word_not_clipped` draws a message long enough to wrap many times and checks its last word still reaches the screen.

## See also

- [Error & retry](/flows/error-retry)
