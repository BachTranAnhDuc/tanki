# `src/ui/picker.rs`

Its own file within the `ui` module (see [UI dispatch](/walkthrough/ui/index)): everything that draws `Screen::Picker` — the wordmark row, the tinted deck panel with its tree, rail-marked selection and queue-count columns, and the keycap hints — built on the primitives in [Layout helpers](/walkthrough/ui/layout-helpers).

## Public surface

`draw_picker` is `pub(super)`, so `ui::draw`'s dispatcher can reach it and nothing outside `ui` can. Every row builder below it is a plain private `fn`, used only within this file, as are the three width constants `RAIL_W`, `COUNTS_W` and `TICK_W`.

| Signature | Purpose |
|---|---|
| `pub(super) fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect)` | draws the whole picker screen: wordmark row, deck panel (title, header, rows), hints |
| `fn count_cols(counts: (u32, u32, u32), theme: &Theme) -> [Span<'static>; 3]` | the three right-aligned `new`/`lrn`/`due` number spans, dimmed at zero |
| `fn picker_summary_line(counts: (u32, u32, u32), width: u16, theme: &Theme) -> Line<'static>` | top line: `T A N K I`, `PICK A DECK`, and the collection-wide `NEW`/`LRN`/`DUE` chips |
| `fn picker_header_line(width: u16, theme: &Theme) -> Line<'static>` | column labels (`new  lrn  due`) aligned over the row counts |
| `fn picker_row_line(name: Vec<Span<'static>>, counts: (u32, u32, u32), due: u32, selected: bool, width: u16, theme: &Theme) -> Line<'static>` | one row: rail, name, count columns, `✓` if nothing due |
| `fn deck_row_line(row: &DeckRow, selected: bool, width: u16, theme: &Theme) -> Line<'static>` | builds a `DeckRow`'s indent/marker/leaf-name spans, then delegates to `picker_row_line` |

## Internal walkthrough

`draw_picker` starts by pattern-matching `&app.screen` for `Screen::Picker { tree, selected }` — a `let else { return }` guard rather than an `unwrap`, since `draw_picker` is only ever called from `draw()`'s already-matched arm but the field access still needs the pattern. It calls `tree.visible_rows()` (from [Deck tree](/walkthrough/app/deck-tree)) once and derives the "All due" synthetic row's totals by summing every *root*-depth row's `new`/`learn`/`review`/`due` — the comment notes this mirrors the arithmetic `App` itself uses for the same total, and that deeper rows are already folded into their root's aggregate, so summing only `depth == 0` rows avoids double-counting a deck and its children.

The screen is narrowed to the centred `column(area, COLUMN_MAX)` (88 cells) and split into a fixed five-row vertical `Layout`: summary line, gap, the deck panel (`Min(3)`, takes the slack), gap, keymap hints. The deck panel has no border: `paint` lays `theme.surface` over it, and — unlike the review card — it is not inset, because its rows carry their own margins. Below a one-row top padding the panel splits again into a title row, the column header, a gap, and the row list filling whatever remains (`Min(0)`). The title row is a `split_row` of the letter-spaced `D E C K S` (`label_fit`, dim bold) against the row count (`"1 deck"` / `"12 decks"`, from `rows.len()`), so the count is what goes when the two cannot share the row.

The row list is a `ratatui::widgets::List` built from `ListItem`s, not styled via `ListState`'s built-in highlight — the comment explains why: reverse-video selection is invisible on some terminals, so selection is painted into the row itself as a `▎` rail in `theme.state` (the accent), the `theme.selected` background over the whole line, and a bold name, and `ListState` is kept only for the scrolling behavior it provides on a collection too large to fit. Every span on the row goes through `theme.on_selected`, which keeps the counts readable on that background. The "All due" item is synthesized as a two-line `ListItem` (a `picker_row_line` plus a blank `Line::raw("")`) rather than a tree row, so it stays visually separated from the deck list without consuming an index that would otherwise shift every `DeckRow`'s position in the `selected` index space — `*selected == 0` is "All due", and `*selected == i + 1` is `rows[i]`.

`count_cols` is the per-row count formatting behind `picker_row_line`: each of the three counts is right-padded to 5 characters and dimmed if zero, so a finished subtree's `0` visually recedes rather than competing with decks that still have cards due. `picker_header_line` assumes the same three 5-wide columns (`COUNTS_W`) so each label sits over its own numbers.

