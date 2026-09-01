# Rendering pipeline

Card HTML becomes terminal output through one pipeline, independent of
the `app`/`anki` state machine — `render::html::render_side` and
`media::images::load_image` are both directly unit-tested against raw
HTML strings, with no `App` or AnkiConnect involved.

```mermaid
flowchart LR
    html[Card HTML<br/>from CurrentCard] --> rs[render::html::render_side]
    cm[render::class_style::ClassMap] --> rs
    hl[render::code::Highlighter] --> rs
    th[render::theme::Theme] --> rs
    rs --> out["RenderedSide { text, images, audio }"]
    out --> draw[ui::draw::draw]
    draw --> term[ratatui Terminal]

    html --> mr[render::media_refs::extract_images / extract_audio]
    mr --> li[media::images::load_image]
    mr --> ap[media::audio::AudioPlayer]
    li --> img[ratatui-image StatefulProtocol]
    img --> draw
```

- **`render::html::render_side`** (`src/render/html.rs`) walks the
  card's HTML DOM (via `scraper`) and builds a `ratatui::text::Text`
  through a small `Ctx` accumulator (`lines`, `current`, `upper`
  depth for nested `uppercase` classes). Whitespace collapses across
  inline element boundaries, not just within one text node — a chip's
  trailing space followed by a line break must not double up.
- **`ClassMap`** (`src/render/class_style.rs`) is the CSS-class → style
  table `[styles."<class>"]` in `config.toml` extends (see
  [Configuration](/guide/configuration)): `fg`, `bold`/`italic`/`dim`/
  `underline`, `uppercase`, `prefix`/`suffix`, `hidden`, `block`.
- **`Highlighter`** (`src/render/code.rs`) syntax-highlights `<code>`
  blocks, falling back to `Config::default_code_language` when no
  language hint is present.
- **`media_refs::extract_images`/`extract_audio`** (`src/render/media_refs.rs`)
  run a second, regex-based pass over the same raw HTML — `<img src=…>`,
  `[sound:…]` tokens, and replay-button `data-file`/`src` attributes
  (deduped when both mechanisms name the same file) — independent of
  the DOM walk, since neither needs element nesting.
- **`RULE_SENTINEL`** is a placeholder `Line` `render_side` emits for
  `<hr>`/`.divider`; `ui::draw` expands it to a full-width rule once it
  knows the body's actual column width, which the renderer cannot know
  in isolation.

See [Media](/architecture/media) for what happens to the `images`/
`audio` filename lists after extraction.

## Files in this module

Per-file detail: [render/html.rs](/walkthrough/render/html),
[render/class_style.rs](/walkthrough/render/class-style),
[render/theme.rs](/walkthrough/render/theme),
[render/typeans.rs](/walkthrough/render/typeans),
[render/media_refs.rs](/walkthrough/render/media-refs),
[render/code.rs](/walkthrough/render/code).
