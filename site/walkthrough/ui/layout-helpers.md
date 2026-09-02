# `src/ui/draw.rs` — layout helpers

One part of `src/ui/draw.rs` (see [UI dispatch](/walkthrough/ui/index)): the width-measuring, clamping, framing, and splitting primitives every screen builds its rows out of, shared by [Picker screen](/walkthrough/ui/picker), [Review screen](/walkthrough/ui/review), and [Done & error screens](/walkthrough/ui/done-and-error).

## Public surface

All twelve of these are private (`fn`, no `pub`) — internal to `draw.rs`, listed here because the sibling screen pages depend on their exact behavior.

| Signature | Purpose |
|---|---|
| `pub fn image_area_and_body(area: Rect, width_percent: u16) -> (Rect, Rect)` | split a review body into a `(text, image)` pair, the image taking `width_percent` (clamped 10..=60) of the width (only `pub` item on this page — public so layout math is unit-testable independent of `App`) |
| `fn state_label(side: &Side) -> &'static str` | `"question"`/`"answer"` for `Side::Front`/`Side::Back` |
| `fn review_constraints(height: u16, strip_rows: u16) -> Vec<Constraint>` | vertical row plan for the review screen, roomy or compact |
| `fn framed(left: Span<'static>, right: Option<Span<'static>>, width: u16, theme: &Theme) -> Block<'static>` | rounded bordered `Block` with a title on each top corner, dropping the right title if both can't fit |
| `fn card_block(side: &Side, chip: &str, width: u16, theme: &Theme) -> Block<'static>` | the card's own frame: state word left, type chip right |
| `fn card_body(area: Rect, framed: bool) -> Rect` | insets a card's body area past the state rail and (if framed) a blank top row |
| `fn cell_width(s: &str) -> usize` | terminal-cell width of a string via `unicode-width` |
| `fn cut_to_cells(s: &str, width: usize) -> String` | truncate a string to at most `width` cells on a character boundary |
| `fn clamp_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>>` | truncate a span run to `width` cells, cutting the first span that overflows and dropping the rest |
| `fn breadcrumb(deck: &str, width: usize) -> Vec<(bool, String)>` | split a `::`-qualified deck path into segments, collapsing ancestors into `…` when it doesn't fit |
| `fn progress_cells(done: u32, total: u32, width: u16) -> (u16, u16)` | split a track into `(filled, remaining)` cells, `(0, width)` when `total == 0` |
| `fn expand_rules(text: Text<'static>, width: u16) -> Text<'static>` | replace `RULE_SENTINEL` lines with a real-width horizontal rule |

## Internal walkthrough

`image_area_and_body` is the simplest: one horizontal `Layout` split, `100 - width_percent` against `width_percent`, factored out as its own function (rather than inlined in `draw_review`) purely so the split ratio is unit-testable without building an `App`. The share comes from config (`Config::image_width_percent`, default 30, read through `App::image_width_percent()`) and is clamped here to 10..=60 rather than at load: config is a text file, and neither a pane too narrow to frame a picture nor one that starves the card text is worth honouring literally. The clamp lives with the layout code because that is what knows what a usable pane is.

`state_label` and the `COMPACT_ROWS = 20` constant set up `review_constraints`, which is the vertical row plan for the whole review screen. Below 20 rows tall the screen goes "compact": it drops both gap rows and merges the status and progress rows into one (`compact_line` on [Review screen](/walkthrough/ui/review) draws that merged row). The doc comment on `COMPACT_ROWS` spells out the arithmetic that picked 20: seven rows of chrome plus a frame still leave an 11-row card worth framing at exactly the threshold, so below it the frame itself is what the body needs back — `review_constraints` and `card_body`'s `framed: bool` argument both key off the same compact/roomy split.

`framed` is the one `Block`-building function every screen calls — the card frame, the picker's deck box, the done screen's outer box, the error box, and the image pane all go through it, rather than each screen building its own `Block`. The doc comment explains why it has to exist as a single shared helper rather than being inlined per call site: ratatui lays out the left and right corner titles from the same titles area, left first, and lets the right one silently overwrite whatever it lands on if both don't fit — so two titles that individually look fine can garble each other into unreadable overlap. `framed` measures `left.width() + right.width() + border_cells` against `width` itself and only attaches the right title when it's certain both fit, dropping the right one otherwise. Centralizing that guard means every caller gets the fix for free instead of six copies of the same width check, one of which would eventually be missed on a resize path.