`picker_summary_line` is the top banner: three cells of indent, the `T A N K I` wordmark in `theme.key`, `PICK A DECK` dim, and — through `split_row` — the collection-wide `NEW n` / `LRN n` / `DUE n` chips (`queue_chips`, the same run the review header uses) against the right edge. `split_row` drops the chip run whole when it can't fit beside the left side with a two-cell gap, so the row is then just the wordmark and purpose. This mirrors `header_line`'s all-or-nothing count rule on [Review screen](/walkthrough/ui/review): a clipped count digit is a wrong number, so the fallback is to drop the whole run, not truncate it.

`picker_header_line` similarly refuses to print a lie: below `RAIL_W + COUNTS_W + TICK_W` cells the row functions themselves stop printing columns at all (see `picker_row_line` below), so a header naming three columns that aren't actually there would mislead — it returns `Line::default()` (empty) in that case.

`picker_row_line` is the busiest function on this page: it takes a pre-built `name` span run (already carrying indent/marker/bold styling from the caller) plus `counts` and `due`, and lays out `margin, rail, margin, name, [fill], [counts], [✓ or blank]`, then sets `theme.selected` as the whole line's style when `selected`. The name is the elastic column — it's what gets truncated (with a trailing `…`) when space is short, never the counts, because a clipped count digit renders a wrong number while a shortened deck name is merely less informative. Below the width the counts need at all (`suffix = RAIL_W + counts_w + TICK_W`), the trade reverses entirely: the counts and tick column are dropped and the name gets the whole remaining row, because a rail with neither a name nor a number says nothing useful. The `✓` column is always drawn at a fixed 4 cells wide regardless of whether it's showing a checkmark or blank space, so every row in the list fills its area identically whether or not that subtree is finished.

`deck_row_line` is a thin adapter: it builds the name span run for one `DeckRow` — two cells of indent per `depth`, an expand marker (`·` for a leaf, `▾`/`▸` for expanded/collapsed parents), and the leaf name (bold if selected) — then hands that straight to `picker_row_line` along with the row's own `(new, learn, review)` and `due`.

The hints row is `hint_line` with `j/k move`, `space review`, `l/h open/close`, `q quit`, each key drawn as a keycap.

## Key excerpt(s)

The all-or-nothing rule truncation trade in `picker_row_line` — name is elastic, counts are fixed, and below a minimum width the counts vanish entirely rather than clip:

```rust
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
```

`count_cols`'s dim-at-zero rule — the only place a finished subtree's queue numbers get their receded styling:

```rust
fn count_cols(counts: (u32, u32, u32), theme: &Theme) -> [Span<'static>; 3] {
    let col =
        |n: u32, hot: Style| Span::styled(format!("{n:>5}"), if n == 0 { theme.dim } else { hot });
    [
        col(counts.0, theme.queue_new),
        col(counts.1, theme.queue_learn),
        col(counts.2, theme.queue_review),
    ]
}
```

## Callers / callees

Called only from [UI dispatch](/walkthrough/ui/index)'s `draw()` when `app.screen` is `Screen::Picker`. Reads `App::screen`'s `DeckTree`/`selected` fields and `App::theme()` from [App state](/walkthrough/app/state); `DeckRow`'s shape comes from [Deck tree](/walkthrough/app/deck-tree). Builds every row through the width/clamp helpers and the `column`/`paint`/`label`/`label_fit`/`split_row`/`queue_chips`/`RAIL`/`hint_line` chrome on [Layout helpers](/walkthrough/ui/layout-helpers).

## Tests

All but one are in this file's own `#[cfg(test)] mod tests`, which builds an `App<FakeClient>` with [app/fake.rs](/walkthrough/app/fake)'s `picker_app`/`app_with` and reads the rendered buffer back through `buffer_text`/`buffer_row` from `src/ui/testsupport.rs`. The exception is noted below.

`picker_lists_deck_names` and `picker_summary_row_sums_the_collection` check the tree renders and that the summary totals the whole collection rather than one root's numbers. `picker_rows_show_the_queue_split_in_columns` and `picker_marks_the_selected_row_with_a_rail` pin the count-column geometry and the rail-glyph selection cue (a regression guard: reverse-video alone was invisible on some terminals). `the_selected_row_gets_the_selected_tint_and_the_others_the_panel_tint` pins the tint half of that cue: the selected row's background is `theme.selected`, an unselected deck row's is the panel's `theme.surface`, and the two differ. `picker_lines_never_exceed_their_width` and `narrow_deck_row_keeps_the_name_over_the_counts` cover the narrow-width degradation path, and `cjk_deck_name_cannot_clip_the_counts` pins the CJK-width guard specifically on a deck name. `a_narrow_deck_panel_keeps_its_title_and_drops_the_count` covers the `split_row` guard on the panel's title row; it renders the picker but its claim is about the shared chrome, so it lives in `src/ui/chrome.rs`'s test module.

## See also

- [App state](/architecture/app-state)
