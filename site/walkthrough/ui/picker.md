# `src/ui/picker.rs`

Its own file within the `ui` module (see [UI dispatch](/walkthrough/ui/index)): everything that draws `Screen::Picker` — the outlined list of decks with its queue-count columns, and the key hints under it — built on the primitives in [Layout helpers](/walkthrough/ui/layout-helpers).

```text
┌─ Decks ──────────────────────── new   lrn   due ─┐
│  All due                        892    42    45  │
│                                                  │
│  ▾ Coding Interview Patterns     29     6     ·  │
│    ▸ 00 - Interview Skills       11     ·     ·  │
│  ▸ JS Interview                   7     4     2  │
└─ 3 decks ────────────────────────────────────────┘
```

## Public surface

`draw_picker` is `pub(super)`, so `ui::draw`'s dispatcher can reach it and nothing outside `ui` can. Everything below it is private to this file, as are the constants `COLUMNS`, `COLUMN_W` and `MIN_NAME`.

| Signature | Purpose |
|---|---|
| `pub(super) fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect)` | draws the whole picker screen: the outlined list, then the hints |
| `fn shows_counts(width: u16) -> bool` | whether a list this wide has room for the counts beside the names |
| `fn count_cols(counts: (u32, u32, u32), theme: &Theme) -> [Span<'static>; 3]` | the three right-aligned `new`/`lrn`/`due` numbers, a dim `·` at zero |
| `fn picker_row_line(name: Vec<Span<'static>>, counts: (u32, u32, u32), selected: bool, width: u16, theme: &Theme) -> Line<'static>` | one row: name, then count columns |
| `fn row_name(text: &str, selected: bool, theme: &Theme) -> Span<'static>` | a row's own text, bold when selected |
| `fn deck_row_line(row: &DeckRow, selected: bool, width: u16, theme: &Theme) -> Line<'static>` | builds a `DeckRow`'s indent, marker and leaf name, then delegates to `picker_row_line` |

## Internal walkthrough

`draw_picker` starts by pattern-matching `&app.screen` for `Screen::Picker { tree, selected }` — a `let else { return }` guard rather than an `unwrap`, since `draw_picker` is only ever called from `draw()`'s already-matched arm but the field access still needs the pattern. It calls `tree.visible_rows()` (from [Deck tree](/walkthrough/app/deck-tree)) once and derives the "All due" row's totals by summing every *root*-depth row's `new`/`learn`/`review` — the comment notes this mirrors the arithmetic `App` itself uses for the same total, and that deeper rows are already folded into their root's aggregate, so summing only `depth == 0` rows avoids double-counting a deck and its children.

The screen is narrowed to the centred `column(area, COLUMN_MAX)` (88 cells) and starts at the top of the window. The outline is only as tall as the list: its two lines, "All due", the blank under it, and a row per deck. The hints follow a row below. A list longer than the window scrolls inside the outline, which then stops two rows short of the bottom to leave the hints on screen. The top edge carries `Decks` and the names of the three count columns, each over the end of its numbers; the bottom edge the number of rows, which changes as subtrees open.

The row list is a `ratatui::widgets::List` built from `ListItem`s, not styled via `ListState`'s built-in highlight: the selection is painted into the row itself as the `theme.selected` background over the whole line and a bold name, and `ListState` is kept only for the scrolling it provides on a collection too large to fit. Every span on the row goes through `theme.on_selected`, which keeps the counts readable on that background. The "All due" item is one two-line `ListItem` (its row plus a blank line) rather than two, so it stays visually separated from the deck list without consuming an index: `*selected == 0` is "All due", and `*selected == i + 1` is `rows[i]`.

`count_cols` right-aligns each count in `COLUMN_W` (6) cells. A zero is a dim `·`, so a queue with nothing in it recedes rather than competing with decks that still have cards due, and a deck that is finished needs no other mark.

`picker_row_line` takes a name that already carries its indent, marker and weight. The name is the elastic column: it is what gets truncated (with a trailing `…`) when space is short, never the counts, because a clipped count digit renders a wrong number while a shortened deck name is merely less informative. Below the width `shows_counts` asks for, the trade reverses: the counts stand down on every row, the column names leave the top edge with them, and the name gets the whole row.

`deck_row_line` builds the name for one `DeckRow`: two cells of indent per `depth`, an expand marker (`▾`/`▸` for expanded/collapsed parents, a blank for a leaf), and the leaf name.

## Key excerpt(s)

The truncation trade in `picker_row_line` — the name is elastic, the counts are fixed, and below a minimum width the counts vanish entirely rather than clip:

```rust
let budget = if shows_counts(width) {
    room.saturating_sub(counts_w)
} else {
    room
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

## Callers / callees

Called only from [UI dispatch](/walkthrough/ui/index)'s `draw()` when `app.screen` is `Screen::Picker`. Reads `App::screen`'s `DeckTree`/`selected` fields and `App::theme()` from [App state](/walkthrough/app/state); `DeckRow`'s shape comes from [Deck tree](/walkthrough/app/deck-tree).

## Tests

The screen itself is tested in `src/ui/look_tests.rs`: `the_deck_list_is_an_outline_only_as_tall_as_the_decks` compares the whole screen with the one written out in the test, `the_selected_deck_is_bold_on_the_themes_selection_colour` reads the selected row's cells, and `a_list_taller_than_the_screen_scrolls_inside_its_outline` keeps the outline, the selection and the hints on a short terminal. This file's own module tests the row builder where a whole screen would hide the arithmetic: `picker_lines_never_exceed_their_width` and `narrow_deck_row_keeps_the_name_over_the_counts` cover the narrow widths, and `cjk_deck_name_cannot_clip_the_counts` the CJK width guard.

## See also

- [App state](/architecture/app-state)
