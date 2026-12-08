# `src/ui/review/`

A directory of four files within the `ui` module (see [UI dispatch](/walkthrough/ui/index)), which together draw `Screen::Review` — the header row and progress hairline (or their compact merge), the tinted card panel, the grade or reveal pills, the keys row, and the type-in-the-answer strip. `mod.rs` is the screen assembly, `rows.rs` the individual header, footer and pill rows, `typing.rs` the type-answer strip, and `layout.rs` the geometry (covered on [Layout helpers](/walkthrough/ui/layout-helpers) with the other shared primitives). See also [Picker screen](/walkthrough/ui/picker) and [Done & error screens](/walkthrough/ui/done-and-error) for the other screens `draw()` can reach.

## Public surface

`draw_review` is `pub(super)`, so `ui::draw`'s dispatcher can reach it. The row builders are `pub(super)` too, which inside `review/` means visible to `mod.rs` and its siblings and nowhere else; `keys_line` (in `mod.rs`), `pill_row` (in `rows.rs`) and `diff_spans` (in `typing.rs`) are used only within their own files and stay plain private `fn`s.

`src/ui/review/mod.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect)` | draws the whole review screen: header, hairline, card panel, image pane, type strip, pills, keys |
| `fn keys_line(side: &Side, type_front: bool, pills: bool, buttons: usize, intervals: &[String], width: u16, theme: &Theme) -> Line<'static>` | the bottom row: secondary keys under the pills, or the main action itself when there are no pills |

`src/ui/review/rows.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn header_line(deck: &str, queue: (u32, u32, u32), width: u16, theme: &Theme) -> Line<'static>` | roomy layout's top row: deck breadcrumb left, `NEW`/`LRN`/`DUE` chips right |
| `pub(super) fn hairline(reviewed: u32, total: u32, width: u16, theme: &Theme) -> Line<'static>` | roomy layout's progress row: accent `━` fill over a `─` track, the column's full width |
| `pub(super) fn card_footer_line(reviewed: u32, total: u32, elapsed: &str, width: u16, theme: &Theme) -> Line<'static>` | the card panel's footer, right-aligned: `n/total` and the session clock |
| `pub(super) fn compact_line(state: Span<'static>, deck: &str, chip: &str, progress: (u32, u32), elapsed: &str, width: u16, theme: &Theme) -> Line<'static>` | compact layout's one merged header row |
| `pub(super) fn recap_line(front: &Text<'static>, back: &Text<'static>, width: u16, theme: &Theme) -> Option<Line<'static>>` | dim one-line recap of the question, shown above the answer: the first non-blank question line the answer does not already show; `None` when the answer repeats every question line |
| `pub(super) fn breadcrumb(deck: &str, width: usize) -> Vec<(bool, String)>` | split a `::`-qualified deck path into segments, collapsing ancestors into `…` when it doesn't fit |
| `pub(super) fn grade_row(buttons: usize, intervals: &[String], theme: &Theme) -> Line<'static>` | the one-row grade list (compact and narrow layouts): `1 again 10m    2 hard 1d    …` |
| `pub(super) fn grade_pills(buttons: usize, intervals: &[String], width: u16, theme: &Theme) -> Vec<Line<'static>>` | three rows of grade pills that together fill `width` exactly (two-cell gaps; the cells a whole division leaves over go one each to the first pills), `key  LABEL` over the interval |
| `pub(super) fn reveal_pill(key: &str, action: &str, width: u16, theme: &Theme) -> Vec<Line<'static>>` | the front's single full-width pill: `SPACE  SHOW ANSWER` or `ENTER  CHECK ANSWER` |

`src/ui/review/typing.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn type_strip_lines(ta: &TypeAnswerState, side: &Side, theme: &Theme, width: u16) -> Vec<Line<'static>>` | the type-answer strip: input line (front) or provided/correct diff (back) |
| `fn diff_spans(label: &str, spans: &[DiffSpan], theme: &Theme) -> Vec<Span<'static>>` | one labelled diff run (`"you  …"` or `"ans  …"`), coloured per `DiffKind` |

The panel, label, chip, split-row and keycap-hint primitives this screen draws with (`panel`, `label_fit`, `split_row`, `queue_chips`, `paint`, `hint_line`, `framed`, and the `RAIL` glyph) are `chrome.rs`'s and are documented on [Layout helpers](/walkthrough/ui/layout-helpers).

## Internal walkthrough

