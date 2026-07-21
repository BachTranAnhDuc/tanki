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
    let size = tree.size().to_int_size();
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())
        .ok_or_else(|| Error::Media("zero-sized svg".into()))?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    let rgba = image::RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.data().to_vec())
        .ok_or_else(|| Error::Media("pixmap to image".into()))?;
    Ok(DynamicImage::ImageRgba8(rgba))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn rasterizes_svg_to_nonempty_image() {
        let dir = std::env::temp_dir().join(format!("tanki-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="red"/></svg>"#;
        let mut f = std::fs::File::create(dir.join("box.svg")).unwrap();
        f.write_all(svg.as_bytes()).unwrap();

        let img = load_image(&dir, "box.svg").unwrap();
        assert_eq!(img.width(), 20);
        assert_eq!(img.height(), 10);

        // Fix C: rasterize a second time (and a second file) to confirm the
        // shared, cached fontdb (populated on the call above) still
        // produces correct output on reuse rather than only working once.
        let svg2 = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4"><rect width="8" height="4" fill="blue"/></svg>"#;
        let mut f2 = std::fs::File::create(dir.join("box2.svg")).unwrap();
        f2.write_all(svg2.as_bytes()).unwrap();
        let img2 = load_image(&dir, "box2.svg").unwrap();
        assert_eq!(img2.width(), 8);
        assert_eq!(img2.height(), 4);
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
