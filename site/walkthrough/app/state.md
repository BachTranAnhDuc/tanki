# `src/app/state/mod.rs` — data model, dispatch, picker & navigation

The state machine at the center of tanki: `App<C>` owns every piece of
session state and dispatches `Action`s to it. This page covers
`src/app/state/mod.rs` — the struct/enum shapes, the lifecycle
methods, and `handle`'s dispatch — and, because it is the same flow,
the picker/navigation methods that live one module over in
`src/app/state/picker.rs`. The review-in-progress methods
(`enter_front`, `reveal`, `grade`, type-answer key handling) are
covered separately in
[Review actions](/walkthrough/app/review-actions), which is
`src/app/state/review.rs` and `src/app/state/typing.rs`.

## Public surface

| Item | Purpose |
|---|---|
| `pub enum Side { Front, Back }` | which face of the current card is showing |
| `pub struct TypeAnswerState { field, expected, input, comparison, unsupported }` | per-card type-in-the-answer state; `matched()` says whether what was typed is right, `None` when nothing was |
| `pub enum Screen { Picker { tree, selected }, Review { card, side, front, back, type_answer }, Done { reviewed, elapsed, grades }, Error { message } }` | the four top-level UI states |
| `pub struct App<C: AnkiClient> { .. }` | the whole application; most fields private, several `pub` (see below) |
| `pub fn App::new(client: C, config: Config, media_dir: PathBuf) -> Result<App<C>>` | constructs the app, builds the theme, highlighter and class map from config |
| `pub fn App::should_quit(&self) -> bool` | whether the event loop should exit |
| `pub fn App::theme(&self) -> &Theme` | accessor for the resolved theme |
| `pub fn App::on_key(&mut self, key: KeyEvent) -> Result<()>` | everything a key press can do: ctrl-c quits, `type_key` takes it while an answer is typed, and otherwise the loaded keymap decides |
| `pub fn App::start(&mut self) -> Result<()>` | fetches deck stats, lands on `Picker` or `Done` |
| `pub fn App::handle(&mut self, action: Action) -> Result<()>` | top-level action dispatch, screen-independent quit handling |
| `pub fn App::elapsed(&self) -> String` | `m:ss` elapsed since session start |
| `pub fn format_elapsed(secs: u64) -> String` | free function backing `elapsed()`, `m:ss` with no hour field |

`App<C>`'s `pub` fields: `screen`, `reviewed`, `session_total`,
`queue_new`, `queue_learn`, `queue_review`, `started`, `grades`,
`scroll`, `half_page`, `follow_input`, `image`, `picker`. Private fields relevant to
this page: `last_ease: Option<u8>` and
`saved_picker: Option<(Vec<String>, usize)>` (see below). Those
private fields are private to the whole `state` module, not to
`mod.rs`: the handler files are *child* modules, so they can reach
them while nothing under `app/` can.

`done_screen` is a plain private `fn` in `mod.rs`. The picker and
navigation methods documented here — `handle_picker`,
`return_to_picker`, `advance_deck_or_finish` and the free function
`row_at` — are in `src/app/state/picker.rs`, and `leave_card` is in
`src/app/state/review.rs`. All four methods are `pub(super)`: visible
inside `app::state` so `handle` can dispatch into them, and invisible
outside it.

## Internal walkthrough

`Side` is the smallest piece: two variants, no methods, just a tag on
`Screen::Review` for which face is rendered. `row_at` is a small free
function at the top of `state/picker.rs` — it isn't part of the public
surface, but it encodes a convention worth knowing before reading
anything else in the picker: picker rows are the tree's
`visible_rows()` offset by one, because index 0 is a synthetic
"All due" entry belonging to no deck. Every picker method that touches
`selected` goes through this offset.

`TypeAnswerState` is per-card, created fresh by `build_type_answer`
(covered on the [Review actions](/walkthrough/app/review-actions) page)
whenever a card's HTML carries a `[[type:Field]]` token.
`unsupported: Some(note)` covers two cases that fall back to a plain
reveal instead of an input box: a cloze type-in whose ordinal can't be
resolved, and a token naming a field the note doesn't have.

`Screen` is the four-state top-level machine: `Picker` (owns a
`DeckTree` and the selected row), `Review` (the active card plus both
rendered sides — `back` is `None` until revealed — plus optional type
state), `Done` (session summary), `Error` (a message, reachable from
any fallible action). The `#[allow(clippy::large_enum_variant)]` above
it is a deliberate tradeoff recorded in a comment: `Review`'s payload
is legitimately larger than the other variants, and that's accepted as
the fixed shape rather than boxed, since other code already binds to
it directly. `Screen` implements `Debug` by hand rather than deriving
it — a derived impl would print the entire card HTML and both rendered
sides on every log line; the hand-written impl prints just enough to
identify which screen and which card.

`App<C>`'s field list is generic over `C: AnkiClient`, so the same
struct backs both `HttpAnkiClient` in production and `FakeClient`
(covered on the [Fake client](/walkthrough/app/fake) page) in tests.
Two fields carry doc comments worth repeating because they encode
non-obvious invariants:

