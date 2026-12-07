# Layout helpers: measurement, chrome & review geometry

Three files (see [UI dispatch](/walkthrough/ui/index)): `src/ui/text.rs` measures and truncates in terminal cells, `src/ui/chrome.rs` builds the reading column, tinted panels, micro-labels, chips and keycap hint row every screen wears (plus the one frame the image pane keeps), and `src/ui/review/layout.rs` holds the review screen's own geometry. Between them they are the primitives [Picker screen](/walkthrough/ui/picker), [Review screen](/walkthrough/ui/review), and [Done & error screens](/walkthrough/ui/done-and-error) build their rows out of.

## Public surface

Every item here is `pub(super)`, and nothing on this page is `pub` — but `super` is not the same module for all three files, so the reach differs. `text.rs` and `chrome.rs` sit directly under `ui`, so their `pub(super)` means `pub(in crate::ui)`: visible to every screen module, and to `ui::review`'s children too, since visibility extends to descendants. `review/layout.rs` sits under `ui::review`, so its `pub(super)` means `pub(in crate::ui::review)`: visible only to `review/mod.rs` and its siblings, and **not** to `ui::picker`, `ui::done` or `ui::error`. That narrower reach is deliberate — the review screen's geometry is not a site-wide primitive, and a new screen that wants `review_rows` or `image_area_and_body` belongs under `src/ui/review/` rather than getting those items widened (see [Adding a screen](/contributing/adding-a-screen)).

`src/ui/text.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn cell_width(s: &str) -> usize` | terminal-cell width of a string via `unicode-width` |
| `pub(super) fn cut_to_cells(s: &str, width: usize) -> String` | truncate a string to at most `width` cells on a character boundary |
| `pub(super) fn clamp_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>>` | truncate a span run to `width` cells, cutting the first span that overflows and dropping the rest |
| `pub(super) fn progress_cells(done: u32, total: u32, width: u16) -> (u16, u16)` | split a track into `(filled, remaining)` cells, `(0, width)` when `total == 0` |

`src/ui/chrome.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) const COLUMN_MAX: u16 = 88` | widest the review and picker columns grow |
| `pub(super) const NARROW_MAX: u16 = 72` | widest the done and error panels grow |
| `pub(super) const PANEL_LEFT: u16 = 3` / `PANEL_RIGHT: u16 = 2` | cells a panel spends on its rail and padding before text starts / keeps clear on its right |
| `pub(super) const RAIL: &str = "▎"` | the one-cell rail down a panel, a pill, or the selected picker row |
| `pub(super) fn column(area: Rect, max: u16) -> Rect` | `area` narrowed to at most `max` cells and centred horizontally |
| `pub(super) fn centred_block(area: Rect, rows: u16) -> Rect` | `area` cut to `rows` and centred vertically, or all of it when it is not taller |
| `pub(super) fn spaced(text: &str) -> String` | `question` → `Q U E S T I O N`: uppercase, one space between letters, three between words |
| `pub(super) fn label(text: &str, style: Style) -> Span<'static>` | a `spaced` micro-label span |
| `pub(super) fn label_fit(text: &str, style: Style, width: u16) -> Span<'static>` | `label`, or plain uppercase when the letter-spaced form cannot fit `width` |
| `pub(super) fn paint(frame: &mut Frame, area: Rect, style: Style)` | lay a background tint over `area` without touching its text |
| `pub(super) fn panel(frame: &mut Frame, area: Rect, rail: Option<Style>, theme: &Theme) -> Rect` | `theme.surface` tint plus an optional `▎` rail down the left edge; returns the inset text area |
| `pub(super) fn split_row(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: u16) -> Line<'static>` | `left` against the start, `right` against the end; `right` dropped unless both fit with a two-cell gap |
| `pub(super) fn chip(label: &str, value: &str, value_style: Style, theme: &Theme) -> Vec<Span<'static>>` | a tinted ` LABEL value ` chip: dim uppercase label, coloured value, `theme.raised` background |
| `pub(super) fn queue_chips(counts: (u32, u32, u32), theme: &Theme) -> Vec<Span<'static>>` | the `NEW` / `LRN` / `DUE` chips in their queue colours, one space apart |
| `pub(super) fn framed(left: Span<'static>, right: Option<Span<'static>>, width: u16, theme: &Theme) -> Block<'static>` | the thin rounded frame the image pane keeps, a title on each top corner, the right one dropped if both can't fit |
| `pub(super) fn hint_line(pairs: &[(&str, &str)], width: u16, theme: &Theme) -> Line<'static>` | one row of keycap hints; a hint that does not fit is dropped whole, with every one after it |