`card_block` and `card_body` are the review card's own frame and inset math. `card_body` degrades gracefully rather than assuming there's room: `left` is `min(4, area.width)` when framed (3 without a frame), and the top blank row only appears if `area.height >= 3` — a card_body call on a tiny area still returns a valid (possibly zero-size) `Rect` rather than underflowing.

`cell_width`, `cut_to_cells`, and `clamp_spans` are the width-measurement stack every row builder on the other three pages calls before rendering. `cell_width` wraps `Span::raw(s).width()` — the same `unicode-width` metric ratatui itself uses — specifically because `s.chars().count()` undercounts CJK characters (each occupies two terminal cells), and every fill/padding calculation built on a wrong count runs long and gets silently clipped by the renderer. The doc comment also flags the one residual gap even in this metric: halfwidth katakana voiced marks (`U+FF9E`/`U+FF9F`) are `Grapheme_Extend` and so `unicode-width` reports them as zero-width, while ratatui's buffer actually reserves a cell for each — so a row built entirely from marks written that way can still run one cell over per mark. `cut_to_cells` walks `char_indices()` accumulating `cell_width`, stopping (not slicing through) the character that would push `used` past `width`, so a wide character that would straddle the boundary is dropped whole rather than half-drawn. `clamp_spans` is the row-level version: it walks a `Vec<Span>`, passing spans through unchanged while they fit, then re-cuts the first span that overflows via `cut_to_cells` and drops every span after it — deliberately not attempting to squeeze a partial cell from the next span, since splicing an unrelated run onto a truncated one would look worse than a clean cut.

`breadcrumb` turns a `Parent::Child::Grandchild`-style deck path into displayable segments, truncating from the front (dropping ancestors, replacing them with a single `…`) rather than from the back — the doc comment's reasoning is that the deepest segment is the informative one, so it's the leaf that's kept whole even if that means the joined breadcrumb still runs over `width` slightly (the caller's `clamp_spans` absorbs any excess).

`progress_cells` is the shared math behind both the roomy progress bar (`progress_line`) and the compact gauge (`compact_line`) and the done screen's grade bars (`grade_bar_line`): given a `(done, total)` and a cell budget, it returns `(filled, remaining)`, treating `total == 0` as "unknown" (fully empty track) rather than dividing by zero or claiming a full bar.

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
fn cell_width(s: &str) -> usize {
    Span::raw(s).width()
}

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
```

## Callers / callees

Consumed by every screen-drawing function: [Picker screen](/walkthrough/ui/picker)'s `picker_row_line`/`deck_row_line` use `clamp_spans` and `count_cols`'s width math; [Review screen](/walkthrough/ui/review)'s `status_line`/`compact_line`/`progress_line` use `breadcrumb`, `cell_width`, `clamp_spans`, and `progress_cells`; [Done & error screens](/walkthrough/ui/done-and-error)'s `grade_bar_line` uses `progress_cells` and `cell_width`. `card_block`/`card_body`/`image_area_and_body` are called directly from `draw_review`. None of these helpers call out of `draw.rs` except into `ratatui`'s own layout/text types.

## Tests

The test module pins these helpers directly, separately from any full-screen render: `breadcrumb_keeps_the_deepest_segment_when_truncated`, `breadcrumb_is_untouched_when_it_fits`, and `breadcrumb_of_a_single_segment_is_current` cover `breadcrumb`'s truncation and single-segment cases; `progress_cells_split_the_track` checks the `(filled, remaining)` split at zero, full, and partial progress; `rule_sentinel_expands_to_the_body_width` confirms `expand_rules` only rewrites lines that are exactly the sentinel. The title-overlap guard in `framed` and the CJK width guard in `cell_width`/`cut_to_cells` are pinned indirectly through full-screen renders on the other pages (`a_narrow_card_keeps_the_state_word_whole_and_drops_the_chip`, `cjk_deck_name_cannot_clip_the_counts`, `cjk_deck_path_cannot_clip_the_status_counts`) rather than as isolated unit tests of the helper itself.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
