# `main.rs` + `lib.rs`

The process entry point and the crate's top-level module list — the
smallest files in the tree, but the only place that turns a `Result`
into a process exit code and the only place that says what modules
exist at all.

## Public surface

`main.rs` exposes nothing (`fn main()` is a binary entry point, not a
library item). `lib.rs`'s entire content is its module declarations:

| Item | Signature | Purpose |
|---|---|---|
| `mod anki` | `pub mod anki;` | AnkiConnect client trait + HTTP implementation |
| `mod app` | `pub mod app;` | `App<C>` state machine and its data model |
| `mod config` | `pub mod config;` | `Config`, `Keymap`, `Action` |
| `mod error` | `pub mod error;` | crate-wide `Error` enum and `Result<T>` alias |
| `mod media` | `pub mod media;` | image/audio resolution against Anki's media dir |
| `mod render` | `pub mod render;` | card HTML → terminal text/styles |
| `mod run` | `pub mod run;` | preflight, terminal setup, event loop |
| `mod ui` | `pub mod ui;` | `draw()` and the ratatui widget layout |

## Internal walkthrough

`main.rs` is one function, one branch:

```rust
fn main() {
    if let Err(e) = tanki::run::run() {
        std::process::exit(match e {
            tanki::error::Error::Unreachable(_) => 2,
            _ => 1,
        });
    }
}
```

All real work — reading config, talking to AnkiConnect, running the
terminal UI — lives in [`run::run`](/walkthrough/run) and returns a
`tanki::error::Result<()>`. `main` only decides the process exit code
when that call fails. It special-cases `Error::Unreachable` (AnkiConnect
couldn't be reached at all) to exit code `2`, and maps every other
variant — `AnkiConnect`, `BadResponse`, `Io`, `Config`, `Media` — to
exit code `1`. This distinction lets a wrapping script (or a human)
tell "Anki isn't running" apart from "something else went wrong"
without parsing stderr text. `run::run` itself is responsible for
printing the human-readable message via `eprintln!` before returning
the error — `main` never touches stdout/stderr.

`lib.rs` has no logic at all: it's eight `pub mod` declarations, one
per top-level directory under `src/`. Every other walkthrough page is
filed under one of these eight modules. The list is a flat re-export
surface, not a facade — code elsewhere in the crate reaches into
`crate::app::state::App` etc. directly rather than through re-exports
at the crate root.

## Key excerpts

```rust
fn main() {
    if let Err(e) = tanki::run::run() {
        std::process::exit(match e {
            tanki::error::Error::Unreachable(_) => 2,
            _ => 1,
        });
    }
}
```

This is the entire file. The only non-obvious part is the exit-code
split, which is why it's called out here rather than left implicit.

## Callers / callees

`main` is the OS-invoked entry point — nothing in the crate calls it.
It calls into [`run::run`](/walkthrough/run), which owns config
loading, AnkiConnect preflight, terminal setup, and the event loop.

## Tests

Neither file has a `#[cfg(test)]` module. `main.rs`'s exit-code mapping
has no direct unit test; the flow it participates in is documented at
[Error & retry](/flows/error-retry), and `run::preflight`'s own error
paths are covered by [run.rs's tests](/walkthrough/run).

## See also

- [Architecture overview](/architecture/overview)
- [Error & retry](/flows/error-retry) — main's exit code mapping is part of this flow
