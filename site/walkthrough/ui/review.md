# `src/ui/review/`

A directory of four files within the `ui` module (see [UI dispatch](/walkthrough/ui/index)), which together draw `Screen::Review` — the card frame, status/progress rows (or their compact merge), the grade buttons, and the type-in-the-answer strip. `mod.rs` is the screen assembly, `rows.rs` the individual header and footer rows, `typing.rs` the type-answer strip, and `layout.rs` the geometry (covered on [Layout helpers](/walkthrough/ui/layout-helpers) with the other shared primitives). See also [Picker screen](/walkthrough/ui/picker) and [Done & error screens](/walkthrough/ui/done-and-error) for the other screens `draw()` can reach.

## Public surface

`draw_review` is `pub(super)`, so `ui::draw`'s dispatcher can reach it. The row builders are `pub(super)` too, which inside `review/` means visible to `mod.rs` and its siblings and nowhere else; `diff_spans` is used only within `typing.rs` and stays a plain private `fn`.

`src/ui/review/mod.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect)` | draws the whole review screen: header row(s), card, image pane, type strip, rule, keys |

`src/ui/review/rows.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn status_line(deck: &str, queue: (u32, u32, u32), width: u16, theme: &Theme) -> Line<'static>` | roomy layout's top row: deck breadcrumb left, queue counts right |
| `pub(super) fn progress_line(reviewed: u32, total: u32, elapsed: &str, width: u16, theme: &Theme) -> Line<'static>` | roomy layout's second row: hairline bar, `n/total`, session clock |
| `pub(super) fn compact_line(state: Span<'static>, deck: &str, chip: &str, progress: (u32, u32), elapsed: &str, width: u16, theme: &Theme) -> Line<'static>` | compact layout's one merged header row |
| `pub(super) fn recap_line(front: &Text<'static>, width: u16, theme: &Theme) -> Line<'static>` | dim one-line recap of the question, shown above the answer |
| `pub(super) fn breadcrumb(deck: &str, width: usize) -> Vec<(bool, String)>` | split a `::`-qualified deck path into segments, collapsing ancestors into `…` when it doesn't fit |
| `pub(super) fn grade_row(buttons: usize, intervals: &[String], theme: &Theme) -> Line<'static>` | the back-side grade buttons: `1 again 10m  2 hard 1d  …` |

`src/ui/review/typing.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn type_strip_lines(ta: &TypeAnswerState, side: &Side, theme: &Theme, width: u16) -> Vec<Line<'static>>` | the type-answer strip: input line (front) or provided/correct diff (back) |
| `fn diff_spans(label: &str, spans: &[DiffSpan], theme: &Theme) -> Vec<Span<'static>>` | one labelled diff run (`"you  …"` or `"ans  …"`), coloured per `DiffKind` |

The keymap row this screen closes with, `hint_line`, is `chrome.rs`'s and is documented on [Layout helpers](/walkthrough/ui/layout-helpers) with `framed`.

## Internal walkthrough

`draw_review` opens by pulling everything it needs off `app` *before* destructuring `&app.screen` — `app.is_typing()`, `app.theme().clone()`, `app.elapsed()`, and the queue tuple — because the immutable borrow from matching `&app.screen` would otherwise conflict with reading other `app` fields afterward. The `let ... else { return }` on `Screen::Review { card, side, front, back, type_answer }` mirrors `draw_picker`'s guard.

Two clones are worth noting for what they *don't* cost: `body_text` clones only the currently-visible side's `Text` (front or back, chosen by `(side, back)`), and `front_text` is only cloned when `side == Side::Back` — the comment is explicit that this is "a deep clone on a 200ms redraw loop", i.e. the review screen redraws on a timer (for the elapsed clock), so paying for the question's text on every front-side frame would be wasted work the back side actually needs.

The type-in-the-answer strip is measured *before* the vertical layout is built, not after: `type_strip_lines` runs first, and `strip.len()` (0, 1, or 2 rows) feeds into `review_constraints(area.height, strip.len() as u16)`. This ordering — content before layout — is what lets `review_constraints` reserve exactly the right number of rows for a stacked two-row diff instead of guessing a fixed height.

The compact/roomy branch is a single `if compact { .. } else { .. }` around which header row(s) get drawn: compact renders one `compact_line` into `chunks[0]`; roomy renders `status_line` into `chunks[0]` and `progress_line` into `chunks[1]`. `card_i`/`keys_i`/`rule_i`/`strip_i` are then computed as literal or `chunks.len()`-relative indices into the same `chunks` slice `review_constraints` built, rather than each row being addressed by a named field — the layout and the indexing into it are two different functions that must agree on shape, which is exactly what `review_constraints_are_seven_rows_of_chrome_with_a_strip` and its siblings in the test module pin.

