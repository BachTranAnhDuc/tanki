# `src/anki/mod.rs`

Directory root for AnkiConnect integration: declares the `client` and
`types` submodules and re-exports the names the rest of the crate
actually imports, so callers write `crate::anki::AnkiClient` instead
of reaching into `crate::anki::client::AnkiClient`.

## Public surface

| Item | Purpose |
|---|---|
| `pub mod client;` | Declares `src/anki/client.rs` — the `AnkiClient` trait and its `HttpAnkiClient` implementation. |
| `pub mod types;` | Declares `src/anki/types.rs` — the AnkiConnect response types. |
| `pub use client::{AnkiClient, HttpAnkiClient};` | Re-export: the trait every AnkiConnect call goes through, plus its real HTTP implementation. |
| `pub use types::{CardInfo, CurrentCard, DeckStat, FieldValue};` | Re-export: the response shapes callers deserialize into. |

## Internal walkthrough

The whole file is four lines: two `pub mod` declarations and two
`pub use` lines. There's no logic here — its only job is to pick
which names inside `client.rs` and `types.rs` are part of the crate's
public shape versus internal detail. Notably absent from the
re-export list: `client::poll_current_card`, which stays private to
`client.rs` (it's an implementation detail of
`wait_for_current_card`, exposed only to that file's own test
module).

## Key excerpt(s)

The entire file — short enough to read directly rather than excerpt:

```rust
pub mod client;
pub mod types;

pub use client::{AnkiClient, HttpAnkiClient};
pub use types::{CardInfo, CurrentCard, DeckStat, FieldValue};
```

## Callers / callees

Everything that talks to Anki imports through this module rather
than its submodules directly — [`App::start`/`handle`](/walkthrough/app/state)
and [review actions](/walkthrough/app/review-actions) hold a generic
`C: AnkiClient`, and [`run::preflight`](/walkthrough/run) takes
`client: &C` the same way. It re-exports [`client.rs`](/walkthrough/anki/client)
and [`types.rs`](/walkthrough/anki/types), the two files that do the
real work.

## Tests

No tests in this file — there's no behavior to pin, only re-exports.

## See also

- [Anki client](/architecture/anki-client)
- [Overview](/architecture/overview)
