// Test-only render helpers. Gated by `#[cfg(test)] mod testsupport;` in
// `src/ui/mod.rs`, so this file carries no attribute of its own.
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
