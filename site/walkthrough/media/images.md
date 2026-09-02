# `src/media/images.rs`

Resolves a media filename to a decoded `image::DynamicImage`, rasterizing SVGs itself since neither `image` nor `ratatui-image` decode vector formats.

## Public surface

| Signature | Purpose |
|---|---|
| `pub fn load_image(media_dir: &Path, filename: &str) -> Result<DynamicImage>` | resolve `filename` against `media_dir`, decode or rasterize it, return `Error::Media` if missing/invalid |

`shared_fontdb` and `rasterize_svg` are private (`fn`, no `pub`) — internal to this file, described below because `load_image`'s behavior depends on them.

## Internal walkthrough

The file opens with a `static FONTDB: OnceLock<Arc<usvg::fontdb::Database>>` and the private `shared_fontdb()` accessor that populates it via `get_or_init` on first use, cloning the `Arc` (cheap — one refcount bump) on every subsequent call. The doc comment above it explains why this exists rather than just building a fresh `usvg::fontdb::Database` per SVG: `load_system_fonts()` walks the whole system font directory tree, which is expensive, and `rasterize_svg` runs on the review hot path — every time `enter_front` or `reveal` in `app/state/review.rs` loads a side with an SVG image, not once at process startup. Without the cache, flipping between cards with SVG images would re-enumerate fonts on every flip.

`load_image` is the only public entry point and does three things in order: (1) join `filename` onto `media_dir` and check `path.exists()`, returning `Error::Media` immediately on a miss rather than letting a downstream decoder produce a confusing I/O error; (2) sniff the extension case-insensitively for `"svg"`; (3) branch to `rasterize_svg` for SVG, or `image::ImageReader::open(&path).decode()` for everything else, mapping either failure path to `Error::Media(e.to_string())`. The existence check up front matters because both the SVG and non-SVG branches would otherwise fail with different, harder-to-recognize errors for a plain missing file — this file collapses that to one consistent error shape and message before either codec path runs.

`rasterize_svg` reads the file to bytes, parses it into a `usvg::Tree` with a fresh `usvg::Options` (fonts wired to `shared_fontdb()` rather than default per-call enumeration), then picks a *resolution*: `scale = (SVG_TARGET_LONG_SIDE / max(intrinsic width, intrinsic height)).max(1.0)`, applied to both the `tiny_skia::Pixmap` size (`IntSize::scale_by`) and the render transform (`Transform::from_scale`). The intrinsic `width`/`height` is deliberately not used as-is: `ratatui_image::Resize::Fit` clamps to `min(area, image)` and so never enlarges an image, so the 200×200 declared by Anki's rubik SVGs used to render as a 16×8-cell stamp in a pane many times that size. Rasterizing at 1024 px on the long side over-covers the largest pane a review screen can offer, leaving every later resize a downscale; `.max(1.0)` means an SVG that already declares more pixels keeps its own resolution instead of being pre-shrunk here, where the pane size is unknown. The `Pixmap`'s raw RGBA bytes are then handed to `image::RgbaImage::from_raw` and wrapped as `DynamicImage::ImageRgba8`, so from the caller's perspective SVG and raster images come back as the exact same type.

## Key excerpts

```rust
static FONTDB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();

fn shared_fontdb() -> Arc<usvg::fontdb::Database> {
    FONTDB
        .get_or_init(|| {
            let mut db = usvg::fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone()
}
```

```rust
let intrinsic = tree.size();
let scale = (SVG_TARGET_LONG_SIDE / intrinsic.width().max(intrinsic.height())).max(1.0);
let size = intrinsic
    .to_int_size()
    .scale_by(scale)
    .ok_or_else(|| Error::Media("zero-sized svg".into()))?;
let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())
    .ok_or_else(|| Error::Media("zero-sized svg".into()))?;
resvg::render(
    &tree,
    tiny_skia::Transform::from_scale(scale, scale),
    &mut pixmap.as_mut(),
);
```

## Callers / callees

Called from `App::enter_front` and `App::reveal` in [Review actions](/walkthrough/app/review-actions), passing filenames sourced from [Media refs](/walkthrough/render/media-refs). Depends on the `resvg`/`usvg`/`tiny_skia` crates for SVG rendering and the `image` crate for raster decode and the shared `DynamicImage` return type; `Error::Media` comes from [Error](/walkthrough/error).

## Tests

`#[cfg(test)] mod tests` pins three behaviors: `rasterizes_svg_scaled_up_to_the_target_long_side` writes two small SVGs (20×10 red, 8×4 blue) to a temp dir and loads both through `load_image`, asserting each comes back at 1024×512 *and* that the pixel at (1000, 500) carries the fill colour — the size alone would still pass if the pixmap were enlarged without scaling the render transform, which would leave everything past the intrinsic corner transparent; the second file's call also exercises the *cached* `shared_fontdb()` path. `svg_larger_than_the_target_keeps_its_own_resolution` loads a 2000×1000 SVG and asserts it is not shrunk to the target. `missing_file_is_media_error` asserts `load_image` on a nonexistent filename returns `Err(Error::Media(_))` rather than panicking or returning a different error variant.

## See also

- [Media](/architecture/media)
