# Layout helpers: measurement, chrome & review geometry

Three files (see [UI dispatch](/walkthrough/ui/index)): `src/ui/text.rs` measures and truncates in terminal cells, `src/ui/chrome.rs` builds the reading column, the outline, the buttons and the key hints every screen uses, and `src/ui/review/layout.rs` holds the review screen's own geometry. Between them they are the primitives [Picker screen](/walkthrough/ui/picker), [Review screen](/walkthrough/ui/review), and [Done & error screens](/walkthrough/ui/done-and-error) build their rows out of.

## Public surface

Every item here is `pub(super)`, and nothing on this page is `pub` — but `super` is not the same module for all three files, so the reach differs. `text.rs` and `chrome.rs` sit directly under `ui`, so they are visible to every screen module, and to `ui::review`'s children too. `review/layout.rs` sits under `ui::review`, so it is visible only to `review/mod.rs` and its siblings, and **not** to `ui::picker`, `ui::done` or `ui::error`. That narrower reach is deliberate: a new screen that wants `review_rows` or `text_and_picture` belongs under `src/ui/review/` rather than getting those items widened (see [Adding a screen](/contributing/adding-a-screen)).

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
| `pub(super) const NARROW_MAX: u16 = 72` | widest the summary and error boxes grow |
| `pub(super) const PAD: u16 = 2` | cells kept clear between an outline and the text inside it |
| `pub(super) const GRADES: [&str; 4]` | `Again`, `Hard`, `Good`, `Easy`, in the order of their keys |
| `pub(super) fn column(area: Rect, max: u16) -> Rect` | `area` narrowed to at most `max` cells and centred horizontally |
| `pub(super) fn centred_block(area: Rect, rows: u16) -> Rect` | `area` cut to `rows` and centred vertically, or all of it when it is not taller |
| `pub(super) fn outline(frame, area: Rect, style: Style, top: Line, bottom: Line) -> Rect` | draws a square outline with `top` and `bottom` between its corners; returns the area inside |
| `pub(super) fn padded(inside: Rect) -> Rect` | that area less `PAD` cells on either side |
| `pub(super) fn text_area(area: Rect) -> Rect` | the same for an outline not drawn yet |
| `pub(super) fn edge(left: Vec<Span>, right: Vec<Span>, width: u16, line: Style) -> Line` | one horizontal edge, `─ left ───── right ─` |
| `pub(super) fn split_row(left: Vec<Span>, right: Vec<Span>, width: u16) -> Line` | `left` against the start, `right` against the end; `right` dropped unless both fit with a two-cell gap |
| `pub(super) fn button(text: Vec<Span>, theme: &Theme) -> Vec<Span>` | `text` with a cell of padding either side, on the `theme.raised` tint |
| `pub(super) fn hint_line(pairs: &[(&str, &str)], width: u16, theme: &Theme) -> Line` | one row of key hints; a hint that does not fit is dropped whole, with every one after it |

`src/ui/review/layout.rs`:

| Signature | Purpose |
|---|---|
| `pub(super) fn text_and_picture(area: Rect, width_percent: u16) -> (Rect, Rect)` | split the area inside a card, the picture taking `width_percent` (clamped 10..=60) and the text keeping `PAD` cells clear of it |
| `pub(super) fn column_cap(has_picture: bool, width_percent: u16) -> u16` | the review column's width cap: `COLUMN_MAX`, grown so a picture's share comes on top of the reading width |
| `pub(super) const COMPACT_ROWS: u16 = 16` | the terminal height below which the review screen goes compact |
| `pub(super) fn state_label(side: &Side) -> &'static str` | `"Question"`/`"Answer"` |
| `pub(super) struct ReviewRows { compact, header, card, rule, actions, keys }` | where each part of the review screen sits; `rule` is compact only, `actions` roomy only |
| `pub(super) fn review_rows(area: Rect) -> ReviewRows` | vertical row plan for the review screen, roomy or compact |
| `pub(super) fn compact_body(area: Rect) -> Rect` | insets a compact card's text to where it would sit inside an outline |
| `pub(super) fn is_mark(line: &Line, sentinel: &str) -> bool` | whether a line is nothing but one of the card renderer's placeholders |
| `pub(super) fn expand_tables(lines: Vec<Line<'static>>, tables: &[CardTable], width: u16) -> Vec<Line<'static>>` | replace each `TABLE_SENTINEL` line with the next table, laid out in `width` cells |
| `pub(super) fn expand_rules(text: Text<'static>, width: u16) -> Text<'static>` | replace `RULE_SENTINEL` lines with a real-width horizontal rule |

## Internal walkthrough

`column`, `outline` and `edge` are the shape every screen shares: a centred column (`COLUMN_MAX` for review and picker, `NARROW_MAX` for the summary and the error), and in it one square outline on the terminal's own background. Nothing inside the outline is filled. The outline's edges carry what a panel's header and footer would: `edge` lays a text against each end of a line, with a line cell at the corner and a space either side of the text.

```text
┌─ Answer ─────────────────── Cloze Vocab ─┐
```

Neither text is ever cut. When both do not fit it is the right one that goes, because the left one names what the box is; when that does not fit either, the edge is a plain line. `outline` draws the bottom edge before the top one, so a box one row high shows the edge that names it.

`split_row` is the same rule for a row with no line in it. It measures both built span runs and drops the right one unless both fit with a two-cell gap: the queue counts beside the breadcrumb, and the `esc`/`u` hints beside the compact grades.