`src/ui/review/layout.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn image_area_and_body(area: Rect, width_percent: u16) -> (Rect, Rect)` | split a review card row into a `(text, image)` pair, the image taking `width_percent` (clamped 10..=60) of the width |
| `pub(super) fn column_cap(has_image: bool, image_width_percent: u16) -> u16` | the review column's width cap: `COLUMN_MAX`, grown so a picture's share comes on top of the reading width |
| `pub(super) const COMPACT_ROWS: u16 = 22` | the terminal height below which the review screen goes compact |
| `pub(super) const PILLS_MIN_WIDTH: u16 = 50` | narrowest column that gets the grade/reveal pills |
| `pub(super) const PILL_ROWS: u16 = 3` | rows a pill occupies |
| `pub(super) fn state_label(side: &Side) -> &'static str` | `"question"`/`"answer"` for `Side::Front`/`Side::Back` |
| `pub(super) struct ReviewRows { compact, header, progress, card, strip, rule, pills, keys }` | where each part of the review screen sits; the optional rows are `Option<Rect>` |
| `pub(super) fn review_rows(area: Rect, strip_rows: u16) -> ReviewRows` | vertical row plan for the review screen, roomy or compact |
| `pub(super) struct CardRegions { header, body, footer }` / `pub(super) fn card_regions(inner: Rect) -> CardRegions` | the card panel's header (state word + type chip), body and footer (progress) rows |
| `pub(super) fn card_body(area: Rect) -> Rect` | insets a compact (panel-less) card's body by a plain margin |
| `pub(super) fn expand_rules(text: Text<'static>, width: u16) -> Text<'static>` | replace `RULE_SENTINEL` lines with a real-width horizontal rule |

## Internal walkthrough

`image_area_and_body` is the simplest: one horizontal `Layout` split, `100 - width_percent` against `width_percent`, factored out as its own function (rather than inlined in `draw_review`) purely so the split ratio is unit-testable without building an `App` — its own file's test module calls it directly, which is what `pub(super)` still allows and `pub` is no longer needed for. The share comes from config (`Config::image_width_percent`, default 30, read through `App::image_width_percent()`) and is clamped here to 10..=60 rather than at load: config is a text file, and neither a pane too narrow to frame a picture nor one that starves the card text is worth honouring literally. The clamp lives with the layout code because that is what knows what a usable pane is. `column_cap` applies the same clamp from the other side: without a picture the review column stops at `COLUMN_MAX`; with one it becomes `COLUMN_MAX * 100 / (100 - image)`, so the picture's share is added to the reading width instead of taken out of it.

`COMPACT_ROWS = 22` and `PILLS_MIN_WIDTH = 50` decide which plan `review_rows` builds. A roomy screen is header, progress hairline, gap, card, gap, the type-answer strip and a gap when there is one, the `PILL_ROWS`-tall pills and a gap when the column is at least `PILLS_MIN_WIDTH` wide, then the keys row. Below 22 rows it goes "compact": header, card, strip, a hairline `rule` and keys — four rows of chrome instead of nine — and the header row becomes the merged one `compact_line` on [Review screen](/walkthrough/ui/review) draws. The doc comment on `COMPACT_ROWS` gives the arithmetic: the panel, the hairline, the pills and their hints are nine rows of chrome, and below the threshold the card needs those rows back. The plan is a list of `(Option<Slot>, Constraint)` pairs, gaps carrying `None`, and `ReviewRows` is filled by looking each slot back up after the split, so a row the plan left out is `None` rather than a zero-height `Rect`.

`card_regions` carves the inset area `panel` returns into the card's three parts and degrades as rows run out: at 9+ rows a padded layout (blank, header, blank, body, footer, blank); at 6+ header, blank, body, footer; at 3+ just header and body, because the state word is the one thing a card must keep; below that the body alone. `card_body` is the compact counterpart — no panel, just `min(3, width)` cells of left margin and one on the right — and still returns a valid (possibly zero-size) `Rect` on a tiny area rather than underflowing.

