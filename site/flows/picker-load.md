# Flow: loading the picker

From `App::start` — or a `return_to_picker` on the way out of a session
— to a drawn deck tree, or straight to `Screen::Done` when nothing is
due anywhere.

## Preconditions

`run::preflight` has already confirmed AnkiConnect is reachable and at
least version 6, and `media_dir` is in hand; see
[Startup](/flows/startup). `App::new` has run, which means `[styles]`
parsed, so the only thing left before a picker can be drawn is asking
Anki what is due.

The `App` at this point holds a placeholder `Screen::Done` from
`App::new` — the comment in `src/app/state/mod.rs` calls it "replaced by
start()". Nothing draws it, because `event_loop` calls `app.start()`
before its first `terminal.draw`.

## Sequence

```mermaid
flowchart TD
    entry["App#58;#58;start() — or return_to_picker()"] --> ds["AnkiClient#58;#58;deck_stats()"]
    ds --> names["deckNamesAndIds → map of qualified name to deck id"]
    names --> stats["getDeckStats with every qualified name<br/>→ map of deck id to DeckStat"]
    stats --> cross["cross by DeckStat#58;#58;deck_id#58; overwrite each<br/>stat's short name with its qualified path"]
    cross --> build["DeckTree#58;#58;build#58; insert per #58;#58; segment,<br/>prune nothing-due branches, sort siblings"]
    build --> empty{"tree empty?"}
    empty -->|yes| done["done_screen() → Screen#58;#58;Done"]
    empty -->|no| screen["Screen#58;#58;Picker with tree and selected"]
    screen --> rows["DeckTree#58;#58;visible_rows() — pre-order,<br/>descending only into expanded nodes"]
    rows --> draw["draw_picker#58; wordmark and count chips, DECKS panel,<br/>column header, All due row, one row per DeckRow, hint row"]
```

## Step by step

