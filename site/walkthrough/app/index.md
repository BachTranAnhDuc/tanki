# `src/app/mod.rs`

Declares the `app` directory's module list and re-exports its public
surface; owns no logic of its own.

## Public surface

| Item | Purpose |
|---|---|
| `pub mod deck_tree;` | picker's expand/collapse tree over `DeckStat` rows |
| `pub mod state;` | `Screen`, `Side`, `TypeAnswerState`, `App<C>` — the state machine |
| `pub(crate) mod fake;` (`#[cfg(test)]`) | scripted `AnkiClient` test double, test-only |
| `pub use deck_tree::{parent_path, DeckNode, DeckRow, DeckTree};` | re-export |
| `pub use state::{App, Screen, Side, TypeAnswerState};` | re-export |

## Internal walkthrough

The whole file is nine lines:

```rust
//! Application state machine.
pub mod deck_tree;
pub mod state;

#[cfg(test)]
pub(crate) mod fake;

pub use deck_tree::{parent_path, DeckNode, DeckRow, DeckTree};
pub use state::{App, Screen, Side, TypeAnswerState};
```

The module doc comment states the directory's role: `app` is tanki's
state machine, not its rendering or networking. `deck_tree` and `state`
are the two real submodules — `deck_tree` builds the nested picker tree
from AnkiConnect's flat deck list, `state` is a directory of four files
(`mod.rs` plus the handler files `picker.rs`, `review.rs` and
`typing.rs`) that owns `App<C>` itself, the `Screen` enum it drives,
and every action handler. `fake` is gated `#[cfg(test)]` and
`pub(crate)` rather than `pub`: it's a test double for `AnkiClient`, so
it has no business being reachable — or even compiled — from a release
build or another crate.

The re-exports flatten both submodules' public types up to `crate::app::*`,
which is what callers outside this directory (`run.rs`, `ui/`) actually
import from. Nothing here decides *how* those types behave; it only
decides what's visible.

## Key excerpts

The file has no non-obvious logic — it is the excerpt above in full.

## Callers / callees

[`run.rs`](/walkthrough/run) constructs an `App<C>` and drives it
through the event loop; [`src/ui/`](/walkthrough/ui/index) reads
`app.screen` to draw. This module re-exports from
[App state](/walkthrough/app/state) — which is the directory
`src/app/state/`, not a single file — and
[Deck tree](/walkthrough/app/deck-tree). Because `fake` is
`pub(crate)`, the `#[cfg(test)]` modules anywhere in the crate can
reach it: the four under `src/app/state/`, six under `src/ui/`,
`src/ui/testsupport.rs`, and `src/run.rs`'s own — see
[Fake client](/walkthrough/app/fake).

## Tests

No tests of its own — it declares and re-exports, nothing to pin.

## See also

[App state](/architecture/app-state), [Event loop](/architecture/event-loop)
