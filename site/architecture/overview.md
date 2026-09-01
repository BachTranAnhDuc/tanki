# Architecture overview

tanki is organized as one state-owning module (`app`) plus three
service modules it calls out to, driven by a thin entry point and
rendered by a fourth, read-only module:

```mermaid
graph TD
    main[main.rs] --> run[run::run]
    run -->|owns terminal + event loop| app[app::App]
    app -->|AnkiConnect HTTP| anki[anki::AnkiClient]
    app -->|card HTML → styled text| render[render::*]
    app -->|images / audio| media[media::*]
    run -->|every frame| ui[ui::draw]
    ui -->|reads| app
```

`src/lib.rs` declares the module list this diagram follows:

```rust
pub mod anki;
pub mod app;
pub mod config;
pub mod error;
pub mod media;
pub mod render;
pub mod run;
pub mod ui;
```

- **`run`** (`src/run.rs`) — process entry: AnkiConnect preflight,
  terminal setup/teardown, the event loop. See
  [Event loop](/architecture/event-loop).
- **`app`** (`src/app/`) — the `App<C: AnkiClient>` struct and the
  `Screen` state machine (`Picker`/`Review`/`Done`/`Error`). See
  [App state](/architecture/app-state).
- **`anki`** (`src/anki/`) — the `AnkiClient` trait and its HTTP
  implementation. See [Anki client](/architecture/anki-client).
- **`render`** (`src/render/`) — turns a card's HTML into styled
  `ratatui` text. See
  [Rendering pipeline](/architecture/rendering-pipeline).
- **`media`** (`src/media/`) — resolves image and audio files
  referenced from card HTML. See [Media](/architecture/media).
- **`ui`** (`src/ui/`) — the single `draw(frame, app)` function; reads
  `App` state, never mutates it.
- **`config`** (`src/config.rs`) — `Config`, `Keymap`, `Action`: loads
  `~/.config/tanki/config.toml` and maps key events to actions.
- **`error`** (`src/error.rs`) — the crate-wide `Error` enum
  (`thiserror`) and `Result<T>` alias.

`app` is the only module that depends on all three services
(`anki`, `render`, `media`); `render` and `media` do not depend on
`app`, `anki`, or each other, which keeps card HTML → styled text
and file resolution testable in isolation (see e.g.
`render::html::render_side`'s and `media::images::load_image`'s own
`#[cfg(test)]` modules).

## Files in this module

Per-file detail: [main.rs + lib.rs](/walkthrough/entry-point),
[config.rs](/walkthrough/config), [error.rs](/walkthrough/error),
[app/mod.rs](/walkthrough/app/index), [anki/mod.rs](/walkthrough/anki/index),
[render/mod.rs](/walkthrough/render/index),
[media/mod.rs](/walkthrough/media/index), [ui/mod.rs](/walkthrough/ui/index)
— or start from the [full code walkthrough](/walkthrough/).