`draw_review` opens by pulling everything it needs off `app` *before* destructuring `&app.screen` — `app.is_typing()`, `app.theme().clone()`, `app.elapsed()`, the queue tuple, and whether an image is showing — because the immutable borrow from matching `&app.screen` would otherwise conflict with reading other `app` fields afterward. The same prologue narrows `area` to the centred reading column: `column(area, column_cap(has_image, app.image_width_percent()))`, which is `COLUMN_MAX` (88) cells for a text card and wider when a picture joins it. The `let ... else { return }` on `Screen::Review { card, side, front, back, type_answer }` mirrors `draw_picker`'s guard.

Two clones are worth noting for what they *don't* cost: `body_text` clones only the currently-visible side's `Text` (front or back, chosen by `(side, back)`), and `front_text` is only cloned when `side == Side::Back` — the comment is explicit that this is "a deep clone on a 200 ms redraw loop", i.e. the review screen redraws on a timer (for the elapsed clock), so paying for the question's text on every front-side frame would be wasted work the back side actually needs.

The type-in-the-answer strip is measured *before* the vertical layout is built, not after: `type_strip_lines` runs first, and `strip.len()` (0, 1, or 2 rows) feeds into `review_rows(col, strip.len() as u16)`. This ordering — content before layout — is what lets `review_rows` reserve exactly the right number of rows for a stacked two-row diff instead of guessing a fixed height. `review_rows` returns a `ReviewRows` with a named `Rect` per part (`header`, `card`, `keys`) and `Option<Rect>` for the parts a given plan may leave out (`progress`, `strip`, `rule`, `pills`), so each draw below is an `if let Some(..)` rather than an index that has to agree with the layout's shape.

The compact/roomy branch is a single `if r.compact { .. } else { .. }` around the header: compact renders one `compact_line` (state word in uppercase, deck, card-type chip, count, gauge, clock) into `r.header`; roomy renders `header_line` into `r.header` and `hairline` into `r.progress`.

