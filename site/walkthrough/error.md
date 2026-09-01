# `error.rs`

The crate-wide `Error` enum and `Result<T>` alias every other module
returns — kept as one small, flat file so every fallible boundary in
tanki (AnkiConnect HTTP, config parsing, media resolution, terminal
I/O) reports through the same type instead of each module inventing
its own.

## Public surface

| Item | Signature | Purpose |
|---|---|---|
| `Result` | `pub type Result<T> = std::result::Result<T, Error>;` | Crate-wide result alias |
| `Error` | `pub enum Error { AnkiConnect(String), Unreachable(String), BadResponse(String), Io(#[from] std::io::Error), Config(String), Media(String) }` | Every failure mode tanki surfaces to the user |

## Internal walkthrough

The whole file is eighteen lines of enum plus a `#[derive(Debug, Error)]`
from `thiserror`. Each variant carries a `String` (or, for `Io`, wraps
a real `std::io::Error`) and a `#[error("...")]` attribute that
`thiserror` expands into a `Display` impl — that's the entire
implementation; there's no manual `impl fmt::Display` or
`impl std::error::Error` anywhere in the crate.

The six variants map directly to where a failure was detected, not to
error *severity*:

- **`AnkiConnect(String)`** — AnkiConnect reached, but it returned an
  application-level error string (from
  [`anki::client`](/walkthrough/anki/client)'s response parsing).
- **`Unreachable(String)`** — the HTTP request to AnkiConnect itself
  failed (connection refused, timeout, DNS, etc.) — Anki likely isn't
  running. This is the one variant [`main`](/walkthrough/entry-point)
  special-cases to exit code `2`, because it's the one case a user can
  fix by starting Anki, distinct from every other variant's generic
  exit code `1`.
- **`BadResponse(String)`** — AnkiConnect responded, but the response
  didn't parse into the shape tanki expected (including
  [`run::preflight`](/walkthrough/run)'s version-too-old check, which
  constructs this variant directly rather than getting it from
  `anki::client`).
- **`Io(#[from] std::io::Error)`** — the only variant with a `#[from]`
  conversion, so any `std::io::Error` (terminal setup, reading
  `config.toml`, media files) converts to `Error::Io` via `?` without
  an explicit `.map_err`. This is why `Config::load` only wraps
  *parse* failures explicitly (`Error::Config(e.to_string())`) — the
  underlying read's I/O errors that aren't "file not found" fall
  through as plain `Error::Io` for free.
- **`Config(String)`** — a `config.toml` was found but failed to parse,
  or the home directory couldn't be resolved (see
  [`Config::load`](/walkthrough/config)).
- **`Media(String)`** — a referenced image/audio file couldn't be
  resolved or decoded (see [`media/`](/walkthrough/media/index)).

Every variant's message is a plain interpolated string, not a
structured payload — callers that need to branch on *which* failure
happened (as `main` does for `Unreachable`) match on the enum variant
itself, not on message text.

## Key excerpts

The whole enum, since nothing in it is separable without losing
context:

```rust
#[derive(Debug, Error)]
pub enum Error {
    #[error("AnkiConnect returned an error: {0}")]
    AnkiConnect(String),
    #[error("could not reach Anki at {0} (is Anki running with AnkiConnect?)")]
    Unreachable(String),
    #[error("unexpected AnkiConnect response: {0}")]
    BadResponse(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config error: {0}")]
    Config(String),
    #[error("media error: {0}")]
    Media(String),
}
```

## Callers / callees

Every fallible module returns `error::Result<T>`:
[`run.rs`](/walkthrough/run) (preflight, terminal I/O),
[`config.rs`](/walkthrough/config) (`Config::load`),
[`anki::client`](/walkthrough/anki/client) (HTTP calls), and
[`media/`](/walkthrough/media/index) (file resolution). `main`
([Entry point](/walkthrough/entry-point)) is the only place that
matches on the `Error` variant itself rather than just propagating or
displaying it.

## Tests

`error.rs`'s `#[cfg(test)]` module has one test,
`ankiconnect_error_display_mentions_message`, which constructs an
`Error::AnkiConnect` and asserts its `to_string()` contains the
original message — pinning that `thiserror`'s generated `Display`
actually interpolates the wrapped string rather than just naming the
variant.

## See also

- [Architecture overview](/architecture/overview)
- [Error & retry](/flows/error-retry)
