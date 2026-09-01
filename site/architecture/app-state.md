# App state

`src/app/state.rs` defines `Screen`, the enum the whole UI is drawn
from, and `App<C: AnkiClient>`, which owns it plus session bookkeeping
(`reviewed`, `grades`, `started`, `last_ease`, …).

```mermaid
stateDiagram-v2
    [*] --> Picker
    Picker --> Review: space (start review)
    Review --> Review: reveal (space/enter) — Side#58;#58;Front → Back<br/>grade (1-4) — next card<br/>suspend (s) — next card, no grade recorded<br/>undo (u) — rolls back last grade's tally
    Review --> Done: grade/suspend exhausts the queue
    Review --> Picker: back (esc) — saved_picker restored
    Picker --> Picker: expand/collapse (l/h) — tree shape only
    Done --> Picker: back (esc)
    Picker --> [*]: quit (q)
    Picker --> Error: AnkiConnect call fails
    Review --> Error: AnkiConnect call fails
    Error --> Picker: back (esc) or retry (r)
    Error --> [*]: quit (q)
```

`Screen` (from `src/app/state.rs`):

```rust
pub enum Screen {
    Picker { tree: DeckTree, selected: usize },
    Review {
        card: CurrentCard,
        side: Side,
        front: RenderedSide,
        back: Option<RenderedSide>,
        type_answer: Option<TypeAnswerState>,
    },
    Done { reviewed: u32, elapsed: String, grades: [u32; 4] },
    Error { message: String },
}
```

Notes, from the struct's own doc comments:

- `App::last_ease: Option<u8>` remembers only the ease *this session*
  recorded last, so `u` (undo) can decrement `App::grades` without
  double-counting. `guiUndo` reaches Anki's whole history, so a stray
  undo with nothing of ours left to roll back is a no-op on the tally.
- `App::saved_picker: Option<(Vec<String>, usize)>` is the picker's
  expanded-path list and selected row, restored on `esc` from Review —
  the picker's shape survives a review session, it isn't rebuilt from
  scratch.
- `App::session_total` / `queue_new` / `queue_learn` / `queue_review`
  are a snapshot from the `DeckStat` rows fetched when the session
  started (see [Anki client](/architecture/anki-client)) — they do not
  tick down as cards are graded.
- Retry from the `Error` screen tears down state the same way `Back`
  does (current card and the session's counts/clock are dropped),
  landing on the picker rather than resuming — an error raised
  mid-review is not resumable.

See [Review session](/flows/review-session) for the AnkiConnect calls
behind each transition.

## Files in this module

Per-file detail: [app/state.rs — data model & dispatch](/walkthrough/app/state),
[app/state.rs — review actions](/walkthrough/app/review-actions),
[app/deck_tree.rs](/walkthrough/app/deck-tree),
[app/fake.rs](/walkthrough/app/fake).
