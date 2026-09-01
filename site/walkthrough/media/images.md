# `src/media/images.rs`

Resolves a media filename to a decoded `image::DynamicImage`, rasterizing SVGs itself since neither `image` nor `ratatui-image` decode vector formats.

## Public surface

| Signature | Purpose |
|---|---|
| `pub fn load_image(media_dir: &Path, filename: &str) -> Result<DynamicImage>` | resolve `filename` against `media_dir`, decode or rasterize it, return `Error::Media` if missing/invalid |

`shared_fontdb` and `rasterize_svg` are private (`fn`, no `pub`) — internal to this file, described below because `load_image`'s behavior depends on them.

## Internal walkthrough

The file opens with a `static FONTDB: OnceLock<Arc<usvg::fontdb::Database>>` and the private `shared_fontdb()` accessor that populates it via `get_or_init` on first use, cloning the `Arc` (cheap — one refcount bump) on every subsequent call. The doc comment above it explains why this exists rather than just building a fresh `usvg::fontdb::Database` per SVG: `load_system_fonts()` walks the whole system font directory tree, which is expensive, and `rasterize_svg` runs on the review hot path — every time `enter_front` or `reveal` in `app/state.rs` loads a side with an SVG image, not once at process startup. Without the cache, flipping between cards with SVG images would re-enumerate fonts on every flip.

`load_image` is the only public entry point and does three things in order: (1) join `filename` onto `media_dir` and check `path.exists()`, returning `Error::Media` immediately on a miss rather than letting a downstream decoder produce a confusing I/O error; (2) sniff the extension case-insensitively for `"svg"`; (3) branch to `rasterize_svg` for SVG, or `image::ImageReader::open(&path).decode()` for everything else, mapping either failure path to `Error::Media(e.to_string())`. The existence check up front matters because both the SVG and non-SVG branches would otherwise fail with different, harder-to-recognize errors for a plain missing file — this file collapses that to one consistent error shape and message before either codec path runs.

`rasterize_svg` reads the file to bytes, parses it into a `usvg::Tree` with a fresh `usvg::Options` (fonts wired to `shared_fontdb()` rather than default per-call enumeration), takes the tree's `size().to_int_size()`, allocates a matching `tiny_skia::Pixmap`, and renders with `resvg::render` at the identity transform (no scaling — the SVG's own intrinsic size is used, and any fit-to-cell resizing happens later via `ratatui_image`'s protocol, not here). The `Pixmap`'s raw RGBA bytes are then handed to `image::RgbaImage::from_raw` and wrapped as `DynamicImage::ImageRgba8`, so from the caller's perspective SVG and raster images come back as the exact same type.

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
if is_svg {
    rasterize_svg(&path)
} else {
    image::ImageReader::open(&path)
        .map_err(|e| Error::Media(e.to_string()))?
        .decode()
        .map_err(|e| Error::Media(e.to_string()))
}
```

## Callers / callees

Called from `App::enter_front` and `App::reveal` in [Review actions](/walkthrough/app/review-actions), passing filenames sourced from [Media refs](/walkthrough/render/media-refs). Depends on the `resvg`/`usvg`/`tiny_skia` crates for SVG rendering and the `image` crate for raster decode and the shared `DynamicImage` return type; `Error::Media` comes from [Error](/walkthrough/error).

## Tests

`#[cfg(test)] mod tests` pins two behaviors: `rasterizes_svg_to_nonempty_image` writes two small SVGs to a temp dir and loads both through `load_image`, checking the resulting `DynamicImage`'s width/height match the SVG's declared size for each — the second file's call exercises the *cached* `shared_fontdb()` path (populated by the first call) to confirm reuse still produces correct output, not just a working first call. `missing_file_is_media_error` asserts `load_image` on a nonexistent filename returns `Err(Error::Media(_))` rather than panicking or returning a different error variant.

## See also

- [Media](/architecture/media)
