# Code walkthrough

The [Architecture](/architecture/overview) pages explain how tanki's
modules fit together and why they're separated. This section goes one
level deeper: one page per source file, detailed enough to read a
single page and start patching that file.

`src/lib.rs` declares the module list every page below is filed under:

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

## `src/`

- [`main.rs` + `lib.rs`](/walkthrough/entry-point) — process entry
  point and the crate's module list.
- [`run.rs`](/walkthrough/run) — preflight, terminal setup/teardown,
  the event loop.
- [`config.rs`](/walkthrough/config) — `Config`/`Keymap`/`Action`:
  loads `~/.config/tanki/config.toml`, maps keys to actions.
- [`error.rs`](/walkthrough/error) — the crate-wide `Error` enum and
  `Result<T>` alias.

## `src/app/`

- [`mod.rs`](/walkthrough/app/index) — directory role, re-exports.
- [`state.rs`](/walkthrough/app/state) — `Screen`, `Side`,
  `TypeAnswerState`, and `App<C>`'s data model, dispatch, picker
  actions, and navigation.
- [`state.rs` review actions](/walkthrough/app/review-actions) — the
  review-specific half of the same file: revealing, grading, and
  type-in-the-answer handling.
- [`deck_tree.rs`](/walkthrough/app/deck-tree) — the picker's
  expand/collapse tree over `DeckStat` rows.
- [`fake.rs`](/walkthrough/app/fake) — the scripted `FakeClient` test
  double for `AnkiClient`.

## `src/anki/`

- [`mod.rs`](/walkthrough/anki/index) — directory role, re-exports.
- [`client.rs`](/walkthrough/anki/client) — the `AnkiClient` trait and
  its `HttpAnkiClient` implementation.
- [`types.rs`](/walkthrough/anki/types) — `DeckStat`, `CurrentCard`,
  and the other AnkiConnect response shapes.

## `src/render/`

- [`mod.rs`](/walkthrough/render/index) — directory role, re-exports.
- [`html.rs`](/walkthrough/render/html) — card HTML → `ratatui::text::Text`.
- [`class_style.rs`](/walkthrough/render/class-style) — the CSS-class →
  terminal-style table.
- [`theme.rs`](/walkthrough/render/theme) — the interface's own
  colours (queue counts, grades, question/answer states).
- [`typeans.rs`](/walkthrough/render/typeans) — expected-answer
  extraction and the type-in-the-answer diff.
- [`media_refs.rs`](/walkthrough/render/media-refs) — extracting image
  and audio references from card HTML.
- [`code.rs`](/walkthrough/render/code) — syntax highlighting for
  `<code>` blocks.

## `src/media/`

- [`mod.rs`](/walkthrough/media/index) — directory role, re-exports.
- [`images.rs`](/walkthrough/media/images) — resolving and decoding
  (or rasterizing) image files.
- [`audio.rs`](/walkthrough/media/audio) — the background `mpv` player.

## `src/ui/`

- [`mod.rs`](/walkthrough/ui/index) — directory role, the `draw()`
  dispatcher.
- [Layout helpers](/walkthrough/ui/layout-helpers) — primitives shared
  across every screen (framing, width clamping, breadcrumbs, progress
  cells).
- [Picker screen](/walkthrough/ui/picker) — `draw_picker` and its row
  functions.
- [Review screen](/walkthrough/ui/review) — `draw_review` and its
  status/progress/grade/type-strip functions.
- [Done & error screens](/walkthrough/ui/done-and-error) —
  `draw_done` and `draw_error`.

---

Excerpts on these pages are copied from source while writing. If one
ever disagrees with `src/`, the source is correct — treat the page as
stale and worth a fix.
