# Media

`src/media/` resolves the filenames `render::media_refs` extracts from
card HTML into playable/drawable media, against Anki's media
directory (from `AnkiClient::media_dir`).

## Images (`media/images.rs`)

```mermaid
flowchart TD
    fn["load_image(media_dir, filename)"] --> exists{file exists?}
    exists -->|no| err[Error::Media]
    exists -->|yes| svg{".svg"?}
    svg -->|yes| rasterize[rasterize_svg via resvg/usvg]
    svg -->|no| decode["image crate decode"]
    rasterize --> img[DynamicImage]
    decode --> img
```

`.svg` media is rasterized rather than decoded — Anki templates use
SVGs for e.g. diagrams that need real vector rendering at the terminal
cell's pixel size. `rasterize_svg` parses with `usvg`, renders to a
`tiny_skia::Pixmap`, and converts to `image::RgbaImage`. Font
enumeration for SVG text (`usvg::fontdb::Database`) is expensive, so
`shared_fontdb()` loads it once into a `OnceLock` and every
rasterization reuses it — `load_image` runs on the review hot path
(`enter_front`/`reveal`), not once at startup.

The resulting `DynamicImage`, together with the `Picker` from
`ratatui_image::picker::Picker::from_query_stdio()` (detected in
`run::run` before the alternate screen), becomes a
`ratatui_image::protocol::StatefulProtocol` stored on `App::image`,
labelled via `image_pane_label` (`app/state.rs`) with the graphics
protocol and the image's true pixel size — measured before the
protocol resizes it to fit the cell grid.

## Audio (`media/audio.rs`)

`AudioPlayer` wraps a single background `mpv` subprocess:
`play(path)` stops any clip already playing, then spawns
`mpv --no-video --really-quiet --no-terminal <path>` (`mpv_args`) with
all three standard streams silenced. `play_all(dir, files)` is
best-effort: it plays only the first file in the list, resolved
against `dir`, and swallows errors (e.g. `mpv` missing from `PATH`)
rather than surfacing them — a missing player must not block review.
Dropping `AudioPlayer` stops playback, so switching cards (or quitting)
never leaves a clip running.

## Files in this module

Per-file detail: [media/images.rs](/walkthrough/media/images),
[media/audio.rs](/walkthrough/media/audio).