The card body itself: if `app.image.is_some()`, `image_area_and_body` splits the card's chunk into text and image at `app.image_width_percent()` (config's `image_width_percent`, default 30); otherwise the whole chunk is text. In roomy mode the text side gets a `card_block` frame with a coloured rail (`▏`) painted down its left edge in the state colour — the comment notes the rail, not a filled background, is the state cue because a solid background would compete with an image rendered via a terminal graphics protocol (kitty/sixel) elsewhere in the same frame. Compact mode skips the frame and rail entirely (`card_body(text_area, false)`), consistent with `COMPACT_ROWS`'s premise that a short terminal can't afford the frame.

When the side is `Back`, `recap_line` and a `RULE_SENTINEL` line are prepended to the body's lines — this is the "recap" that shows the question above the answer, which the comment says used to not exist (revealing threw the question away entirely). `expand_rules` then turns that sentinel into a real rule at the body's actual width right before the whole `Text` is handed to a `Paragraph` with `Wrap { trim: false }` and the app's own `scroll` offset.

The image pane, when present, is *always* framed via `framed()` even in compact mode where the card itself has none — the comment frames this as a deliberate distinction: the image is its own pane, not card chrome, so it keeps its border regardless of the surrounding compactness. Its `framed()` call passes an `Option<Span>` label (protocol + pixel size) that gets silently dropped rather than collide with the `"image"` title word on a narrow pane, via the same guard documented on [Layout helpers](/walkthrough/ui/layout-helpers)' `framed`.

The picture itself is drawn by `StatefulImage::new().resize(Resize::Fit(Some(FilterType::Lanczos3)))` into the block's inner area. The explicit filter matters: `StatefulImage::new()` alone means `Resize::Fit(None)`, and `None` is nearest-neighbour, which turns the pane-fitting downscale of a diagram into ragged strokes. `Resize::Fit` also never *enlarges*, which is why [Media](/architecture/media) rasterizes SVGs above pane size in the first place — the two decisions only work together. The resize runs once per pane size, not per frame: the `StatefulProtocol` caches the encoded image until `needs_resize` sees a different area.

The type strip, if present, is drawn as its own `Paragraph` in `chunks[strip_i]`, with `clamp_spans` applied to each line at the strip's actual chunk width — a second clamp on top of whatever `type_strip_lines` already assumed about `area.width`, since the strip's own chunk may be narrower than the full review area after the vertical `Layout` runs.

The final keys row differs by side: on `Back` it's `grade_row` plus, space permitting, an `esc decks   u undo` tail (added only if `used + TAIL + 8 <= keys_w`, again all-or-nothing rather than a half-visible tail); on `Front` it's `hint_line` with a `lead` pair that's `("enter", "check")` when `is_typing()` and `("space", "reveal")` otherwise — the comment on `app.is_typing()`'s caller explains this only applies to a *supported* type-answer front (cloze/missing-field cards fall back to reveal), so the hint row never promises a check action a card can't actually perform.

`status_line` and `compact_line` share the same breadcrumb-elastic, counts-fixed trade, and both go through `breadcrumb` below: the deck name absorbs whatever width is left after the fixed-width count run is reserved, and the counts are drawn all-or-nothing. `compact_line` additionally has to shed *optional* segments (clock, then gauge, then chip) in that specific order before it starts touching the deck name at all, because the merged row has five things to carry where the roomy layout spreads them over two rows — the doc comment is explicit about this ordering: the clock goes first because the compact design doesn't even name it, the gauge is a shape rather than a measurement, and the chip goes last because it's the closest thing to a fact of the group before the name itself.

`grade_row` draws up to 4 buttons (`buttons.min(4)`) even though `LABELS` always has exactly `again/hard/good/easy` — Anki's v3 scheduler is usually 4-button, but a card can legitimately offer fewer, and `grade_row`'s job is to never assume all four exist.

`breadcrumb`, which `status_line` and `compact_line` both call, turns a `Parent::Child::Grandchild`-style deck path into displayable segments, truncating from the front (dropping ancestors, replacing them with a single `…`) rather than from the back — the doc comment's reasoning is that the deepest segment is the informative one, so it's the leaf that's kept whole even if that means the joined breadcrumb still runs over `width` slightly (the caller's `clamp_spans` absorbs any excess). It sits in `rows.rs` beside its only two callers rather than with the shared measurement helpers, because a deck path is a review-row concern and no other screen has one.

