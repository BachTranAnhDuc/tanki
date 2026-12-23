//! Media resolution: images (incl. SVG rasterization). Audio is Anki's to
//! play: see `AnkiClient::gui_play_audio`.
pub mod images;

pub use images::load_image;