- **`last_ease: Option<u8>`** — the ease of the last grade *this
  session* recorded, so `Action::Undo` can take exactly that grade back
  out of the `grades` tally. It's `None` once there's nothing of ours
  left to undo. This matters because `guiUndo` reaches into Anki's
  entire undo history, not just this session — a stray `u` could
  legitimately undo something tanki never counted, and blindly
  decrementing a tally slot then would report a session shorter than
  it really was. See [Review actions](/walkthrough/app/review-actions)
  for where it's set and consumed.
- **`saved_picker: Option<(Vec<String>, usize)>`** — the picker tree's
  expanded-paths shape plus the selected row index, captured the
  moment a deck is chosen (`Action::Reveal` in `handle_picker`).
  `return_to_picker` refetches due counts and rebuilds the tree from
  scratch (grading changes the counts), and without this a reviewer
  working a hundred-deck hierarchy would land back on a fully collapsed
  root every time they back out of a card with `esc`.

`App::new` (and `App::with_omarchy`, which `run` uses to give `theme = "omarchy"`
an Omarchy directory to follow; `new` gives it none, so it is `catppuccin`) is
the one fallible constructor path: it builds the
`Theme` first with `ThemeSource::new(&config.theme, truecolor, ..)?`,
then the `Highlighter` and `ClassMap` from that theme and
the config up front, so a misspelled `theme` name or a mistyped
`[styles.*]` colour in the user's TOML fails loudly at startup instead
of silently doing nothing on every card drawn afterward. `screen` is
initialized to a dummy `Screen::Done` — the comment `// replaced by
start()` marks it as a placeholder never meant to be observed; `start()`
must always run before the first draw.

`start()` fetches `deck_stats()`, builds a `DeckTree`, and — this is
the one branch worth remembering — routes straight to `done_screen()`
if the tree comes back empty, because an empty picker has no row for
any action to act on; there's no valid intermediate state to sit in.

`handle()` is the single entry point every keypress funnels through.
It intercepts `Action::Quit` unconditionally before it ever reaches a
screen-specific handler — quitting must work from anywhere, including
mid-render-error. Otherwise it matches on `self.screen` by reference
and routes to `handle_picker`/`handle_review`, or — for `Done`/`Error`
— handles `Back`, `Replay`, and `Reveal` inline. The `Replay` arm
(`r`) has the longest comment in the method because it does something
non-obvious: it tears down the *abandoned* session exactly as `esc`
does (`leave_card()`), but then also resets `reviewed`, `grades`,
`last_ease`, and `started` — because a new session's summary must not
carry over the old one's numbers or its clock — and explicitly clears
`saved_picker`, since that saved shape belonged to the session being
discarded.

`handle_picker` is scoped carefully around a borrow-checker constraint
called out in its own leading comment: it resolves the tree
mutation/selection first, inside a block that borrows `self.screen`,
and only *after* that block ends does it call
`advance_deck_or_finish`, which needs all of `self`. Within that block,
`Action::Expand`/`Collapse` mutate the tree in place;
`Action::Collapse` on an already-collapsed (or leaf) row steps up to
its *parent* instead of no-op'ing, re-anchoring selection by re-finding
the parent's path rather than trusting the old index, since collapsing
shifts every row below it. `Action::Reveal` is where a deck (or the
synthetic "All due" row) is actually chosen: it saves the current tree
shape into `saved_picker`, sums due/new/learn/review either from the
one selected row or across all root rows for "All due", and builds the
`deck_queue` — a real deck resolves to a single qualified path (Anki's
`guiDeckReview` already recurses into subdecks), while "All due"
queues every root path individually.

`leave_card()` is the shared teardown both `esc` and `r` route through:
drop the image and its label, clear scroll and the
remaining deck queue, and best-effort ask Anki to leave its own
reviewer (`gui_deck_browser`) — a failure there is swallowed, since it
must never trap the reviewer on the current card just because that one
call failed.

`return_to_picker()` is `leave_card()` plus a rebuild: refetch stats,
build a fresh tree (routing to `done_screen()` if now empty), then
restore the saved expand-shape and selection via `saved_picker.take()`,
clamping the restored index to the new tree's row count in case decks
disappeared.

`advance_deck_or_finish()` pops decks off the queue one at a time,
starting review on each and waiting for its first card; if a deck
comes back with no card (e.g., all its due cards are already
daily-limit-capped), it just moves to the next queued deck rather than
stopping. Exhausting the queue routes to `done_screen()`.

`done_screen()` is a single construction site, called from three
places (`start`, `advance_deck_or_finish`, `return_to_picker`) — it
exists purely so every path into `Screen::Done` builds the same
three-field summary consistently rather than duplicating the
`reviewed`/`elapsed()`/`grades` triple at each call site.

`elapsed()` is a thin wrapper: `format_elapsed(self.started.elapsed().as_secs())`.
`format_elapsed` itself is deliberately simple — `m:ss`, no hour field
— because sessions run minutes, not hours.