`type_strip_lines` branches three ways: an unsupported front returns a single dim note line (`ta.unsupported`); a supported front returns the `❯ <input>▏` prompt-and-cursor line; a back with a comparison builds two labelled diff runs via `diff_spans` (`"you  …"` and `"ans  …"`) and decides between one shared row or two stacked rows purely by measuring `one_row`'s total width against the strip's `width` — never truncating either run, because (per the doc comment) a sentence-length cloze answer is exactly the text the reviewer came for. `diff_spans` itself just maps each `DiffSpan`'s `DiffKind` (`Good`/`Bad`/`Missed`) to the matching theme color and concatenates.

## Key excerpt(s)

The measure-then-decide one-row-vs-two-row diff split in `type_strip_lines` — the reason the type-answer diff never gets truncated:

```rust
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
```

`review_constraints`' compact-vs-roomy row plan, from `src/ui/review/layout.rs` — the single place that decides which rows exist at all:

```rust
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
```

## Callers / callees

`draw_review` is called only from [UI dispatch](/walkthrough/ui/index)'s `draw()` when `app.screen` is `Screen::Review`. It reads `Screen::Review`'s `card`/`side`/`front`/`back`/`type_answer` fields and `App::is_typing`/`elapsed`/`reviewed`/`session_total`/`image`/`scroll`/`theme` from [App state](/walkthrough/app/state) and [Review actions](/walkthrough/app/review-actions). `body_text`'s HTML-derived `Text` comes from [HTML rendering](/walkthrough/render/html) via `RULE_SENTINEL`/`expand_rules`; `DiffSpan`/`DiffKind` come from [Type answer](/walkthrough/render/typeans). Within `ui`, `mod.rs` is the only caller of `rows.rs`, `typing.rs` and `layout.rs`, and it shares `framed`/`hint_line` and the width primitives with every other screen — see [Layout helpers](/walkthrough/ui/layout-helpers).

## Tests

Each file in the directory carries its own `#[cfg(test)] mod tests`, and they split along what each one can claim. `layout.rs` pins the pure geometry: `review_constraints_are_seven_rows_of_chrome_with_a_strip`, `compact_drops_the_gaps_below_the_threshold_only` and `review_constraints_drop_the_strip_when_absent` pin the exact row-count arithmetic at and around the `COMPACT_ROWS` boundary, and `image_pane_takes_its_configured_share_of_the_width` the horizontal split. `rows.rs` pins the rows against a width budget without rendering a screen: `status_line_never_overflows_a_narrow_area`, `the_compact_row_never_overflows_and_never_cuts_its_count` and `the_progress_row_stands_its_numbers_down_rather_than_truncate_them` cover the all-or-nothing count-run rule across all three header rows at narrow widths, including a CJK deck path (`cjk_deck_path_cannot_clip_the_status_counts`); `the_compact_row_carries_the_whole_design_frame` checks the full ordered content of the merged compact row against the design wireframe; `grade_row_renders_one_entry_per_button`, `grade_row_honours_a_three_button_card` and `grade_row_tolerates_missing_intervals` cover `grade_row`; and the three `breadcrumb_*` tests cover its truncation and single-segment cases. `typing.rs` pins the strip: `type_front_shows_input_strip_not_raw_token`, `type_front_uses_a_prompt_and_a_thin_cursor`, `type_back_labels_the_diff_you_and_ans_on_one_row` and `type_back_stacks_the_diff_when_one_row_cannot_hold_it` cover front/back and the one-row/two-row decision end to end, with `supported_type_front_header_and_footer_show_enter_check` and `unsupported_type_front_does_not_show_enter_check` on the hint row's promise. `mod.rs` keeps the tests that need the whole screen assembled: `review_front_titles_the_card_question`, `review_back_titles_the_card_answer_and_keeps_the_question` and `review_header_shows_progress_against_the_session_total` for the card frame and header, `review_footer_shows_interval_labels` and `footer_shows_every_grade_button_on_one_line` for the footer in place, `review_no_longer_boxes_the_type_strip`, `a_compact_terminal_still_names_the_card_type` (a regression guard for the chip being built but silently unused on the compact path), and `review_draws_both_rows_of_a_stacked_diff` (a regression guard for the layout reserving one row when it should reserve two).

## See also

- [App state](/architecture/app-state)
- [Review session](/flows/review-session)
- [Type answer](/flows/type-answer)
