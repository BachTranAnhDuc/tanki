# `src/app/deck_tree.rs`

Rebuilds AnkiConnect's flat, `::`-separated deck-name list into a
nested tree with per-node due counts, and flattens it back into the
rows the picker draws.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct DeckNode { leaf, path, due, new, learn, review, children, expanded }` | one deck in the tree, `due`/`new`/`learn`/`review` already aggregated over subdecks |
| `pub struct DeckTree { roots: Vec<DeckNode> }` (fields private) | the whole tree |
| `pub struct DeckRow { path, leaf, depth, due, new, learn, review, has_children, expanded }` | one flattened, currently-visible row for the picker |
| `pub fn DeckTree::build(stats: &[DeckStat]) -> DeckTree` | builds the tree from a flat stat list, synthesizing missing ancestors, pruning empty branches |
| `pub fn DeckTree::is_empty(&self) -> bool` | true when nothing survived pruning |
| `pub fn DeckTree::root_paths(&self) -> Vec<String>` | qualified names of retained top-level decks, in display order |
| `pub fn DeckTree::visible_rows(&self) -> Vec<DeckRow>` | pre-order flatten, descending only into expanded nodes |
| `pub fn DeckTree::set_expanded(&mut self, path: &str, expanded: bool) -> bool` | sets a node's expand flag; `true` only if it actually changed |
| `pub fn DeckTree::has_children(&self, path: &str) -> bool` | whether a path has any child deck |
| `pub fn DeckTree::expanded_paths(&self) -> Vec<String>` | every currently-expanded node's path, for restoring shape later |
| `pub fn parent_path(path: &str) -> Option<&str>` | strips the last `::segment`; `None` for a single segment |

## Internal walkthrough

`DeckNode` and `DeckRow` look similar but serve different jobs: `DeckNode`
is the tree's own storage (owns `children: Vec<DeckNode>` and an
`expanded` flag that persists across rebuilds via `expanded_paths`),
while `DeckRow` is a disposable, already-flattened view the picker can
draw and re-anchor selection against without walking the tree. The doc
comment on `DeckNode` explains a subtlety worth internalizing before
touching any of this: `due`/`new`/`learn`/`review` are AnkiConnect's
own aggregates over subdecks, so a parent row's counts are already
meaningful on their own — the tree does not need to sum children itself
anywhere except when computing the "All due" synthetic row (that sum
lives in `state/picker.rs` and `ui/picker.rs`, not here).

`DeckTree::build` is the entry point, and it's a three-pass pipeline:
`insert` walks each `DeckStat`'s `::`-separated name into the tree,
creating any missing intermediate node along the way (`insert`'s loop
tracks a byte `cursor` into the original `name` so it can slice out
each ancestor's own qualified path without reallocating); `prune`
then removes every branch with nothing due, keeping a node only if it
or a descendant survives; `sort_level` recursively sorts each level of
siblings by `String::cmp`, relying on the collection's numeric name
prefixes (`"01 - THE BODY"`) to produce the intended display order for
free.

`visible_rows` is the render path: `push_rows` does a pre-order walk,
but only recurses into a node's children when that node's `expanded`
flag is set — this is what makes a collapsed tree cheap to draw
regardless of how many decks exist underneath.

`set_expanded`, `has_children`, and the two `find`/`find_mut` helpers
all locate a node by its full qualified path rather than by index,
because indices shift every time a sibling's expansion state adds or
removes rows above them. `find`/`find_mut` share one search strategy
via `is_ancestor`: a node is worth descending into only if the target
path continues *below* it with a `::` boundary, not merely as a string
prefix (so `"Word Skills 2"` is never mistaken for a descendant of
`"Word Skills"`).

`expanded_paths` exists for exactly one caller: `App::return_to_picker`
restores a rebuilt tree to the same shape after grading changes the
due counts, so a reviewer working through a hundred-deck hierarchy
doesn't get dropped back to a fully collapsed root every time they
back out of a card.

## Key excerpts

`insert`'s cursor arithmetic is the one place in the file doing
non-obvious bookkeeping — it derives each ancestor's own qualified
path from byte offsets into the original name instead of rejoining
segments:

```rust
fn insert(roots: &mut Vec<DeckNode>, name: &str, stat: &DeckStat) {
    let mut level = roots;
    let mut cursor = 0usize;
    let mut segments = name.split("::").peekable();
    while let Some(segment) = segments.next() {
        let end = cursor + segment.len();
        let path = &name[..end];
        cursor = end + "::".len();
```

`prune`'s retention rule is a one-liner but easy to get backwards —
note it recurses into children *before* deciding whether to keep the
node, so a due-less ancestor of a due descendant is never dropped:

```rust
fn prune(nodes: &mut Vec<DeckNode>) {
    nodes.retain_mut(|node| {
        prune(&mut node.children);
        node.due > 0 || !node.children.is_empty()
    });
}
```

## Callers / callees

[App state](/walkthrough/app/state) is the only caller: `App::start`,
`App::handle_picker`, and `App::return_to_picker` build and query the
tree, and `Screen::Picker` stores a `DeckTree` directly. It depends
only on `DeckStat` from [Anki types](/walkthrough/anki/types).

## Tests

The `#[cfg(test)]` module builds one shared fixture tree (a mix of an
empty deck, a fully-empty subtree, an aggregate root, a due-less
ancestor, and a missing intermediate segment) and pins: pruning removes
decks with nothing due (`prunes_decks_with_nothing_due`); a due-less
ancestor of a due descendant survives
(`keeps_ancestor_of_a_due_descendant`); a missing intermediate segment
is synthesized with a zero split
(`synthesizes_missing_intermediate_segment`,
`synthesized_ancestor_has_a_zero_split`); siblings sort lexicographically
(`sorts_siblings_lexicographically`); root order and emptiness
(`root_paths_are_in_display_order`); collapsed vs. expanded row
flattening, including a two-level expansion
(`collapsed_view_shows_only_roots`,
`expanding_inserts_exactly_that_nodes_children`); `set_expanded` only
reports real changes (`set_expanded_reports_only_real_changes`);
`has_children` on known, leaf, and unknown paths
(`has_children_is_false_for_unknown_paths`); `parent_path`'s segment
stripping (`parent_path_strips_one_segment`); and that rows carry the
new/learn/review split independent of the aggregate `due` total
(`rows_carry_the_queue_split`).

## See also

[App state](/architecture/app-state)
