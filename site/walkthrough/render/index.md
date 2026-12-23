# src/render/mod.rs

Declares the `render` module tree and re-exports its public surface; owns
nothing itself but the seam that keeps card rendering independent of app and
Anki-client state — every function under `render/` takes plain data in
(`html: &str`, a `Theme`, a `ClassMap`, a `Highlighter`) and returns plain
data out, with no `App`, no `AnkiClient`, no I/O.

## Public surface

| Item | Purpose |
|---|---|
| `pub mod class_style;` | CSS-class → terminal-style table (`/walkthrough/render/class-style`) |
| `pub mod code;` | Syntect-backed code-block highlighting (`/walkthrough/render/code`) |
| `pub mod html;` | HTML-to-`Text` renderer (`/walkthrough/render/html`) |
| `pub mod media_refs;` | Regex extraction of image filenames (`/walkthrough/render/media-refs`) |
| `pub mod palette;` | reads a theme's colours from a `colors.toml`, and the contrast correction (`/walkthrough/render/theme`) |
| `pub mod table;` | a card's tables, laid out at the width they are drawn (`src/render/table.rs`; see `/walkthrough/render/html`) |
| `pub mod theme;` | UI-level `Theme` struct: which colour paints what (`/walkthrough/render/theme`) |
| `pub mod typeans;` | Type-answer parsing, extraction, diffing (`/walkthrough/render/typeans`) |
| `pub use class_style::{ClassMap, ClassRule, StyleOverride, RULE_SENTINEL};` | class-table types, re-exported for `crate::render::` callers |
| `pub use code::Highlighter;` | code highlighter, re-exported |
| `pub use html::{render_side, RenderedSide};` | the renderer entry point and its output type |
| `pub use media_refs::extract_images;` | image-filename extractor |
| `pub use palette::theme_names;` | the names `theme = "…"` accepts besides `omarchy` |
| `pub use theme::{supports_truecolor, Theme};` | the theme struct, and the `COLORTERM` probe `run` passes to `App::with_omarchy` |
| `pub use source::ThemeSource;` | turns the config's `theme` into a `Theme` and, for `omarchy`, follows Omarchy's selected theme (`src/render/source.rs`; Omarchy's state is read by `src/render/omarchy.rs`) |
| `pub use table::{CardTable, TABLE_SENTINEL};` | a table waiting for its width, and the mark that holds its place |
| `pub use typeans::{CompareOpts, DiffKind, DiffSpan, TypeComparison, TypeField, TYPE_SENTINEL};` | type-answer types, and the mark for where the answer goes |

## Internal walkthrough

The file is nine lines of module declarations and re-exports, ordered
alphabetically by submodule. There's no logic to walk — its only job is
picking what `crate::render::X` names resolve to, so callers write
`render::render_side(...)` and `render::Theme` instead of reaching into
`render::html::render_side` or `render::theme::Theme`. That flattening
matters more than it looks: `render_side` (in `html.rs`) depends on
`class_style::ClassMap`, `theme::Theme`, and `code::Highlighter` all at once,
and every one of those types crosses back out to `app/state/mod.rs` as a field on
`App` — the re-export list here is the actual contract between "the
rendering module" and "everything that constructs or drives an `App`".

## Key excerpt(s)

Not applicable — the file has no logic beyond `pub mod` / `pub use`
declarations (see the full listing under Public surface above).

## Callers / callees

Every non-test caller of anything in `render/` — [App state](/walkthrough/app/state)
(building `Highlighter`, `Theme`, `ClassMap` in `App::new`) and
[Review actions](/walkthrough/app/review-actions) (calling `render_side` and the
`typeans` functions) — imports through this module, not through the
submodules directly. The submodules in turn call into each other
(`html.rs` calls `class_style`, `theme`, `code`, `media_refs`) as detailed
on their own pages.

## Tests

None in this file — it declares no logic to pin. Each submodule carries its
own `#[cfg(test)]` module, covered on that submodule's page.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
