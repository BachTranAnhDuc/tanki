use crate::error::{Error, Result};
use image::DynamicImage;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// System fonts are expensive to enumerate (`load_system_fonts` walks the
/// whole font directory tree) and `rasterize_svg` runs on the review hot
/// path (`enter_front`/`reveal`). Load them once, lazily, and share the
/// resulting database across every rasterization instead of reloading it
/// per call.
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

/// Long side, in pixels, that `rasterize_svg` aims for.
///
/// Vector art carries no resolution of its own, so the rasterizer has to pick
/// one, and the SVG's declared `width`/`height` is the wrong pick: Anki's
/// rubik diagrams declare 200x200, and `ratatui_image::Resize::Fit` never
/// *enlarges* an image (`min(area, image)`), so a 200px raster lands as a
/// 16x8-cell stamp in an image pane several times that size -- and what pane
/// rounding it does get is nearest-neighbour, which smears a diagram's thin
/// strokes. 1024 covers the largest pane a review screen can offer (a
/// 240-column terminal at 13x27px cells gives a ~1400x1080px pane, and these
/// images are wider than they are tall on that grid, so height binds), which
/// keeps every resize a *downscale* -- the direction that stays sharp.
const SVG_TARGET_LONG_SIDE: f32 = 1024.0;

/// Load a media image by filename, resolved against `media_dir`.
///
/// `.svg` files are rasterized via resvg; other formats are decoded with the
/// `image` crate. A missing file yields `Error::Media`, never a panic.
pub fn load_image(media_dir: &Path, filename: &str) -> Result<DynamicImage> {
    let path = media_dir.join(filename);
    if !path.exists() {
        return Err(Error::Media(format!("missing media file: {filename}")));
    }
    let is_svg = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if is_svg {
        rasterize_svg(&path)
    } else {
        image::ImageReader::open(&path)
            .map_err(|e| Error::Media(e.to_string()))?
            .decode()
            .map_err(|e| Error::Media(e.to_string()))
    }
}

fn rasterize_svg(path: &Path) -> Result<DynamicImage> {
    let data = std::fs::read(path)?;
    let opt = usvg::Options {
        fontdb: shared_fontdb(),
        ..usvg::Options::default()
    };
    let tree =
        usvg::Tree::from_data(&data, &opt).map_err(|e| Error::Media(format!("svg parse: {e}")))?;
    // Never below 1.0: an SVG that already declares more pixels than we ask
    // for keeps its own resolution rather than being pre-shrunk here, where
    // the pane size is unknown.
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
    let rgba = image::RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.data().to_vec())
        .ok_or_else(|| Error::Media("pixmap to image".into()))?;
    Ok(DynamicImage::ImageRgba8(rgba))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn rasterizes_svg_scaled_up_to_the_target_long_side() {
        let dir = std::env::temp_dir().join(format!("tanki-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="red"/></svg>"#;
        let mut f = std::fs::File::create(dir.join("box.svg")).unwrap();
        f.write_all(svg.as_bytes()).unwrap();

        // A 20x10 declaration is a hint, not a resolution: the raster has to
        // out-measure the image pane or `Resize::Fit` renders a stamp.
        let img = load_image(&dir, "box.svg").unwrap();
        assert_eq!((img.width(), img.height()), (1024, 512));
        // The enlarged pixmap must actually be *painted* at the new scale --
        // enlarging it without scaling the transform leaves everything past
        // the intrinsic 20x10 corner transparent.
        let rgba = img.to_rgba8();
        assert_eq!(rgba.get_pixel(1000, 500).0, [255, 0, 0, 255]);

        // Fix C: rasterize a second time (and a second file) to confirm the
        // shared, cached fontdb (populated on the call above) still
        // produces correct output on reuse rather than only working once.
        let svg2 = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4"><rect width="8" height="4" fill="blue"/></svg>"#;
        let mut f2 = std::fs::File::create(dir.join("box2.svg")).unwrap();
        f2.write_all(svg2.as_bytes()).unwrap();
        let img2 = load_image(&dir, "box2.svg").unwrap();
        assert_eq!((img2.width(), img2.height()), (1024, 512));
        assert_eq!(img2.to_rgba8().get_pixel(1000, 500).0, [0, 0, 255, 255]);
    }

    #[test]
    fn svg_larger_than_the_target_keeps_its_own_resolution() {
        let dir = std::env::temp_dir().join(format!("tanki-test-big-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="2000" height="1000"><rect width="2000" height="1000" fill="green"/></svg>"#;
        std::fs::File::create(dir.join("big.svg"))
            .unwrap()
            .write_all(svg.as_bytes())
            .unwrap();

        // Shrinking here would throw away detail the pane might have room
        // for; downscaling is the resize step's job, which knows the pane.
        let img = load_image(&dir, "big.svg").unwrap();
        assert_eq!((img.width(), img.height()), (2000, 1000));
    }

    #[test]
    fn missing_file_is_media_error() {
        let dir = std::env::temp_dir();
        match load_image(&dir, "does-not-exist.png") {
            Err(Error::Media(_)) => {}
            other => panic!("expected Media error, got {other:?}"),
        }
    }
}
