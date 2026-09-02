// Test-only render helpers. Gated by `#[cfg(test)] mod testsupport;` in
// `src/ui/mod.rs`, so this file carries no attribute of its own.
use crate::app::fake::{app_with_config, some_card, FakeClient};
use crate::app::App;
use crate::config::{Action, Config};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

pub(super) fn buffer_text(t: &Terminal<TestBackend>) -> String {
    t.backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}

/// One row of the test buffer, exactly as drawn. Column geometry is the
/// whole claim of a right-aligned run, and a flattened whole-buffer string
/// cannot see it.
pub(super) fn buffer_row(t: &Terminal<TestBackend>, y: u16) -> String {
    let buffer = t.backend().buffer();
    let w = buffer.area.width as usize;
    let y = y as usize;
    buffer.content()[y * w..(y + 1) * w]
        .iter()
        .map(|c| c.symbol())
        .collect()
}

/// A config whose image pane takes 45% of the card row, which is what the
/// title-arbitration tests do their cell arithmetic against.
pub(super) fn wide_pane_config() -> Config {
    Config {
        image_width_percent: 45,
        ..Config::default()
    }
}

/// A revealed card carrying a decoded 8x8 image behind the half-blocks
/// protocol, so the pane renders into a plain test buffer.
pub(super) fn app_with_image() -> App<FakeClient> {
    app_with_image_config(Config::default())
}

pub(super) fn app_with_image_config(config: Config) -> App<FakeClient> {
    let mut a = app_with_config(vec![some_card(1)], config);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    let picker = ratatui_image::picker::Picker::halfblocks();
    a.image = Some(picker.new_resize_protocol(image::DynamicImage::new_rgb8(8, 8)));
    a.image_label = Some("halfblocks \u{b7} 8\u{d7}8".into());
    a.picker = Some(picker);
    a
}