`column`, `centred_block` and `panel` are the shape every screen now shares: no rounded boxes, but a centred column (`COLUMN_MAX` for review and picker, `NARROW_MAX` for the done and error panels), a `theme.surface` tint laid over the terminal's own background rather than a full-screen fill, and a one-cell `▎` rail in the state colour down the panel's left edge. The doc comment on `panel` says why the rail exists alongside the tint: a coloured column stays legible beside kitty graphics where a filled background alone may not. `paint` is the bare tint (`theme.raised` under the type-in field, `theme.surface` under the picker's panel).

`spaced`, `label` and `label_fit` are the micro-label voice — `Q U E S T I O N`, `D E C K S`, `S E S S I O N   C O M P L E T E`, `E R R O R`. `label_fit` falls back to plain uppercase when the spaced form is too wide, because a state word cut in half is worse than one set tighter. `split_row` is how a label shares a row with something less important: it measures both built span runs and drops the right one unless both fit with a two-cell gap — the card's type chip beside the state word, the deck count beside `D E C K S`, the queue chips beside the breadcrumb. `chip` builds a single ` NEW 12 ` chip on `theme.raised`, and `queue_chips` the three-chip run the review header and the picker's wordmark row share. `RAIL` is the one glyph every rail uses — `panel`'s, `pill_row`'s and the selected picker row's.

`framed` survives only for the image pane: a kitty image sits better inside a border than on a bare tint, so the picture keeps a thin rounded `theme.rule` frame with `IMAGE` on the left and the protocol/size label on the right. The doc comment explains why it measures before attaching the right title: ratatui lays out the left and right corner titles from the same titles area, left first, and lets the right one silently overwrite whatever it lands on if both don't fit — so two titles that individually look fine can garble each other. `framed` measures `left.width() + right.width() + border_cells` against `width` and only attaches the right title when both fit.

`cell_width`, `cut_to_cells`, and `clamp_spans` are the width-measurement stack every row builder on the other three pages calls before rendering. `cell_width` wraps `Span::raw(s).width()` — the same `unicode-width` metric ratatui itself uses — specifically because `s.chars().count()` undercounts CJK characters (each occupies two terminal cells), and every fill/padding calculation built on a wrong count runs long and gets silently clipped by the renderer. The doc comment also flags the one residual gap even in this metric: halfwidth katakana voiced marks (`U+FF9E`/`U+FF9F`) are `Grapheme_Extend` and so `unicode-width` reports them as zero-width, while ratatui's buffer actually reserves a cell for each — so a row built entirely from marks written that way can still run one cell over per mark. `cut_to_cells` walks `char_indices()` accumulating `cell_width`, stopping (not slicing through) the character that would push `used` past `width`, so a wide character that would straddle the boundary is dropped whole rather than half-drawn. `clamp_spans` is the row-level version: it walks a `Vec<Span>`, passing spans through unchanged while they fit, then re-cuts the first span that overflows via `cut_to_cells` and drops every span after it — deliberately not attempting to squeeze a partial cell from the next span, since splicing an unrelated run onto a truncated one would look worse than a clean cut.

`hint_line` is the keymap row on every screen: each pair is a keycap — the key in `theme.keycap` (accent on the raised tint) — followed by its word in `theme.dim`, three cells between hints. It is a single function rather than per-screen literals so that spacing is decided once, and it drops whole hints from the right rather than clamping, because half a keycap reads as a different key.

`progress_cells` is the shared math behind the roomy progress hairline (`hairline`), the compact gauge (`compact_line`) and the done screen's grade bars (`grade_bar_line`): given a `(done, total)` and a cell budget, it returns `(filled, remaining)`, treating `total == 0` as "unknown" (fully empty track) rather than dividing by zero or claiming a full bar. It sits in `text.rs` rather than beside the two review rows that use it, which is the non-obvious placement on this page: `grade_bar_line` is on the *done* screen, so the only module both callers can reach is the shared measurement one. It is a cell-budget split, which is what `text.rs` is for.

`expand_rules` is a late-stage text transform: `render::html`'s `render_side` (see [HTML rendering](/walkthrough/render/html)) can't know the eventual terminal width when it builds a card's `Text`, so a horizontal rule inside card content is emitted as a `RULE_SENTINEL` placeholder line. `expand_rules` walks the built `Text` right before it's drawn and replaces every line that is exactly one `RULE_SENTINEL` span with a real line of `─` repeated to the actual inner width — deferring the width decision to draw time, which is also the only point a resize is known.

## Key excerpt(s)

`split_row`'s guard — the rule every two-ended row on every screen goes through:

```rust
let left_w: usize = left.iter().map(|s| s.width()).sum();
let right_w: usize = right.iter().map(|s| s.width()).sum();
let mut spans = left;
if !right.is_empty() && left_w + 2 + right_w <= width {
    spans.push(Span::raw(" ".repeat(width - left_w - right_w)));
    spans.extend(right);
}
Line::from(clamp_spans(spans, width))
```

`cell_width`/`cut_to_cells` — the CJK-safe measure-then-cut pair every row builder relies on:

```rust
pub(super) fn cell_width(s: &str) -> usize {
    Span::raw(s).width()
}

pub(super) fn cut_to_cells(s: &str, width: usize) -> String {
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
```

## Callers / callees

Consumed by every screen-drawing function: [Picker screen](/walkthrough/ui/picker)'s rows use `clamp_spans`, `column`, `paint`, `label`/`label_fit`, `split_row`, `queue_chips`, `RAIL` and `hint_line`; [Review screen](/walkthrough/ui/review)'s `header_line`/`compact_line`/`card_footer_line`/`hairline`/`pill_row` use `cell_width`, `cut_to_cells`, `clamp_spans`, `progress_cells`, `queue_chips`, `split_row`, `PANEL_LEFT` and `RAIL`, and `draw_review` itself uses `column`, `panel`, `paint`, `label_fit`, `split_row`, `framed` and `hint_line`; [Done & error screens](/walkthrough/ui/done-and-error) both use `column`, `centred_block`, `panel`, `label_fit` and `hint_line`, and `grade_bar_line` uses `progress_cells` and `cell_width`. `image_area_and_body`/`column_cap`/`review_rows`/`card_regions`/`card_body`/`expand_rules` are called from `draw_review` in `src/ui/review/mod.rs` alone, which is why they sit under `review/` rather than beside `text.rs`. Inside `ui`, `chrome.rs` reaches into `text.rs` for `clamp_spans` and `review/layout.rs` into `chrome.rs` for `COLUMN_MAX`; otherwise these helpers call only `ratatui`'s own layout/text types.

## Tests

Each of the three files pins its own helpers directly, separately from any full-screen render. `src/ui/text.rs`'s test module has `progress_cells_split_the_track`, checking the `(filled, remaining)` split at zero, full, and partial progress. `src/ui/review/layout.rs`'s has `image_pane_takes_its_configured_share_of_the_width`, `rule_sentinel_expands_to_the_body_width` (only lines that are exactly the sentinel are rewritten), `the_column_keeps_its_reading_width_when_a_picture_joins_it` for `column_cap`, and `a_roomy_review_is_nine_rows_of_chrome_around_the_card` / `a_stacked_diff_reserves_both_its_rows` / `compact_applies_below_the_threshold_only` / `a_column_too_narrow_for_four_pills_gets_the_single_row_footer` / `a_card_keeps_its_state_row_however_short_it_is` for the row plan and `card_regions`. `src/ui/chrome.rs`'s own module pins `micro_labels_are_uppercase_and_letter_spaced`, `the_column_is_centred_and_never_wider_than_its_cap` and `a_hint_row_drops_whole_hints_from_the_right_never_half_a_keycap` directly, and the fitting guards through full-screen renders — `image_pane_is_framed_and_labelled` and `narrow_image_pane_drops_the_label_but_keeps_the_title` for `framed`, `a_narrow_card_keeps_the_state_word_whole_and_drops_the_chip`, `an_image_card_drops_a_long_chip_rather_than_cutting_the_state_word` and `a_narrow_deck_panel_keeps_its_title_and_drops_the_count` for `label_fit`/`split_row`. The CJK width guard in `cell_width`/`cut_to_cells` is pinned by `cjk_deck_name_cannot_clip_the_counts` in `src/ui/picker.rs` and `cjk_deck_path_cannot_clip_the_header_counts` in `src/ui/review/rows.rs`, because what it defends is a rendered row, not a return value. `no_screen_panics_on_any_small_terminal` in `src/ui/draw.rs` sweeps every screen across tiny sizes and the mode-switch sizes (50 wide, 22 tall) so none of the `width - n` sums can underflow.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
