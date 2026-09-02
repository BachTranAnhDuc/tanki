# Layout helpers: measurement, chrome & review geometry

Three files (see [UI dispatch](/walkthrough/ui/index)): `src/ui/text.rs` measures and truncates in terminal cells, `src/ui/chrome.rs` builds the frame and hint row every screen wears, and `src/ui/review/layout.rs` holds the review screen's own geometry. Between them they are the primitives [Picker screen](/walkthrough/ui/picker), [Review screen](/walkthrough/ui/review), and [Done & error screens](/walkthrough/ui/done-and-error) build their rows out of.

## Public surface

Every item here is `pub(super)`, and nothing on this page is `pub` — but `super` is not the same module for all three files, so the reach differs. `text.rs` and `chrome.rs` sit directly under `ui`, so their `pub(super)` means `pub(in crate::ui)`: visible to every screen module, and to `ui::review`'s children too, since visibility extends to descendants. `review/layout.rs` sits under `ui::review`, so its `pub(super)` means `pub(in crate::ui::review)`: visible only to `review/mod.rs` and its siblings, and **not** to `ui::picker`, `ui::done` or `ui::error`. That narrower reach is deliberate — the review screen's geometry is not a site-wide primitive, and a new screen that wants `review_constraints` or `image_area_and_body` belongs under `src/ui/review/` rather than getting those items widened (see [Adding a screen](/contributing/adding-a-screen)).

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
| `pub(super) fn framed(left: Span<'static>, right: Option<Span<'static>>, width: u16, theme: &Theme) -> Block<'static>` | rounded bordered `Block` with a title on each top corner, dropping the right title if both can't fit |
| `pub(super) fn hint_line(pairs: &[(&str, &str)], width: u16, theme: &Theme) -> Line<'static>` | one row of `key word` pairs, used for the front-side and picker keymaps |

`src/ui/review/layout.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn image_area_and_body(area: Rect, width_percent: u16) -> (Rect, Rect)` | split a review body into a `(text, image)` pair, the image taking `width_percent` (clamped 10..=60) of the width |
| `pub(super) const COMPACT_ROWS: u16 = 20` | the terminal height below which the review screen goes compact |
| `pub(super) fn state_label(side: &Side) -> &'static str` | `"question"`/`"answer"` for `Side::Front`/`Side::Back` |
| `pub(super) fn review_constraints(height: u16, strip_rows: u16) -> Vec<Constraint>` | vertical row plan for the review screen, roomy or compact |
| `pub(super) fn card_block(side: &Side, chip: &str, width: u16, theme: &Theme) -> Block<'static>` | the card's own frame: state word left, type chip right |
| `pub(super) fn card_body(area: Rect, framed: bool) -> Rect` | insets a card's body area past the state rail and (if framed) a blank top row |
| `pub(super) fn expand_rules(text: Text<'static>, width: u16) -> Text<'static>` | replace `RULE_SENTINEL` lines with a real-width horizontal rule |

## Internal walkthrough

`image_area_and_body` is the simplest: one horizontal `Layout` split, `100 - width_percent` against `width_percent`, factored out as its own function (rather than inlined in `draw_review`) purely so the split ratio is unit-testable without building an `App` — its own file's test module calls it directly, which is what `pub(super)` still allows and `pub` is no longer needed for. The share comes from config (`Config::image_width_percent`, default 30, read through `App::image_width_percent()`) and is clamped here to 10..=60 rather than at load: config is a text file, and neither a pane too narrow to frame a picture nor one that starves the card text is worth honouring literally. The clamp lives with the layout code because that is what knows what a usable pane is.

`state_label` and the `COMPACT_ROWS = 20` constant set up `review_constraints`, which is the vertical row plan for the whole review screen. Below 20 rows tall the screen goes "compact": it drops both gap rows and merges the status and progress rows into one (`compact_line` on [Review screen](/walkthrough/ui/review) draws that merged row). The doc comment on `COMPACT_ROWS` spells out the arithmetic that picked 20: seven rows of chrome plus a frame still leave an 11-row card worth framing at exactly the threshold, so below it the frame itself is what the body needs back — `review_constraints` and `card_body`'s `framed: bool` argument both key off the same compact/roomy split.

`framed` is the one `Block`-building function every screen calls — the card frame, the picker's deck box, the done screen's outer box, the error box, and the image pane all go through it, rather than each screen building its own `Block`. The doc comment explains why it has to exist as a single shared helper rather than being inlined per call site: ratatui lays out the left and right corner titles from the same titles area, left first, and lets the right one silently overwrite whatever it lands on if both don't fit — so two titles that individually look fine can garble each other into unreadable overlap. `framed` measures `left.width() + right.width() + border_cells` against `width` itself and only attaches the right title when it's certain both fit, dropping the right one otherwise. Centralizing that guard means every caller gets the fix for free instead of six copies of the same width check, one of which would eventually be missed on a resize path.

`card_block` and `card_body` are the review card's own frame and inset math. `card_body` degrades gracefully rather than assuming there's room: `left` is `min(4, area.width)` when framed (3 without a frame), and the top blank row only appears if `area.height >= 3` — a card_body call on a tiny area still returns a valid (possibly zero-size) `Rect` rather than underflowing.

