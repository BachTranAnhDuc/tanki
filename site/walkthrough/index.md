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
- [`state/mod.rs`](/walkthrough/app/state) — `Screen`, `Side`,
  `TypeAnswerState`, and `App<C>`'s data model and dispatch; also
  covers the picker actions and navigation in `state/picker.rs`.
- [`state/review.rs`](/walkthrough/app/review-actions) — the
  review-specific half: revealing, grading, and the
  type-in-the-answer handling that lives in `state/typing.rs`.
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
  colours (queue counts, grades, question/answer states, panel tints)
  from one of three named palettes (`catppuccin`, `tokyo-night`,
  `kanagawa`), truecolor or snapped to 256 colours; `source.rs` and
  `omarchy.rs` pick the palette, following the Omarchy desktop's theme.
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
  dispatcher in `draw.rs`.
- [Layout helpers](/walkthrough/ui/layout-helpers) — the three files
  every screen builds on: `text.rs` (cell measurement, clamping and
  the progress-bar split), `chrome.rs` (the centred column, tinted
  panels, micro-labels, chips, keycap hint row and the image pane's
  frame), and `review/layout.rs` (the review screen's own
  geometry). Breadcrumbs are *not* here — they belong to the review
  rows, on the Review screen page.
- [Picker screen](/walkthrough/ui/picker) — `picker.rs`: `draw_picker`
  and its row functions.
- [Review screen](/walkthrough/ui/review) — the `review/` directory:
  `draw_review` and its header/hairline/footer/pill/type-strip functions.
- [Done & error screens](/walkthrough/ui/done-and-error) — `done.rs`'s
  `draw_done` and `error.rs`'s `draw_error`.

---

Excerpts on these pages are copied from source while writing. If one
ever disagrees with `src/`, the source is correct — treat the page as
stale and worth a fix.