| Step | Trigger | AnkiConnect call | App mutation | Drawn |
|---|---|---|---|---|
| Ask for the deck names | `App::start`, or `return_to_picker` after `leave_card` | `deckNamesAndIds` | none — `deck_stats` in `src/anki/client.rs` is a pure client method | nothing yet; the whole load happens between two `terminal.draw` calls |
| Ask for the counts | same call | `getDeckStats` with `{ "decks": every qualified name }` | none | — |
| Recover the qualified path | same call | — | each `DeckStat`'s `name` is overwritten with `qualified_by_id[stat.deck_id]` | — |
| Build the tree | `DeckTree::build(&stats)` | — | `insert` splits each `name` on `::` and walks the levels, creating any missing ancestor with zero counts and writing `due = stat.total()`, `new`, `learn`, `review` onto the final segment only | — |
| Prune and sort | inside `build` | — | `prune` retains a node when `due > 0 \|\| !children.is_empty()`, children first; `sort_level` orders siblings by `leaf` with plain `String::cmp` | — |
| Short-circuit or install | `App::start` | — | `tree.is_empty()` → `screen = self.done_screen()`; otherwise `screen = Screen::Picker { tree, selected: 0 }` | either the session summary or the picker |
| Flatten | `draw_picker`, every redraw | — | none — `ui` reads `App` and never mutates it | `visible_rows()` in pre-order, descending only into `expanded` nodes, so a fresh tree shows roots alone |
| Collection summary | `picker_summary_line` | — | none | the `T A N K I` wordmark and `PICK A DECK` on the left, `NEW N` `LRN N` `DUE N` chips right-aligned via `split_row` (dropped whole when they can't fit) — summed over the rows with `depth == 0`, and since a pruned branch had nothing to contribute that sum is the whole collection |
| Deck panel | `paint` with `theme.surface`, then `split_row` | — | none | a borderless tinted panel inside the centred 88-cell column; after a padding row, the title row `D E C K S` with `1 deck` or `N decks` right-aligned, where `N` is `rows.len()` — the *visible* rows, so it changes as subtrees open; the count is dropped when both cannot fit |
| Column header | `picker_header_line` | — | none | `  new  lrn  due`, right-aligned on the same geometry the rows use; blank below `RAIL_W + COUNTS_W + TICK_W` cells, where the rows print no columns either |
| `All due` row | `draw_picker` | — | none | list item 0: the label `All due`, the three root-summed columns, then a blank line — one item, two lines, so `selected` still maps straight onto the item index |
| Deck rows | `deck_row_line` per `DeckRow` | — | none | two cells of indent per `depth`, then `·` for a leaf, `▾` when `expanded`, `▸` when it has children and is closed; the leaf name goes bold when selected |
| Count columns | `count_cols` inside `picker_row_line` | — | none | `new`, `learn`, `review` each formatted `{n:>5}` and coloured by queue, dimmed when zero; then a four-cell tick column carrying `✓` when the row's `due` is `0` |
| Selection | `ListState::select(Some(selected))` | — | none | the selected row gets an accent `▎` rail, a `theme.selected` tint across the line and a bold name; `ListState` exists for the scrolling it owns on a large collection, not for the highlight |
| Hints | `hint_line` | — | none | keycaps for `j/k move`, `space review`, `l/h open/close`, `q quit`; a hint that doesn't fit is dropped whole |

### Why two round-trips

`getDeckStats` reports each deck's own short name — `Good Posture`, not
`Anatomy::Good Posture`. Both consumers need the qualified path:
`guiDeckReview` is called with it verbatim, and `DeckTree::insert`
rebuilds the hierarchy by splitting on `::`, so a short name would land
every subdeck at the root. `deckNamesAndIds` returns exactly that
mapping, keyed the other way around, so `deck_stats` inverts it into
`qualified_by_id` and patches each `DeckStat` on the way out. One extra
call at picker-load time; nothing else in the process re-derives it.

### Why row 0 is not a deck

The picker's combined list is one synthetic `All due` entry plus
`visible_rows()`. That entry belongs to no `DeckNode`, so there is
nothing to look it up in — `row_at` in `src/app/state/picker.rs` does
`selected.checked_sub(1)` and its `None` *is* the `All due` case, which
is what makes both `draw_picker` and `handle_picker` reach for the root
sums instead of a row. Anything that indexes the tree by `selected`
without the offset is off by one on every deck.

### Navigation, which never calls Anki

`handle_picker` mutates the tree in place; no arm of it touches the
client:

- `ScrollDown` clamps to `rows.len()` — the last index of the combined
  list, one past the last `DeckRow` index because of the `All due` row.
  `ScrollUp` is a `saturating_sub(1)`.
- `Expand` sets `expanded` only when the row `has_children` and is not
  already open. Expanding appends rows *below* the selection, so
  `selected` still names the same deck and needs no re-anchoring.
- `Collapse` closes an open row. On a row that is already closed — or a
  leaf — it steps up to `parent_path(&row.path)` instead, re-finding the
  parent by path in a freshly flattened `visible_rows()`, because
  closing a subtree shifts every index below it.
- `DeckTree::set_expanded` returns `true` only when the flag actually
  changed, so a caller can skip a re-flatten.

## Error branches

| Step | Failure | Lands |
|---|---|---|
| `deckNamesAndIds` or `getDeckStats` from `App::start` | `Error::Unreachable`, `Error::AnkiConnect`, `Error::BadResponse` | `app.start()?` is the first line of `run::event_loop`, *before* the loop, so the `Err` propagates out of `event_loop` → `run` restores the terminal and returns it → `main` exits 2 for `Unreachable`, 1 otherwise. No `Screen::Error` is ever drawn, and nothing is printed: only `preflight` has an `eprintln!` |
| Either call from `return_to_picker` | same errors | `return_to_picker` is reached through `App::handle`, whose `Err` `event_loop` catches and converts into `Screen::Error` — see the [error funnel](/architecture/overview#error-funnel). The reviewer gets Anki's message and an `r` to retry |
| Either call from `Action::Replay` on `Done`/`Error` | same errors | that arm calls `self.start()?` too, but from inside `handle`, so it *does* reach `Screen::Error` — the same function fails two different ways depending on who called it |
| `gui_deck_browser` in `leave_card`, ahead of the refetch | any error | **swallowed** by the `let _ =`; the refresh proceeds |
| A `DeckStat` whose `deck_id` is not in `qualified_by_id` | — | no error: the `if let Some(qualified)` leaves the short name in place and that deck lands at the tree's root under its own leaf name |

## Edge cases

- **Nothing due anywhere.** `prune` drops every node, `tree.is_empty()`
  is true, and both `App::start` and `return_to_picker` install
  `done_screen()` instead. There is deliberately no empty picker: a
  picker with no rows has nothing for `space` to act on.
- **Returning from a session.** `handle_picker` stashed
  `(tree.expanded_paths(), selected)` into `saved_picker` on the way in.
  `return_to_picker` refetches — grading changed the counts — rebuilds
  the tree from scratch, then `take()`s that pair, replays
  `set_expanded(path, true)` for each saved path and clamps the saved
  index to the new `visible_rows().len()`. `expanded_paths` walks
  *every* node, including descendants hidden inside a collapsed
  ancestor, so a deep shape survives the round trip intact.
- **`Action::Replay` clears the saved shape.** `r` on `Done`/`Error`
  sets `saved_picker = None` before calling `start()`: the saved shape
  belongs to the session being abandoned, and the tree is rebuilt fully
  collapsed.
- **`collapse` at the top level.** A closed root, or a root that is a
  leaf, has no `parent_path`, so `h` does nothing rather than wrapping
  or clearing the selection.
- **A deck with subdecks but nothing due itself.** `prune` keeps it for
  its due descendants, and it draws with zero-dimmed columns and the
  `✓` in the tick column — a row that survived on its children's
  account. `space` on it still queues its own qualified path, and
  `guiDeckReview` recurses into the subtree from there.
- **A synthesized ancestor.** If a deck name has a `::` segment that is
  not itself a deck AnkiConnect reported, `insert` creates that node
  with zero counts. It behaves exactly like the previous case.
- **A very narrow terminal.** Below `RAIL_W + COUNTS_W + TICK_W` cells
  the count columns and the tick stand down entirely and the name takes
  the whole row, because a rail with neither a name nor a number says
  nothing. A name too long for its budget is cut and marked with `…`;
  the counts are never the thing truncated, since a clipped digit is a
  wrong number — see [Picker screen](/walkthrough/ui/picker).

## Source anchors

In call order:

1. `run::event_loop` in `src/run.rs` — `app.start()?` above the loop
2. `App::start` in `src/app/state/mod.rs`
3. `HttpAnkiClient::deck_stats` in `src/anki/client.rs` — the
   `deckNamesAndIds` / `getDeckStats` pair and the `qualified_by_id`
   cross-reference
4. `DeckStat` and `DeckStat::total` in `src/anki/types.rs`
5. `DeckTree::build`, `insert`, `prune`, `sort_level` in
   `src/app/deck_tree.rs`
6. `DeckTree::visible_rows` and `push_rows`, and the `DeckRow` fields
   they fill
7. `draw_picker`, `picker_summary_line`, `picker_header_line`,
   `picker_row_line`, `deck_row_line`, `count_cols` in
   `src/ui/picker.rs`
8. `row_at` and `handle_picker`'s navigation arms in
   `src/app/state/picker.rs`; `parent_path`, `set_expanded` and
   `expanded_paths` in `src/app/deck_tree.rs`
9. `App::return_to_picker` (`src/app/state/picker.rs`) and
   `leave_card` (`src/app/state/review.rs`) for the refresh path