`cell_width`, `cut_to_cells`, and `clamp_spans` are the width-measurement stack every row builder on the other three pages calls before rendering. `cell_width` wraps `Span::raw(s).width()` — the same `unicode-width` metric ratatui itself uses — specifically because `s.chars().count()` undercounts CJK characters (each occupies two terminal cells), and every fill/padding calculation built on a wrong count runs long and gets silently clipped by the renderer. The doc comment also flags the one residual gap even in this metric: halfwidth katakana voiced marks (`U+FF9E`/`U+FF9F`) are `Grapheme_Extend` and so `unicode-width` reports them as zero-width, while ratatui's buffer actually reserves a cell for each — so a row built entirely from marks written that way can still run one cell over per mark. `cut_to_cells` walks `char_indices()` accumulating `cell_width`, stopping (not slicing through) the character that would push `used` past `width`, so a wide character that would straddle the boundary is dropped whole rather than half-drawn. `clamp_spans` is the row-level version: it walks a `Vec<Span>`, passing spans through unchanged while they fit, then re-cuts the first span that overflows via `cut_to_cells` and drops every span after it — deliberately not attempting to squeeze a partial cell from the next span, since splicing an unrelated run onto a truncated one would look worse than a clean cut.

`hint_line` is `chrome.rs`'s other export and the counterpart to `framed`: one row of `key word` pairs — the picker's keymap and the review front's — with the key letter in `theme.key` and the word dim, three cells of indent and four between pairs. It is a single function rather than per-screen literals so that spacing is decided once, and it ends by passing the whole run through `clamp_spans`, so a terminal too narrow for every pair loses the tail rather than wrapping. That call is the only dependency `chrome.rs` has inside `ui`.

`progress_cells` is the shared math behind the roomy progress bar (`progress_line`), the compact gauge (`compact_line`) and the done screen's grade bars (`grade_bar_line`): given a `(done, total)` and a cell budget, it returns `(filled, remaining)`, treating `total == 0` as "unknown" (fully empty track) rather than dividing by zero or claiming a full bar. It sits in `text.rs` rather than beside the two review rows that use it, which is the non-obvious placement on this page: `grade_bar_line` is on the *done* screen, so the only module both callers can reach is the shared measurement one. It is a cell-budget split, which is what `text.rs` is for.

`expand_rules` is a late-stage text transform: `render::html`'s `render_side` (see [HTML rendering](/walkthrough/render/html)) can't know the eventual terminal width when it builds a card's `Text`, so a horizontal rule inside card content is emitted as a `RULE_SENTINEL` placeholder line. `expand_rules` walks the built `Text` right before it's drawn and replaces every line that is exactly one `RULE_SENTINEL` span with a real line of `─` repeated to the actual inner width — deferring the width decision to draw time, which is also the only point a resize is known.

## Key excerpt(s)

`framed`'s title-collision guard — the reason this function exists as one shared helper instead of six inlined `Block` constructions:

```rust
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

Consumed by every screen-drawing function: [Picker screen](/walkthrough/ui/picker)'s `picker_row_line`/`deck_row_line` use `clamp_spans` and `count_cols`'s width math; [Review screen](/walkthrough/ui/review)'s `status_line`/`compact_line`/`progress_line` use `cell_width`, `cut_to_cells`, `clamp_spans` and `progress_cells`; [Done & error screens](/walkthrough/ui/done-and-error)'s `grade_bar_line` uses `progress_cells` and `cell_width`, and both those screens frame themselves with `framed` and close with `hint_line`. `card_block`/`card_body`/`image_area_and_body`/`review_constraints`/`expand_rules` are called from `draw_review` in `src/ui/review/mod.rs` alone, which is why they sit under `review/` rather than beside `text.rs`. None of these helpers call anywhere else inside `ui` except `chrome.rs` and `review/layout.rs` reaching into `text.rs`, plus `ratatui`'s own layout/text types.

## Tests

Each of the three files pins its own helpers directly, separately from any full-screen render. `src/ui/text.rs`'s test module has `progress_cells_split_the_track`, checking the `(filled, remaining)` split at zero, full, and partial progress. `src/ui/review/layout.rs`'s has `rule_sentinel_expands_to_the_body_width`, confirming `expand_rules` only rewrites lines that are exactly the sentinel, and `compact_drops_the_gaps_below_the_threshold_only` / `review_constraints_drop_the_strip_when_absent` for the row plan. The title-overlap guard in `framed` and the CJK width guard in `cell_width`/`cut_to_cells` are pinned through full-screen renders instead — `a_narrow_card_keeps_the_state_word_whole_and_drops_the_chip` lives in `src/ui/chrome.rs`'s own test module, `cjk_deck_name_cannot_clip_the_counts` in `src/ui/picker.rs`'s and `cjk_deck_path_cannot_clip_the_status_counts` in `src/ui/review/rows.rs`'s — because what they defend is a rendered row, not a return value.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