The card itself: if an image is showing, `image_area_and_body` splits `r.card` into text and image at `app.image_width_percent()` (config's `image_width_percent`, default 30); otherwise the whole row is text. In roomy mode the text side becomes a borderless tinted `panel` with a `▎` rail down its left edge in the state colour (`theme.state_front`, the accent, for a question; `theme.state_back`, teal, for an answer). `card_regions` cuts the panel's inset into header, body and footer: the header is a `split_row` of the letter-spaced state word (`label_fit`, so `Q U E S T I O N`/`A N S W E R`, or plain uppercase when too narrow) against the uppercased card-type chip — the chip is what yields when both can't share the row — and the footer is `card_footer_line`. The chip is the model name lowercased with ` · type-in` appended on a typing front, then uppercased for the panel. Compact mode has no panel at all: `card_body(text_area)` just insets a margin, and the state word and chip move into `compact_line`.

When the side is `Back`, `recap_line` and a `RULE_SENTINEL` line are prepended to the body's lines — this is the "recap" that shows the question above the answer, which the comment says used to not exist (revealing threw the question away entirely). `recap_line` is handed the back's text as well and skips any question line the back repeats: Cloze Vocab, Oxford Grammar and Phrasal Verbs open both sides with the same chip header or title, and recapping it directly above an answer that begins with it printed it twice (`the_back_draws_a_header_shared_with_the_front_only_once` pins this). When every question line is repeated there is no recap and no rule. `expand_rules` then turns the sentinel into a real rule at the body's actual width right before the whole `Text` is handed to a `Paragraph` with `Wrap { trim: false }` and the app's own `scroll` offset.

The image pane, when present, is the one framed thing on the screen: `framed()` gives it a thin rounded `theme.rule` border with `IMAGE` as the left title — the comment frames this as a deliberate distinction: the image is its own pane, not card chrome, so it keeps a frame even where the card has none. Its `framed()` call passes an `Option<Span>` label (protocol + pixel size) that gets dropped rather than collide with `IMAGE` on a narrow pane, via the guard documented on [Layout helpers](/walkthrough/ui/layout-helpers)' `framed`.

The picture itself is drawn by `StatefulImage::new().resize(Resize::Fit(Some(FilterType::Lanczos3)))` into the block's inner area. The explicit filter matters: `StatefulImage::new()` alone means `Resize::Fit(None)`, and `None` is nearest-neighbour, which turns the pane-fitting downscale of a diagram into ragged strokes. `Resize::Fit` also never *enlarges*, which is why [Media](/architecture/media) rasterizes SVGs above pane size in the first place — the two decisions only work together. The resize runs once per pane size, not per frame: the `StatefulProtocol` caches the encoded image until `needs_resize` sees a different area.

The type strip, if present, is drawn into `r.strip`. On a supported typing front it is a field: `paint` lays `theme.raised` under the strip first; the unsupported-card note and the back's diff stay plain text. Each line is then passed through `clamp_spans` at the strip's actual width — a second clamp on top of whatever `type_strip_lines` already assumed, since the strip may be narrower than the column after the vertical `Layout` runs.

Compact mode then draws `r.rule`, a one-row `─` hairline between the card and the keys. Roomy mode draws the pills into `r.pills` when the column is at least `PILLS_MIN_WIDTH` (50) wide: `grade_pills` on `Back`; `reveal_pill("enter", "check answer", ..)` on a typing front and `reveal_pill("space", "show answer", ..)` otherwise. Every pill row comes from `pill_row`: a `▎` rail (the grade's colour, or `state_front` for the reveal pill) on the raised tint, then the content centred in the remaining cells. `grade_pills` divides the width into `buttons.min(4)` equal pills two cells apart; row 1 carries the bold key and uppercase label, row 2 the interval.

The final keys row comes from `keys_line`, which branches on `(side, pills)`. With pills on screen the grades or the reveal key are already visible, so the row is only the secondary keys as keycap hints (`r replay`, `u undo` on the back, `s suspend`, `esc decks`, `q quit`). Without pills (compact, or a column under 50 cells) it carries the main action itself: on `Back` it is `grade_row` plus, space permitting, an `esc decks   u undo` tail (added only if `used + TAIL + 8 <= width`, all-or-nothing rather than a half-visible tail); on `Front` it is `hint_line` led by `("enter", "check")` when `is_typing()` and `("space", "reveal")` otherwise — the comment on `app.is_typing()`'s caller explains this only applies to a *supported* type-answer front (cloze/missing-field cards fall back to reveal), so the row never promises a check action a card can't actually perform.

`header_line` and `compact_line` share the same breadcrumb-elastic, counts-fixed trade, and both go through `breadcrumb` below: the deck name absorbs whatever width is left after the fixed-width count run is reserved, and the counts are drawn all-or-nothing. In `header_line` the counts are `queue_chips` (`NEW n`, `LRN n`, `DUE n` in the queue colours on `theme.raised`), kept only when they leave at least eight cells of breadcrumb, since a clamped count run would render `DUE 33` as `DUE 3`; the breadcrumb is indented `PANEL_LEFT` cells so it lines up with the card's body text. `compact_line` additionally has to shed *optional* segments (clock, then gauge, then chip) in that specific order before it starts touching the deck name at all, because the merged row has five things to carry where the roomy layout spreads them over a header, a hairline and the card panel — the doc comment is explicit about this ordering: the clock goes first because the compact design doesn't even name it, the gauge is a shape rather than a measurement, and the chip goes last because it's the closest thing to a fact of the group before the name itself. `card_footer_line` applies the same rule to its own run: the clock stands down first, then the count, never clamped.

`grade_row` and `grade_pills` draw up to 4 buttons (`buttons.min(4)`) even though their `LABELS` always have exactly again/hard/good/easy — Anki's v3 scheduler is usually 4-button, but a card can legitimately offer fewer, and neither builder may assume all four exist.

`breadcrumb`, which `header_line` and `compact_line` both call, turns a `Parent::Child::Grandchild`-style deck path into displayable segments, truncating from the front (dropping ancestors, replacing them with a single `…`) rather than from the back — the doc comment's reasoning is that the deepest segment is the informative one, so it's the leaf that's kept whole even if that means the joined breadcrumb still runs over `width` slightly (the caller's `clamp_spans` absorbs any excess). It sits in `rows.rs` beside its only two callers rather than with the shared measurement helpers, because a deck path is a review-row concern and no other screen has one.

`type_strip_lines` branches three ways: an unsupported front returns a single dim note line (`ta.unsupported`); a supported front returns the `❯ <input>▌` line — accent `❯` prompt, the typed text, and an accent `▌` cursor; a back with a comparison builds two labelled diff runs via `diff_spans` (`"you  …"` and `"ans  …"`) and decides between one shared row or two stacked rows purely by measuring `one_row`'s total width against the strip's `width` — never truncating either run, because (per the doc comment) a sentence-length cloze answer is exactly the text the reviewer came for. `diff_spans` itself just maps each `DiffSpan`'s `DiffKind` (`Good`/`Bad`/`Missed`) to the matching theme color and concatenates.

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

`review_rows`' compact-vs-roomy plan, from `src/ui/review/layout.rs` — the single place that decides which rows exist at all:

```rust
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
```

## Callers / callees

`draw_review` is called only from [UI dispatch](/walkthrough/ui/index)'s `draw()` when `app.screen` is `Screen::Review`. It reads `Screen::Review`'s `card`/`side`/`front`/`back`/`type_answer` fields and `App::is_typing`/`elapsed`/`reviewed`/`session_total`/`queue_new`/`queue_learn`/`queue_review`/`image`/`image_label`/`scroll`/`theme` from [App state](/walkthrough/app/state) and [Review actions](/walkthrough/app/review-actions). `body_text`'s HTML-derived `Text` comes from [HTML rendering](/walkthrough/render/html) via `RULE_SENTINEL`/`expand_rules`; `DiffSpan`/`DiffKind` come from [Type answer](/walkthrough/render/typeans). Within `ui`, `mod.rs` is the only caller of `rows.rs`, `typing.rs` and `layout.rs`, and it shares the `chrome.rs` primitives and the width helpers with every other screen — see [Layout helpers](/walkthrough/ui/layout-helpers).

## Tests

Each file in the directory carries its own `#[cfg(test)] mod tests`, and they split along what each one can claim. `layout.rs` pins the pure geometry: `a_roomy_review_is_nine_rows_of_chrome_around_the_card`, `a_stacked_diff_reserves_both_its_rows`, `compact_applies_below_the_threshold_only` and `a_column_too_narrow_for_four_pills_gets_the_single_row_footer` pin the row plan at and around the `COMPACT_ROWS` and `PILLS_MIN_WIDTH` boundaries, `a_card_keeps_its_state_row_however_short_it_is` pins `card_regions`, and `image_pane_takes_its_configured_share_of_the_width` / `the_column_keeps_its_reading_width_when_a_picture_joins_it` the horizontal split and `column_cap`. `rows.rs` pins the rows against a width budget without rendering a screen: `header_line_never_overflows_a_narrow_area`, `the_compact_row_never_overflows_and_never_cuts_its_count` and `the_card_footer_stands_its_numbers_down_rather_than_truncate_them` cover the all-or-nothing count-run rule at narrow widths, including a CJK deck path (`cjk_deck_path_cannot_clip_the_header_counts`); `the_compact_row_carries_the_whole_design_frame` checks the full ordered content of the merged compact row against the design wireframe; `the_hairline_fills_its_width_in_proportion_to_progress` covers `hairline`; `grade_pills_fill_the_width_and_carry_label_over_interval`, `grade_pills_honour_a_three_button_card_and_missing_intervals` and `the_reveal_pill_names_its_key_and_action_across_the_width` cover the pills; `grade_row_renders_one_entry_per_button`, `grade_row_honours_a_three_button_card` and `grade_row_tolerates_missing_intervals` cover `grade_row`; and the three `breadcrumb_*` tests cover its truncation and single-segment cases. `typing.rs` pins the strip: `type_front_shows_input_strip_not_raw_token`, `type_front_uses_a_prompt_and_a_thin_cursor`, `type_back_labels_the_diff_you_and_ans_on_one_row` and `type_back_stacks_the_diff_when_one_row_cannot_hold_it` cover front/back and the one-row/two-row decision end to end, with `supported_type_front_header_and_footer_show_enter_check` and `unsupported_type_front_does_not_show_enter_check` on the keys row's promise. `mod.rs` keeps the tests that need the whole screen assembled: `review_front_titles_the_card_question`, `review_back_titles_the_card_answer_and_keeps_the_question` and `review_header_shows_progress_against_the_session_total` for the card panel and header, `review_footer_shows_interval_labels` and `footer_shows_every_grade_button_on_one_line` for the grades in place, `review_no_longer_boxes_the_type_strip`, `a_compact_terminal_still_names_the_card_type` (a regression guard for the chip being built but silently unused on the compact path), and `review_draws_both_rows_of_a_stacked_diff` (a regression guard for the layout reserving one row when it should reserve two). The state-word and chip fitting on the panel header are pinned in `src/ui/chrome.rs` (see [Layout helpers](/walkthrough/ui/layout-helpers)).

## See also

- [App state](/architecture/app-state)
- [Review session](/flows/review-session)
- [Type answer](/flows/type-answer)
