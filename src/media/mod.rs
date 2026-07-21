//! Media resolution: images (incl. SVG rasterization) and audio playback.
pub mod audio;
pub mod images;

pub use audio::{mpv_args, AudioPlayer};
pub use images::load_image;