## Key excerpts

`Action::Replay`'s handling in `handle()` is the one branch on this
page with real consequences beyond its own screen — it's worth reading
in full rather than summarized:

```rust
Action::Replay => {
    self.leave_card();
    self.reviewed = 0;
    self.grades = [0; 4];
    self.last_ease = None;
    self.started = std::time::Instant::now();
    self.saved_picker = None;
    self.start()?
}
```

`Action::Collapse`'s step-up-to-parent behavior in `handle_picker`
re-anchors by path, not index, because expansion state shifts every
row below the point of collapse:

```rust
Action::Collapse => {
    if let Some(row) = row_at(&rows, *selected) {
        if row.expanded {
            tree.set_expanded(&row.path, false);
        } else if let Some(parent) = parent_path(&row.path) {
            let parent = parent.to_string();
            if let Some(i) =
                tree.visible_rows().iter().position(|r| r.path == parent)
            {
                *selected = i + 1;
            }
        }
    }
    None
}
```

## Callers / callees

[`run.rs`](/walkthrough/run) constructs `App<HttpAnkiClient>`, calls
`start()` once, and feeds every key to `on_key` in its event loop. [`src/ui/`](/walkthrough/ui/index) reads
`app.screen`, `theme()`, and the `pub` counters to draw. The two files
this page covers call into [Deck tree](/walkthrough/app/deck-tree) for
`DeckTree`/`DeckRow`/`parent_path`, [`Config`](/walkthrough/config) for
`Action`/keymap lookups, and hands off to
[Review actions](/walkthrough/app/review-actions)'s `enter_front` at
the point a card is loaded.

## Tests

Each file under `src/app/state/` carries its own `#[cfg(test)]`
module, and each test lives beside the code whose behaviour it
asserts, which is not always the code this page describes. Most of
this page's tests are in `state/mod.rs` (the `start`/`elapsed`/
`done_screen` ones) and `state/picker.rs` (everything about the tree,
navigation and the queue snapshot, including
`retry_drops_the_abandoned_session_tree_shape`, which is a claim about
the rebuilt tree). Four are in `state/review.rs`, because what they
drive is a card: `selecting_a_deck_enters_review_front` and the three
`Replay`/retry tests, which go through `leave_card`. All of them build
`App<FakeClient>` via `app_with`/`app_with_decks` from
[app/fake.rs](/walkthrough/app/fake). Tests relevant to this
page's methods pin: `start()` lands on the picker with an "All due" row
plus top-level decks, or on `Done` when nothing is due
(`start_lands_on_picker_with_all_due_and_top_level_rows`,
`start_with_no_due_decks_goes_to_done`); nested decks stay hidden until
expanded, and collapsing a leaf steps up to its parent
(`nested_decks_are_hidden_until_expanded`,
`collapse_on_a_leaf_steps_up_to_its_parent`); selecting a nested deck
reviews exactly that subtree
(`selecting_a_nested_deck_reviews_exactly_that_path`); picker
navigation and deck selection
(`down_arrow_and_j_move_the_picker_selection`,
`selecting_a_deck_enters_review_front`); `esc` from review or from
`Done` returns to the picker, and leaves Anki's own reviewer
(`back_from_review_returns_to_the_picker_and_leaves_ankis_reviewer`,
`back_from_done_returns_to_the_picker`,
`back_with_nothing_left_due_lands_on_done`); `session_total`/queue
split capture from the selected row versus the "All due" sum, and that
it survives a round trip to the picker
(`session_total_is_captured_from_the_selected_row`,
`all_due_sums_the_session_total_and_queue_split`,
`session_total_survives_a_trip_back_to_the_picker`); `elapsed`/`format_elapsed`
formatting and `done_screen`'s summary
(`elapsed_formats_as_minutes_and_padded_seconds`,
`done_screen_carries_the_session_summary`); and `r` on the error screen
restarting cleanly, tearing down the abandoned card, and resetting the
session clock and tree shape
(`replay_on_the_error_screen_restarts`,
`replay_tears_down_the_abandoned_card`,
`retry_resets_the_session_clock_and_counters`,
`retry_drops_the_abandoned_session_tree_shape`). Construction itself has
one: `a_misspelled_theme_aborts_startup_and_names_the_valid_ones` builds
an `App` with `theme = "solarised"` and checks `App::new` fails with an
error naming the bad value, `catppuccin` and `omarchy`.
`switching_omarchy_themes_retints_the_theme_highlighter_and_classes_together`
points `with_omarchy` at a throwaway Omarchy directory, switches its theme,
and checks `refresh_theme` swaps the theme and class map once; `a_theme_named_in_the_config_ignores_omarchy_switches` checks a pinned
theme never moves. `refresh_theme`, called every turn of the run loop,
rebuilds the `Highlighter` and `ClassMap` because both are built from the
theme, then calls `recolour_card` (in `state/review.rs`) so the card on screen
changes with them.

## See also

[App state](/architecture/app-state), [Review session](/flows/review-session)
