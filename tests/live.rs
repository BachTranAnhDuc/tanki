//! Run with a real Anki + AnkiConnect running:
//!   cargo test --features live --test live -- --nocapture
#![cfg(feature = "live")]

use tanki::anki::{AnkiClient, HttpAnkiClient};

#[test]
fn connects_and_lists_decks() {
    let client = HttpAnkiClient::new("http://127.0.0.1:8765");
    let version = client
        .version()
        .expect("Anki must be running with AnkiConnect");
    assert!(version >= 6);
    let stats = client.deck_stats().expect("deck stats");
    println!("connected to AnkiConnect v{version}; {} decks", stats.len());
}