`button` is the only tint in the interface apart from the selected deck. It wraps a text in a cell of padding and puts `theme.raised` under it, keeping each span's own colour. The grades, `space show answer` and every key in a hint row are buttons.

`hint_line` is the keys row on every screen: each pair is the key as a `button` in `theme.key`, then its word in `theme.dim`, two cells between hints. It drops whole hints from the right rather than clamping, because half a key reads as a different key.

`text_and_picture` is one horizontal `Layout` split, `100 - width_percent` against `width_percent`, less `PAD` cells at the end of the text so that no line of it touches the picture. The share comes from config (`Config::image_width_percent`, default 30, read through `App::image_width_percent()`) and is clamped here to 10..=60 rather than at load: config is a text file, and neither a picture too narrow to make out nor one that starves the text is worth honouring literally. `column_cap` applies the same clamp from the other side: without a picture the review column stops at `COLUMN_MAX`; with one it becomes `COLUMN_MAX * 100 / (100 - picture)`, so the picture's share is added to the reading width instead of taken out of it.

`COMPACT_ROWS = 16` decides which plan `review_rows` builds. A roomy screen is header, gap, card, gap, actions, gap, keys. Below 16 rows it is header, card, rule, keys, with no outline, and the header becomes the merged row `compact_line` draws (see [Review screen](/walkthrough/ui/review)). The outline, the gaps and the row of buttons are eight rows. The threshold was measured on 27 fronts taken from real decks: at 16 rows the longest still fits whole in a full-width column, and at 15 it does not. The card is the only part that takes the slack in either plan.

`cell_width`, `cut_to_cells`, and `clamp_spans` are the width-measurement stack every row builder on the other three pages calls before rendering. `cell_width` wraps `Span::raw(s).width()` — the same `unicode-width` metric ratatui itself uses — specifically because `s.chars().count()` undercounts CJK characters (each occupies two terminal cells), and every fill/padding calculation built on a wrong count runs long and gets silently clipped by the renderer. The doc comment also flags the one residual gap even in this metric: halfwidth katakana voiced marks (`U+FF9E`/`U+FF9F`) are `Grapheme_Extend` and so `unicode-width` reports them as zero-width, while ratatui's buffer actually reserves a cell for each — so a row built entirely from marks written that way can still run one cell over per mark. `cut_to_cells` walks `char_indices()` accumulating `cell_width`, stopping (not slicing through) the character that would push `used` past `width`, so a wide character that would straddle the boundary is dropped whole rather than half-drawn. `clamp_spans` is the row-level version: it walks a `Vec<Span>`, passing spans through unchanged while they fit, then re-cuts the first span that overflows via `cut_to_cells` and drops every span after it.

`progress_cells` is the shared math behind the progress on the outline (`progress_edge`), the compact gauge (`compact_line`) and the summary's grade bars (`grade_bar_line`): given a `(done, total)` and a cell budget, it returns `(filled, remaining)`, treating `total == 0` as "unknown" (fully empty track) rather than dividing by zero or claiming a full bar. It sits in `text.rs` because its callers are in two different screens.

`expand_rules` is a late-stage text transform: `render::html`'s `render_side` (see [HTML rendering](/walkthrough/render/html)) can't know the eventual terminal width when it builds a card's `Text`, so a horizontal rule inside card content is emitted as a `RULE_SENTINEL` placeholder line. `expand_rules` walks the built `Text` right before it's drawn and replaces every line that is exactly one `RULE_SENTINEL` span with a real line of `─` repeated to the actual inner width. `is_mark` is that test; `draw_review` uses it as well, to find the line where the template asks for the typed answer.

## Key excerpt(s)

`edge`'s two guards — the rule every outline goes through:

```rust
let (left_w, right_w) = (cells(&left), cells(&right));
let has_left = left_w > 0 && left_w <= width;
// One cell of line at least, or the two would read as one title.
let has_right = right_w > 0 && left_w + 1 + right_w <= width;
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

Every screen uses `column`, `outline`, `edge` and `hint_line`; [Review](/walkthrough/ui/review) and [Done & error](/walkthrough/ui/done-and-error) also use `padded`, and the latter `centred_block`. `review/layout.rs` is called from `draw_review` in `src/ui/review/mod.rs` alone, which is why it sits under `review/` rather than beside `text.rs`. Inside `ui`, `chrome.rs` reaches into `text.rs` for `clamp_spans` and `review/layout.rs` into `chrome.rs` for `COLUMN_MAX` and `PAD`; otherwise these helpers call only `ratatui`'s own layout and text types.

## Tests

`src/ui/text.rs` has `progress_cells_split_the_track`, checking the `(filled, remaining)` split at zero, full, and partial progress. `src/ui/chrome.rs` has `the_column_is_centred_and_never_wider_than_its_cap` and `a_hint_row_drops_whole_hints_from_the_right_never_half_a_keycap`. `src/ui/review/layout.rs` has `the_picture_takes_its_configured_share_of_the_width`, `the_column_grows_when_a_picture_joins_it` and `rule_sentinel_expands_to_the_body_width` (only lines that are exactly the sentinel are rewritten). The outline, its edges and the switch to compact are tested on whole screens in `src/ui/look_tests.rs` (see [UI dispatch](/walkthrough/ui/index#tests)). The CJK width guard is pinned by `cjk_deck_name_cannot_clip_the_counts` in `src/ui/picker.rs` and `cjk_deck_path_cannot_clip_the_header_counts` in `src/ui/review/rows.rs`, because what it defends is a drawn row, not a return value.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
