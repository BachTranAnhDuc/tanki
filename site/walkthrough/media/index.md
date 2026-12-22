# `src/media/mod.rs`

Directory entry point for `src/media/`: no logic of its own, just the
module declaration and the re-export every other module uses to
reach image loading without spelling out submodule paths.

## Public surface

| Item | Purpose |
|---|---|
| `pub mod images;` | declares `src/media/images.rs` |
| `pub use images::load_image;` | re-exports the image loader |

## Internal walkthrough

The whole file is two lines of module wiring plus a doc comment, which
is the directory's contract: it resolves images, and audio is Anki's to
play. `src/media/` does not discover which files a card needs — it only
*resolves* a filename it's handed into something drawable. Discovery
happens upstream, in `render::media_refs::extract_images`, which
regex-scans card HTML for `<img src=…>` and hands back plain filename
strings. Those strings arrive at `App` (`app/state/review.rs`) as
`RenderedSide::images`, and `App` is the sole caller of
`crate::media::load_image`, for the first image on a side.

The re-export list is deliberately narrow: `rasterize_svg` and
`shared_fontdb` in `images.rs` stay private, because callers outside the
module only ever need `load_image`.

## Key excerpts

Not applicable — the file is a re-export, no logic to excerpt.

## Callers / callees

`App` in [App state](/walkthrough/app/state) is the only caller of
`load_image`; the filenames it passes in come from
[Media refs](/walkthrough/render/media-refs). This module calls out to
its own submodule, [Images](/walkthrough/media/images).

## Tests

None — there's no behavior here to test, only a re-export.

## See also

- [Media](/architecture/media)
