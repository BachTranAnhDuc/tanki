# `src/media/mod.rs`

Directory entry point for `src/media/`: no logic of its own, just the
module declarations and the re-exports every other module uses to
reach image/audio loading without spelling out submodule paths.

## Public surface

| Item | Purpose |
|---|---|
| `pub mod audio;` | declares `src/media/audio.rs` |
| `pub mod images;` | declares `src/media/images.rs` |
| `pub use audio::{mpv_args, AudioPlayer};` | re-exports the `mpv` argument builder and the background audio player |
| `pub use images::load_image;` | re-exports the image loader |

## Internal walkthrough

The whole file is four lines of module wiring plus a doc comment:
`//! Media resolution: images (incl. SVG rasterization) and audio
playback.` That comment is the directory's contract. `src/media/`
does not discover which files a card needs — it only *resolves* a
filename it's handed into something playable or drawable. Discovery
happens upstream, in `render::media_refs::extract_images` /
`extract_audio`, which regex-scan card HTML for `<img src=…>`,
`[sound:…]`, and Anki's replay-button markup and hand back plain
filename strings. Those strings arrive at `App` (`app/state/review.rs`) as
`RenderedSide::images` / `RenderedSide::audio`, and `App` is the sole
caller of this module's re-exports: `crate::media::load_image` for
the first image on a side, `AudioPlayer::play_all` for its audio.

The re-export list is deliberately narrow. `rasterize_svg` and
`shared_fontdb` in `images.rs`, and `AudioPlayer::play`/`stop` as
inherent methods (not free functions) in `audio.rs`, stay private or
un-re-exported here — callers outside the module only ever need
`load_image`, `AudioPlayer`, and `mpv_args` (the last mainly so tests
elsewhere could assert on the spawned command line without
duplicating the argument list).

## Key excerpts

Not applicable — the file is a re-export list, no logic to excerpt.

## Callers / callees

`App` in [App state](/walkthrough/app/state) is the only caller of
`load_image` and `AudioPlayer`; the filenames it passes in come from
[Media refs](/walkthrough/render/media-refs). This module calls out to
its own submodules, [Images](/walkthrough/media/images) and
[Audio](/walkthrough/media/audio).

## Tests

None — there's no behavior here to test, only re-exports.

## See also

- [Media](/architecture/media)
