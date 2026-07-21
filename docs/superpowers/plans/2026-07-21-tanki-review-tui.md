# tanki Review TUI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a single-binary terminal app (`tanki`) that reviews due Anki cards with full fidelity — cloze reveal, syntax-highlighted code, tables, inline images, and audio — by driving Anki's own scheduler through AnkiConnect.

**Architecture:** A synchronous Rust TUI (ratatui + crossterm). A thin `ureq`-based client wraps AnkiConnect `gui*` review actions behind an `AnkiClient` trait (so the app state machine is testable against a fake). `guiCurrentCard` returns already-rendered card HTML; a pure `render` module turns that HTML into styled ratatui `Text` plus lists of referenced image/audio filenames. A `media` module resolves those filenames against the collection's media dir, rasterizes SVGs with resvg, feeds images to `ratatui-image`, and plays audio via an `mpv` subprocess. An `app` state machine (Picker → Review → Done) orchestrates everything; `ui` draws it.

**Tech Stack:** Rust 2021, ratatui, crossterm, ratatui-image, image, resvg/usvg/tiny-skia, ureq, serde/serde_json, scraper, comfy-table, syntect, toml, thiserror, directories, regex; httpmock (dev).

## Global Constraints

- **Rust edition 2021**, binary + library crate (`src/lib.rs` + `src/main.rs`) so modules are unit-testable.
- **Dependencies are added with `cargo add`** (Task 1) so Cargo resolves mutually-compatible latest versions; do not hand-pin versions unless a build conflict forces it.
- **Anki desktop must be running** with the AnkiConnect add-on; the app never touches the SQLite DB.
- **AnkiConnect endpoint** is configurable, default `http://127.0.0.1:8765`, API version `6` in every request payload.
- **No async runtime.** All I/O is blocking (`ureq`, `std::process`). The event loop uses `crossterm::event::poll`.
- **Every AnkiConnect request** is `{"action": <str>, "version": 6, "params": {…}}`; every response is `{"result": <T>, "error": <null|string>}` and a non-null `error` must become an `Err`.
- **`Result<T>`** everywhere is `tanki::error::Result<T>` (alias for `std::result::Result<T, tanki::error::Error>`).
- Naming is fixed: crate/binary `tanki`, config path `~/.config/tanki/config.toml`.

---

### Task 1: Project scaffold, error type, module skeleton

**Files:**
- Create: `Cargo.toml` (via `cargo init`), `src/main.rs`, `src/lib.rs`, `src/error.rs`
- Create (empty stubs declared as modules): `src/config.rs`, `src/anki/mod.rs`, `src/render/mod.rs`, `src/media/mod.rs`, `src/app/mod.rs`, `src/ui/mod.rs`

**Interfaces:**
- Produces: `tanki::error::Error` (enum) and `tanki::error::Result<T>`; public module tree `config`, `anki`, `render`, `media`, `app`, `ui`.

- [ ] **Step 1: Initialize the crate and add dependencies**

```bash
cd ~/code/tanki
cargo init --name tanki
cargo add ratatui crossterm ratatui-image image serde serde_json ureq toml thiserror directories regex scraper comfy-table syntect resvg usvg tiny-skia
cargo add --features derive serde
cargo add --dev httpmock
```

- [ ] **Step 2: Write the failing test for the error type**

Create `src/error.rs`:

```rust
use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("AnkiConnect returned an error: {0}")]
    AnkiConnect(String),
    #[error("could not reach Anki at {0} (is Anki running with AnkiConnect?)")]
    Unreachable(String),
    #[error("unexpected AnkiConnect response: {0}")]
    BadResponse(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config error: {0}")]
    Config(String),
    #[error("media error: {0}")]
    Media(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ankiconnect_error_display_mentions_message() {
        let e = Error::AnkiConnect("deck not found".into());
        assert!(e.to_string().contains("deck not found"));
    }
}
```

- [ ] **Step 3: Wire the library and binary**

Create `src/lib.rs`:

```rust
pub mod anki;
pub mod app;
pub mod config;
pub mod error;
pub mod media;
pub mod render;
pub mod ui;
```

Create the empty module stubs so the crate compiles. Each of these files contains only a doc comment for now:

```rust
// src/config.rs
//! Configuration loading. Implemented in Task 2.
```

Repeat an equivalent one-line `//!` stub for `src/anki/mod.rs`, `src/render/mod.rs`, `src/media/mod.rs`, `src/app/mod.rs`, `src/ui/mod.rs`.

Replace `src/main.rs`:

```rust
fn main() {
    println!("tanki {}", env!("CARGO_PKG_VERSION"));
}
```

- [ ] **Step 4: Run tests and build**

Run: `cargo test && cargo build`
Expected: compiles; `error::tests::ankiconnect_error_display_mentions_message` passes.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "chore: scaffold tanki crate with error type and module skeleton"
```

---

### Task 2: Config module

**Files:**
- Modify: `src/config.rs`
- Test: inline `#[cfg(test)]` in `src/config.rs`

**Interfaces:**
- Produces:
  - `Config { anki_url: String, autoplay: bool, default_code_language: String, keys: Keymap }`
  - `Keymap { reveal, again, hard, good, easy, replay, undo, suspend, quit, scroll_up, scroll_down: Vec<KeyBinding> }` where `KeyBinding` is a parsed `crossterm::event::KeyCode`+modifiers wrapper.
  - `Config::load() -> Result<Config>` (reads `~/.config/tanki/config.toml`, falls back to defaults when absent).
  - `Config::default() -> Config`.
  - `Keymap::action_for(&self, key: crossterm::event::KeyEvent) -> Option<Action>` where `Action` is defined here.
  - `enum Action { Reveal, Grade(u8), Replay, Undo, Suspend, Quit, ScrollUp, ScrollDown }`

- [ ] **Step 1: Write the failing tests**

Put at the top of `src/config.rs`:

```rust
use crate::error::{Error, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::Deserialize;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        let c = Config::default();
        assert_eq!(c.anki_url, "http://127.0.0.1:8765");
        assert!(c.autoplay);
        assert_eq!(c.default_code_language, "JavaScript");
    }

    #[test]
    fn partial_toml_merges_over_defaults() {
        let toml = r#"
autoplay = false
anki_url = "http://localhost:9000"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert!(!c.autoplay);
        assert_eq!(c.anki_url, "http://localhost:9000");
        // untouched field keeps its default
        assert_eq!(c.default_code_language, "JavaScript");
    }

    #[test]
    fn space_maps_to_reveal_by_default() {
        let c = Config::default();
        let space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE);
        assert_eq!(c.keys.action_for(space), Some(Action::Reveal));
    }

    #[test]
    fn digits_map_to_grades() {
        let c = Config::default();
        let one = KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE);
        assert_eq!(c.keys.action_for(one), Some(Action::Grade(1)));
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test config::`
Expected: FAIL (types not defined).

- [ ] **Step 3: Implement the config types**

Add to `src/config.rs` (above the tests):

```rust
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Reveal,
    Grade(u8),
    Replay,
    Undo,
    Suspend,
    Quit,
    ScrollUp,
    ScrollDown,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub anki_url: String,
    pub autoplay: bool,
    pub default_code_language: String,
    pub keys: Keymap,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            anki_url: "http://127.0.0.1:8765".to_string(),
            autoplay: true,
            default_code_language: "JavaScript".to_string(),
            keys: Keymap::default(),
        }
    }
}

impl Config {
    pub fn load() -> Result<Config> {
        let dir = directories::BaseDirs::new()
            .ok_or_else(|| Error::Config("no home directory".into()))?;
        let path = dir.config_dir().join("tanki/config.toml");
        match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s).map_err(|e| Error::Config(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(Error::Io(e)),
        }
    }
}

/// A key binding described in config as a string like "space", "1", "u", "ctrl-z".
#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub struct KeyBinding(String);

impl KeyBinding {
    fn matches(&self, key: KeyEvent) -> bool {
        parse_binding(&self.0).map_or(false, |(code, mods)| key.code == code && key.modifiers == mods)
    }
}

fn parse_binding(s: &str) -> Option<(KeyCode, KeyModifiers)> {
    let mut mods = KeyModifiers::NONE;
    let mut parts: Vec<&str> = s.split('-').collect();
    let main = parts.pop()?;
    for m in parts {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" => mods |= KeyModifiers::CONTROL,
            "alt" => mods |= KeyModifiers::ALT,
            "shift" => mods |= KeyModifiers::SHIFT,
            _ => return None,
        }
    }
    let code = match main.to_ascii_lowercase().as_str() {
        "space" => KeyCode::Char(' '),
        "enter" => KeyCode::Enter,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        other if other.chars().count() == 1 => KeyCode::Char(other.chars().next().unwrap()),
        _ => return None,
    };
    Some((code, mods))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Keymap {
    pub reveal: Vec<KeyBinding>,
    pub again: Vec<KeyBinding>,
    pub hard: Vec<KeyBinding>,
    pub good: Vec<KeyBinding>,
    pub easy: Vec<KeyBinding>,
    pub replay: Vec<KeyBinding>,
    pub undo: Vec<KeyBinding>,
    pub suspend: Vec<KeyBinding>,
    pub quit: Vec<KeyBinding>,
    pub scroll_up: Vec<KeyBinding>,
    pub scroll_down: Vec<KeyBinding>,
}

fn b(s: &str) -> KeyBinding {
    KeyBinding(s.to_string())
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap {
            reveal: vec![b("space"), b("enter")],
            again: vec![b("1")],
            hard: vec![b("2")],
            good: vec![b("3")],
            easy: vec![b("4")],
            replay: vec![b("r")],
            undo: vec![b("u")],
            suspend: vec![b("s")],
            quit: vec![b("q")],
            scroll_up: vec![b("k"), b("up")],
            scroll_down: vec![b("j"), b("down")],
        }
    }
}

impl Keymap {
    pub fn action_for(&self, key: KeyEvent) -> Option<Action> {
        let any = |v: &Vec<KeyBinding>| v.iter().any(|kb| kb.matches(key));
        if any(&self.quit) { return Some(Action::Quit); }
        if any(&self.reveal) { return Some(Action::Reveal); }
        if any(&self.again) { return Some(Action::Grade(1)); }
        if any(&self.hard) { return Some(Action::Grade(2)); }
        if any(&self.good) { return Some(Action::Grade(3)); }
        if any(&self.easy) { return Some(Action::Grade(4)); }
        if any(&self.replay) { return Some(Action::Replay); }
        if any(&self.undo) { return Some(Action::Undo); }
        if any(&self.suspend) { return Some(Action::Suspend); }
        if any(&self.scroll_up) { return Some(Action::ScrollUp); }
        if any(&self.scroll_down) { return Some(Action::ScrollDown); }
        None
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test config::`
Expected: all four config tests PASS.

- [ ] **Step 5: Commit**

```bash
git add src/config.rs
git commit -m "feat(config): TOML config with defaults and remappable keybindings"
```

---

### Task 3: AnkiConnect request envelope, types, and `version`

**Files:**
- Create: `src/anki/types.rs`, `src/anki/client.rs`
- Modify: `src/anki/mod.rs`
- Test: inline `#[cfg(test)]` in `src/anki/client.rs` (uses `httpmock`)

**Interfaces:**
- Produces:
  - `struct CurrentCard { card_id: i64, question: String, answer: String, deck_name: String, buttons: Vec<u8>, next_reviews: Vec<String> }` (Deserialize)
  - `struct DeckStat { name: String, new_count: u32, learn_count: u32, review_count: u32 }` with `fn total(&self) -> u32`
  - `trait AnkiClient { fn version(&self) -> Result<u32>; … }` (full method set finalized in Task 4)
  - `struct HttpAnkiClient { url: String, agent: ureq::Agent }` with `fn new(url: impl Into<String>) -> Self` and a private `fn invoke<T: DeserializeOwned>(&self, action: &str, params: Value) -> Result<T>`

- [ ] **Step 1: Write the failing test (httpmock) for `version` and the envelope**

Create `src/anki/client.rs`:

```rust
use crate::anki::types::{CurrentCard, DeckStat};
use crate::error::{Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::PathBuf;

pub trait AnkiClient {
    fn version(&self) -> Result<u32>;
}

pub struct HttpAnkiClient {
    url: String,
    agent: ureq::Agent,
}

impl HttpAnkiClient {
    pub fn new(url: impl Into<String>) -> Self {
        HttpAnkiClient { url: url.into(), agent: ureq::Agent::new() }
    }

    fn invoke<T: DeserializeOwned>(&self, action: &str, params: Value) -> Result<T> {
        let body = json!({ "action": action, "version": 6, "params": params });
        let resp: Value = self
            .agent
            .post(&self.url)
            .send_json(body)
            .map_err(|_| Error::Unreachable(self.url.clone()))?
            .into_json()
            .map_err(|e| Error::BadResponse(e.to_string()))?;

        if let Some(err) = resp.get("error").and_then(|e| e.as_str()) {
            return Err(Error::AnkiConnect(err.to_string()));
        }
        let result = resp
            .get("result")
            .cloned()
            .ok_or_else(|| Error::BadResponse("missing result field".into()))?;
        serde_json::from_value(result).map_err(|e| Error::BadResponse(e.to_string()))
    }
}

impl AnkiClient for HttpAnkiClient {
    fn version(&self) -> Result<u32> {
        self.invoke("version", json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use httpmock::prelude::*;

    #[test]
    fn version_parses_result() {
        let server = MockServer::start();
        let m = server.mock(|when, then| {
            when.method(POST).json_body_partial(r#"{"action":"version","version":6}"#);
            then.status(200).json_body(json!({"result": 6, "error": null}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        assert_eq!(client.version().unwrap(), 6);
        m.assert();
    }

    #[test]
    fn nonnull_error_becomes_err() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST);
            then.status(200).json_body(json!({"result": null, "error": "boom"}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        match client.version() {
            Err(Error::AnkiConnect(msg)) => assert_eq!(msg, "boom"),
            other => panic!("expected AnkiConnect error, got {other:?}"),
        }
    }
}
```

- [ ] **Step 2: Create the types module**

Create `src/anki/types.rs`:

```rust
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct CurrentCard {
    #[serde(rename = "cardId")]
    pub card_id: i64,
    pub question: String,
    pub answer: String,
    #[serde(rename = "deckName")]
    pub deck_name: String,
    #[serde(default)]
    pub buttons: Vec<u8>,
    #[serde(rename = "nextReviews", default)]
    pub next_reviews: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeckStat {
    pub name: String,
    pub new_count: u32,
    pub learn_count: u32,
    pub review_count: u32,
}

impl DeckStat {
    pub fn total(&self) -> u32 {
        self.new_count + self.learn_count + self.review_count
    }
}
```

- [ ] **Step 3: Wire the anki module**

Replace `src/anki/mod.rs`:

```rust
pub mod client;
pub mod types;

pub use client::{AnkiClient, HttpAnkiClient};
pub use types::{CurrentCard, DeckStat};
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test anki::`
Expected: `version_parses_result` and `nonnull_error_becomes_err` PASS.

- [ ] **Step 5: Commit**

```bash
git add src/anki/
git commit -m "feat(anki): AnkiConnect client envelope, types, and version action"
```

---

### Task 4: AnkiConnect review actions (deck stats, gui review flow, media dir)

**Files:**
- Modify: `src/anki/client.rs`
- Test: extend `#[cfg(test)]` in `src/anki/client.rs`

**Interfaces:**
- Consumes: `HttpAnkiClient::invoke`, `CurrentCard`, `DeckStat` from Task 3.
- Produces (adds to `trait AnkiClient` and its `HttpAnkiClient` impl):
  - `fn deck_stats(&self) -> Result<Vec<DeckStat>>`
  - `fn gui_deck_review(&self, name: &str) -> Result<bool>`
  - `fn gui_current_card(&self) -> Result<Option<CurrentCard>>`
  - `fn gui_show_answer(&self) -> Result<bool>`
  - `fn gui_answer_card(&self, ease: u8) -> Result<bool>`
  - `fn gui_undo(&self) -> Result<bool>`
  - `fn suspend(&self, card_ids: &[i64]) -> Result<bool>`
  - `fn media_dir(&self) -> Result<PathBuf>`

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `src/anki/client.rs`:

```rust
    #[test]
    fn gui_current_card_null_is_none() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST).json_body_partial(r#"{"action":"guiCurrentCard"}"#);
            then.status(200).json_body(json!({"result": null, "error": null}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        assert!(client.gui_current_card().unwrap().is_none());
    }

    #[test]
    fn gui_current_card_parses_card() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST).json_body_partial(r#"{"action":"guiCurrentCard"}"#);
            then.status(200).json_body(json!({
                "result": {
                    "cardId": 42,
                    "question": "<p>Q</p>",
                    "answer": "<p>A</p>",
                    "deckName": "Spanish",
                    "buttons": [1, 2, 3],
                    "nextReviews": ["<1m", "<10m", "1d"]
                },
                "error": null
            }));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        let card = client.gui_current_card().unwrap().unwrap();
        assert_eq!(card.card_id, 42);
        assert_eq!(card.deck_name, "Spanish");
        assert_eq!(card.next_reviews, vec!["<1m", "<10m", "1d"]);
    }

    #[test]
    fn gui_answer_card_sends_ease() {
        let server = MockServer::start();
        let m = server.mock(|when, then| {
            when.method(POST)
                .json_body_partial(r#"{"action":"guiAnswerCard","params":{"ease":3}}"#);
            then.status(200).json_body(json!({"result": true, "error": null}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        assert!(client.gui_answer_card(3).unwrap());
        m.assert();
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test anki::`
Expected: FAIL (methods not on trait).

- [ ] **Step 3: Extend the trait and implementation**

In `src/anki/client.rs`, add the method signatures to `trait AnkiClient`:

```rust
    fn deck_stats(&self) -> Result<Vec<DeckStat>>;
    fn gui_deck_review(&self, name: &str) -> Result<bool>;
    fn gui_current_card(&self) -> Result<Option<CurrentCard>>;
    fn gui_show_answer(&self) -> Result<bool>;
    fn gui_answer_card(&self, ease: u8) -> Result<bool>;
    fn gui_undo(&self) -> Result<bool>;
    fn suspend(&self, card_ids: &[i64]) -> Result<bool>;
    fn media_dir(&self) -> Result<PathBuf>;
```

Add to `impl AnkiClient for HttpAnkiClient`:

```rust
    fn deck_stats(&self) -> Result<Vec<DeckStat>> {
        use std::collections::BTreeMap;
        let names: BTreeMap<String, i64> = self.invoke("deckNamesAndIds", json!({}))?;
        let deck_names: Vec<&String> = names.keys().collect();
        // getDeckStats returns a map keyed by deck id -> stat object.
        let stats: BTreeMap<String, DeckStat> =
            self.invoke("getDeckStats", json!({ "decks": deck_names }))?;
        Ok(stats.into_values().collect())
    }

    fn gui_deck_review(&self, name: &str) -> Result<bool> {
        self.invoke("guiDeckReview", json!({ "name": name }))
    }

    fn gui_current_card(&self) -> Result<Option<CurrentCard>> {
        self.invoke("guiCurrentCard", json!({}))
    }

    fn gui_show_answer(&self) -> Result<bool> {
        self.invoke("guiShowAnswer", json!({}))
    }

    fn gui_answer_card(&self, ease: u8) -> Result<bool> {
        self.invoke("guiAnswerCard", json!({ "ease": ease }))
    }

    fn gui_undo(&self) -> Result<bool> {
        self.invoke("guiUndo", json!({}))
    }

    fn suspend(&self, card_ids: &[i64]) -> Result<bool> {
        self.invoke("suspend", json!({ "cards": card_ids }))
    }

    fn media_dir(&self) -> Result<PathBuf> {
        let p: String = self.invoke("getMediaDirPath", json!({}))?;
        Ok(PathBuf::from(p))
    }
```

Note: `invoke::<Option<CurrentCard>>` deserializes a JSON `null` result into `None` automatically because `serde_json::from_value(Value::Null)` yields `None` for `Option<T>`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test anki::`
Expected: all anki tests PASS.

- [ ] **Step 5: Commit**

```bash
git add src/anki/client.rs
git commit -m "feat(anki): deck stats, gui review flow, and media dir actions"
```

---

### Task 5: Media reference extraction from card HTML

**Files:**
- Create: `src/render/media_refs.rs`
- Modify: `src/render/mod.rs`
- Test: inline `#[cfg(test)]` in `src/render/media_refs.rs`

**Interfaces:**
- Produces:
  - `fn extract_images(html: &str) -> Vec<String>` — filenames from `<img src="…">`
  - `fn extract_audio(html: &str) -> Vec<String>` — filenames from either `[sound:FILE]` tokens or replay-button attributes (`data-file`/`src`) ending in an audio extension.

- [ ] **Step 1: Write the failing tests**

Create `src/render/media_refs.rs`:

```rust
use regex::Regex;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_img_src() {
        let html = r#"<div><img src="cube-ab.svg"> and <img src='x.png'></div>"#;
        assert_eq!(extract_images(html), vec!["cube-ab.svg", "x.png"]);
    }

    #[test]
    fn extracts_sound_tokens() {
        let html = r#"<p>hi [sound:hello.mp3] there</p>"#;
        assert_eq!(extract_audio(html), vec!["hello.mp3"]);
    }

    #[test]
    fn extracts_replay_button_audio() {
        let html = r#"<a class="replay-button" data-file="word.ogg"><svg></svg></a>"#;
        assert_eq!(extract_audio(html), vec!["word.ogg"]);
    }

    #[test]
    fn ignores_non_audio_src() {
        let html = r#"<img src="pic.jpg"><a data-file="clip.mp3"></a>"#;
        assert_eq!(extract_audio(html), vec!["clip.mp3"]);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test render::media_refs`
Expected: FAIL (functions not defined).

- [ ] **Step 3: Implement the extractors**

Add to `src/render/media_refs.rs` (above tests):

```rust
pub fn extract_images(html: &str) -> Vec<String> {
    let re = Regex::new(r#"<img[^>]*\ssrc\s*=\s*["']([^"']+)["']"#).unwrap();
    re.captures_iter(html)
        .map(|c| c[1].to_string())
        .collect()
}

pub fn extract_audio(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    // [sound:FILE] tokens (raw Anki media syntax)
    let sound = Regex::new(r"\[sound:([^\]]+)\]").unwrap();
    for c in sound.captures_iter(html) {
        out.push(c[1].to_string());
    }
    // replay button attributes pointing at audio files
    let attr = Regex::new(r#"(?:data-file|src)\s*=\s*["']([^"']+\.(?:mp3|ogg|wav|m4a|flac))["']"#).unwrap();
    for c in attr.captures_iter(html) {
        let f = c[1].to_string();
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}
```

Add to `src/render/mod.rs`:

```rust
//! Card HTML rendering.
pub mod media_refs;
pub use media_refs::{extract_audio, extract_images};
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test render::media_refs`
Expected: all four PASS.

- [ ] **Step 5: Commit**

```bash
git add src/render/
git commit -m "feat(render): extract image and audio references from card HTML"
```

---

### Task 6: HTML → styled text (inline formatting, blocks, cloze, lists, links)

**Files:**
- Create: `src/render/theme.rs`, `src/render/html.rs`
- Modify: `src/render/mod.rs`
- Test: inline `#[cfg(test)]` in `src/render/html.rs`

**Interfaces:**
- Consumes: `extract_images`, `extract_audio` from Task 5.
- Produces:
  - `struct Theme { cloze: Style, code: Style, link: Style, bold: Style, italic: Style }` with `Theme::default()`
  - `struct RenderedSide { text: ratatui::text::Text<'static>, images: Vec<String>, audio: Vec<String> }`
  - `fn render_side(html: &str, theme: &Theme) -> RenderedSide`
  - internal `fn walk(node, ctx)` producing lines (code blocks/tables added in Task 7 will hook into `walk`).

- [ ] **Step 1: Write the failing tests**

Create `src/render/html.rs`:

```rust
use crate::render::media_refs::{extract_audio, extract_images};
use crate::render::theme::Theme;
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use scraper::{Html, Node};

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(side: &RenderedSide) -> String {
        side.text
            .lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn bold_becomes_bold_span() {
        let r = render_side("<b>hi</b>", &Theme::default());
        let span = &r.text.lines[0].spans[0];
        assert_eq!(span.content.as_ref(), "hi");
        assert!(span.style.add_modifier.contains(ratatui::style::Modifier::BOLD));
    }

    #[test]
    fn paragraphs_break_lines() {
        let r = render_side("<p>one</p><p>two</p>", &Theme::default());
        assert_eq!(plain(&r), "one\ntwo");
    }

    #[test]
    fn cloze_span_is_styled_and_kept() {
        let r = render_side(r#"<span class="cloze">[...]</span>"#, &Theme::default());
        assert_eq!(plain(&r), "[...]");
        assert_eq!(r.text.lines[0].spans[0].style.fg, Theme::default().cloze.fg);
    }

    #[test]
    fn list_items_get_bullets() {
        let r = render_side("<ul><li>a</li><li>b</li></ul>", &Theme::default());
        assert_eq!(plain(&r), "• a\n• b");
    }

    #[test]
    fn img_is_stripped_and_recorded() {
        let r = render_side(r#"<p>see <img src="c.svg"></p>"#, &Theme::default());
        assert_eq!(r.images, vec!["c.svg"]);
        assert!(!plain(&r).contains("img"));
    }
}
```

- [ ] **Step 2: Create the theme**

Create `src/render/theme.rs`:

```rust
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone)]
pub struct Theme {
    pub cloze: Style,
    pub code: Style,
    pub link: Style,
    pub bold: Style,
    pub italic: Style,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            cloze: Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            code: Style::default().fg(Color::Rgb(220, 220, 170)),
            link: Style::default().fg(Color::Blue).add_modifier(Modifier::UNDERLINED),
            bold: Style::default().add_modifier(Modifier::BOLD),
            italic: Style::default().add_modifier(Modifier::ITALIC),
        }
    }
}
```

- [ ] **Step 3: Run tests to verify they fail**

Run: `cargo test render::html`
Expected: FAIL (`render_side` / `RenderedSide` not defined).

- [ ] **Step 4: Implement the HTML walker**

Add to `src/render/html.rs` (above tests):

```rust
pub struct RenderedSide {
    pub text: Text<'static>,
    pub images: Vec<String>,
    pub audio: Vec<String>,
}

struct Ctx<'a> {
    theme: &'a Theme,
    lines: Vec<Line<'static>>,
    current: Vec<Span<'static>>,
}

impl<'a> Ctx<'a> {
    fn push_span(&mut self, text: &str, style: Style) {
        if !text.is_empty() {
            self.current.push(Span::styled(text.to_string(), style));
        }
    }
    fn break_line(&mut self) {
        let spans = std::mem::take(&mut self.current);
        self.lines.push(Line::from(spans));
    }
    fn ensure_block_break(&mut self) {
        if !self.current.is_empty() {
            self.break_line();
        }
    }
}

pub fn render_side(html: &str, theme: &Theme) -> RenderedSide {
    let images = extract_images(html);
    let audio = extract_audio(html);

    let fragment = Html::parse_fragment(html);
    let mut ctx = Ctx { theme, lines: Vec::new(), current: Vec::new() };
    let root = fragment.tree.root();
    for child in root.children() {
        walk(child, Style::default(), &mut ctx);
    }
    ctx.ensure_block_break();
    if ctx.lines.is_empty() {
        ctx.lines.push(Line::default());
    }

    RenderedSide { text: Text::from(ctx.lines), images, audio }
}

fn walk(node: ego_tree::NodeRef<Node>, style: Style, ctx: &mut Ctx) {
    match node.value() {
        Node::Text(t) => {
            let collapsed = collapse_ws(t);
            ctx.push_span(&collapsed, style);
        }
        Node::Element(el) => {
            let name = el.name();
            let class = el.attr("class").unwrap_or("");
            match name {
                "br" => ctx.break_line(),
                "p" | "div" | "table" | "tr" | "h1" | "h2" | "h3" => {
                    ctx.ensure_block_break();
                    for c in node.children() {
                        walk(c, style, ctx);
                    }
                    ctx.ensure_block_break();
                }
                "li" => {
                    ctx.ensure_block_break();
                    ctx.push_span("• ", style);
                    for c in node.children() {
                        walk(c, style, ctx);
                    }
                    ctx.ensure_block_break();
                }
                "img" => { /* stripped; recorded via extract_images */ }
                "b" | "strong" => descend(node, style.patch(ctx.theme.bold), ctx),
                "i" | "em" => descend(node, style.patch(ctx.theme.italic), ctx),
                "a" => descend(node, style.patch(ctx.theme.link), ctx),
                "code" | "pre" => descend(node, style.patch(ctx.theme.code), ctx),
                _ if class.split_whitespace().any(|c| c == "cloze") => {
                    descend(node, style.patch(ctx.theme.cloze), ctx)
                }
                _ => descend(node, style, ctx),
            }
        }
        _ => {}
    }
}

fn descend(node: ego_tree::NodeRef<Node>, style: Style, ctx: &mut Ctx) {
    for c in node.children() {
        walk(c, style, ctx);
    }
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::new();
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}
```

Add `ego-tree` (re-used by scraper) so `NodeRef` is nameable:

```bash
cargo add ego-tree
```

Update `src/render/mod.rs`:

```rust
//! Card HTML rendering.
pub mod html;
pub mod media_refs;
pub mod theme;

pub use html::{render_side, RenderedSide};
pub use media_refs::{extract_audio, extract_images};
pub use theme::Theme;
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test render::html`
Expected: all five PASS.

- [ ] **Step 6: Commit**

```bash
git add src/render/ Cargo.toml Cargo.lock
git commit -m "feat(render): HTML to styled ratatui text with cloze, lists, links"
```

---

### Task 7: Code-block syntax highlighting and table rendering

**Files:**
- Create: `src/render/code.rs`
- Modify: `src/render/html.rs` (hook `<pre>` into code highlighting; hook `<table>` into a grid), `src/render/mod.rs`
- Test: inline `#[cfg(test)]` in `src/render/code.rs`

**Interfaces:**
- Consumes: `Theme` from Task 6.
- Produces:
  - `struct Highlighter { … }` with `Highlighter::new(default_language: &str) -> Highlighter`
  - `fn highlight(&self, code: &str, language: Option<&str>) -> Vec<Line<'static>>`

- [ ] **Step 1: Write the failing tests**

Create `src/render/code.rs`:

```rust
use ratatui::text::Line;
use syntect::easy::HighlightLines;
use syntect::highlighting::{Style as SynStyle, ThemeSet};
use syntect::parsing::SyntaxSet;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_preserves_text_and_lines() {
        let h = Highlighter::new("JavaScript");
        let lines = h.highlight("const a = 1;\nconst b = 2;", None);
        assert_eq!(lines.len(), 2);
        let first: String = lines[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(first.trim_end(), "const a = 1;");
    }

    #[test]
    fn unknown_language_falls_back_to_default() {
        let h = Highlighter::new("JavaScript");
        // language "nope" is unknown; must not panic, still returns the line
        let lines = h.highlight("x = 1", Some("nope"));
        assert_eq!(lines.len(), 1);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test render::code`
Expected: FAIL (`Highlighter` not defined).

- [ ] **Step 3: Implement the highlighter**

Add to `src/render/code.rs` (above tests):

```rust
use ratatui::style::{Color, Style};
use ratatui::text::Span;

pub struct Highlighter {
    syntaxes: SyntaxSet,
    themes: ThemeSet,
    default_language: String,
}

impl Highlighter {
    pub fn new(default_language: &str) -> Highlighter {
        Highlighter {
            syntaxes: SyntaxSet::load_defaults_newlines(),
            themes: ThemeSet::load_defaults(),
            default_language: default_language.to_string(),
        }
    }

    pub fn highlight(&self, code: &str, language: Option<&str>) -> Vec<Line<'static>> {
        let syntax = language
            .and_then(|l| self.syntaxes.find_syntax_by_token(l))
            .or_else(|| self.syntaxes.find_syntax_by_name(&self.default_language))
            .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text());
        let theme = &self.themes.themes["base16-ocean.dark"];
        let mut hl = HighlightLines::new(syntax, theme);

        let mut out = Vec::new();
        for line in code.split_inclusive('\n') {
            let ranges = hl
                .highlight_line(line, &self.syntaxes)
                .unwrap_or_default();
            let spans: Vec<Span<'static>> = ranges
                .into_iter()
                .map(|(sty, text)| {
                    Span::styled(text.trim_end_matches('\n').to_string(), to_ratatui(sty))
                })
                .collect();
            out.push(Line::from(spans));
        }
        if out.is_empty() {
            out.push(Line::default());
        }
        out
    }
}

fn to_ratatui(s: SynStyle) -> Style {
    Style::default().fg(Color::Rgb(s.foreground.r, s.foreground.g, s.foreground.b))
}
```

Add `src/render/code.rs` to the module tree in `src/render/mod.rs`:

```rust
pub mod code;
pub use code::Highlighter;
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test render::code`
Expected: both PASS.

- [ ] **Step 5: Hook code + tables into the walker**

`render_side` needs the highlighter and a table renderer. Change its signature to accept a `Highlighter` and update Task 6 callers accordingly.

In `src/render/html.rs`, change the signature and pre-render `<pre>`/`<table>` before walking. Replace the `render_side` signature and the `"code" | "pre"` and `"table"` arms:

```rust
pub fn render_side(html: &str, theme: &Theme, hl: &crate::render::code::Highlighter) -> RenderedSide {
```

Store `hl` in `Ctx` (add field `hl: &'a crate::render::code::Highlighter`) and initialize it in `render_side`. Then replace the `<pre>` handling: when encountering `pre`, collect its text content and emit highlighted lines:

```rust
                "pre" => {
                    ctx.ensure_block_break();
                    let code_text = node_text(node);
                    let lang = el.attr("class").and_then(language_from_class);
                    for line in ctx.hl.highlight(&code_text, lang) {
                        ctx.lines.push(line);
                    }
                }
                "table" => {
                    ctx.ensure_block_break();
                    for line in render_table(node) {
                        ctx.lines.push(line);
                    }
                }
```

Add these helpers to `src/render/html.rs`:

```rust
fn node_text(node: ego_tree::NodeRef<Node>) -> String {
    let mut s = String::new();
    for n in node.descendants() {
        if let Node::Text(t) = n.value() {
            s.push_str(t);
        }
    }
    s
}

fn language_from_class(class: &str) -> Option<&str> {
    class.split_whitespace().find_map(|c| c.strip_prefix("language-"))
}

fn render_table(node: ego_tree::NodeRef<Node>) -> Vec<Line<'static>> {
    use comfy_table::Table;
    let mut table = Table::new();
    table.load_preset(comfy_table::presets::UTF8_FULL);
    for tr in node.descendants().filter(|n| matches!(n.value(), Node::Element(e) if e.name() == "tr")) {
        let cells: Vec<String> = tr
            .children()
            .filter(|n| matches!(n.value(), Node::Element(e) if e.name() == "td" || e.name() == "th"))
            .map(node_text)
            .collect();
        if !cells.is_empty() {
            table.add_row(cells);
        }
    }
    table
        .to_string()
        .lines()
        .map(|l| Line::from(l.to_string()))
        .collect()
}
```

Note: because `<table>` is now handled explicitly, remove `"table"` and `"tr"` from the generic block arm in Task 6's `match` so rows are not double-emitted.

- [ ] **Step 6: Update the Task 6 tests for the new signature**

The five tests in `src/render/html.rs` now need a highlighter. Add a helper and update each `render_side(...)` call:

```rust
    fn hl() -> crate::render::code::Highlighter {
        crate::render::code::Highlighter::new("JavaScript")
    }
    // e.g. render_side("<b>hi</b>", &Theme::default(), &hl())
```

- [ ] **Step 7: Run tests to verify everything passes**

Run: `cargo test render::`
Expected: all render tests PASS.

- [ ] **Step 8: Commit**

```bash
git add src/render/ Cargo.toml Cargo.lock
git commit -m "feat(render): syntax-highlighted code blocks and table rendering"
```

---

### Task 8: Media loading (SVG rasterization, image decode, audio playback)

**Files:**
- Create: `src/media/images.rs`, `src/media/audio.rs`
- Modify: `src/media/mod.rs`
- Test: inline `#[cfg(test)]` in `src/media/images.rs` and `src/media/audio.rs`

**Interfaces:**
- Produces:
  - `fn load_image(media_dir: &Path, filename: &str) -> Result<image::DynamicImage>` (rasterizes `.svg` via resvg, else decodes with `image`)
  - `fn mpv_args(path: &Path) -> Vec<String>`
  - `struct AudioPlayer { child: Option<std::process::Child> }` with `AudioPlayer::new()`, `fn play(&mut self, path: &Path) -> Result<()>`, `fn stop(&mut self)`

- [ ] **Step 1: Write the failing image test**

Create `src/media/images.rs`:

```rust
use crate::error::{Error, Result};
use std::path::Path;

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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test media::images`
Expected: FAIL (`load_image` not defined).

- [ ] **Step 3: Implement image loading**

Add to `src/media/images.rs` (above tests):

```rust
use image::DynamicImage;

pub fn load_image(media_dir: &Path, filename: &str) -> Result<DynamicImage> {
    let path = media_dir.join(filename);
    if !path.exists() {
        return Err(Error::Media(format!("missing media file: {filename}")));
    }
    if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("svg")) == Some(true) {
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
    let mut opt = usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_data(&data, &opt)
        .map_err(|e| Error::Media(format!("svg parse: {e}")))?;
    let size = tree.size().to_int_size();
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())
        .ok_or_else(|| Error::Media("zero-sized svg".into()))?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    let rgba = image::RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.data().to_vec())
        .ok_or_else(|| Error::Media("pixmap to image".into()))?;
    Ok(DynamicImage::ImageRgba8(rgba))
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test media::images`
Expected: both PASS.

- [ ] **Step 5: Write the failing audio test**

Create `src/media/audio.rs`:

```rust
use crate::error::Result;
use std::path::{Path, PathBuf};
use std::process::Child;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpv_args_are_headless() {
        let args = mpv_args(Path::new("/media/word.mp3"));
        assert!(args.contains(&"--no-video".to_string()));
        assert!(args.iter().any(|a| a == "/media/word.mp3"));
    }
}
```

- [ ] **Step 6: Run test to verify it fails**

Run: `cargo test media::audio`
Expected: FAIL (`mpv_args` not defined).

- [ ] **Step 7: Implement the audio player**

Add to `src/media/audio.rs` (above tests):

```rust
pub fn mpv_args(path: &Path) -> Vec<String> {
    vec![
        "--no-video".to_string(),
        "--really-quiet".to_string(),
        "--no-terminal".to_string(),
        path.to_string_lossy().to_string(),
    ]
}

pub struct AudioPlayer {
    child: Option<Child>,
}

impl AudioPlayer {
    pub fn new() -> AudioPlayer {
        AudioPlayer { child: None }
    }

    pub fn play(&mut self, path: &Path) -> Result<()> {
        self.stop();
        let child = std::process::Command::new("mpv")
            .args(mpv_args(path))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        self.child = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn play_all(&mut self, dir: &Path, files: &[String]) {
        // Best-effort: play the first available file for the side.
        if let Some(first) = files.first() {
            let _ = self.play(&dir.join(first));
        }
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}
```

- [ ] **Step 8: Wire the media module**

Replace `src/media/mod.rs`:

```rust
//! Media resolution: images (incl. SVG rasterization) and audio playback.
pub mod audio;
pub mod images;

pub use audio::{mpv_args, AudioPlayer};
pub use images::load_image;
```

- [ ] **Step 9: Run tests to verify they pass**

Run: `cargo test media::`
Expected: all media tests PASS.

- [ ] **Step 10: Commit**

```bash
git add src/media/
git commit -m "feat(media): SVG rasterization, image decode, and mpv audio playback"
```

---

### Task 9: App state machine

**Files:**
- Create: `src/app/state.rs`, `src/app/fake.rs` (test-only fake client)
- Modify: `src/app/mod.rs`
- Test: inline `#[cfg(test)]` in `src/app/state.rs`

**Interfaces:**
- Consumes: `AnkiClient`, `CurrentCard`, `DeckStat` (Task 3/4); `render_side`, `RenderedSide`, `Theme`, `Highlighter` (Task 6/7); `AudioPlayer` (Task 8); `Config`, `Action` (Task 2).
- Produces:
  - `enum Side { Front, Back }`
  - `struct PickerEntry { label: String, decks: Vec<String> }` (an entry is either one deck or the "All due" multi-deck set)
  - `enum Screen { Picker { entries: Vec<PickerEntry>, selected: usize }, Review { card: CurrentCard, side: Side, front: RenderedSide, back: Option<RenderedSide> }, Done { reviewed: u32 }, Error { message: String } }`
  - `struct App<C: AnkiClient> { … , pub screen: Screen, pub reviewed: u32, pub scroll: u16 }`
  - `App::new(client, config, media_dir) -> App`
  - `App::start(&mut self) -> Result<()>` (loads deck stats → Picker)
  - `App::handle(&mut self, action: Action) -> Result<()>` (mutates screen; grading/undo/suspend/reveal)
  - `App::should_quit(&self) -> bool`

- [ ] **Step 1: Write the failing tests with a fake client**

Create `src/app/fake.rs`:

```rust
#![cfg(test)]
use crate::anki::{AnkiClient, CurrentCard, DeckStat};
use crate::error::Result;
use std::cell::RefCell;
use std::path::PathBuf;

/// Scripted fake: `queue` holds the sequence guiCurrentCard should return.
pub struct FakeClient {
    pub decks: Vec<DeckStat>,
    pub queue: RefCell<Vec<Option<CurrentCard>>>,
    pub answered: RefCell<Vec<u8>>,
    pub reviews_started: RefCell<Vec<String>>,
}

impl FakeClient {
    pub fn new(decks: Vec<DeckStat>, queue: Vec<Option<CurrentCard>>) -> Self {
        FakeClient {
            decks,
            queue: RefCell::new(queue),
            answered: RefCell::new(vec![]),
            reviews_started: RefCell::new(vec![]),
        }
    }
}

fn card(id: i64) -> CurrentCard {
    CurrentCard {
        card_id: id,
        question: format!("<p>Q{id}</p>"),
        answer: format!("<p>A{id}</p>"),
        deck_name: "Deck".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
    }
}

pub fn some_card(id: i64) -> Option<CurrentCard> {
    Some(card(id))
}

impl AnkiClient for FakeClient {
    fn version(&self) -> Result<u32> { Ok(6) }
    fn deck_stats(&self) -> Result<Vec<DeckStat>> { Ok(self.decks.clone()) }
    fn gui_deck_review(&self, name: &str) -> Result<bool> {
        self.reviews_started.borrow_mut().push(name.to_string());
        Ok(true)
    }
    fn gui_current_card(&self) -> Result<Option<CurrentCard>> {
        let mut q = self.queue.borrow_mut();
        if q.is_empty() { Ok(None) } else { Ok(q.remove(0)) }
    }
    fn gui_show_answer(&self) -> Result<bool> { Ok(true) }
    fn gui_answer_card(&self, ease: u8) -> Result<bool> {
        self.answered.borrow_mut().push(ease);
        Ok(true)
    }
    fn gui_undo(&self) -> Result<bool> { Ok(true) }
    fn suspend(&self, _card_ids: &[i64]) -> Result<bool> { Ok(true) }
    fn media_dir(&self) -> Result<PathBuf> { Ok(PathBuf::from("/tmp")) }
}
```

Add the tests to `src/app/state.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{some_card, FakeClient};
    use crate::config::{Action, Config};

    fn deck(name: &str, review: u32) -> DeckStat {
        DeckStat { name: name.into(), new_count: 0, learn_count: 0, review_count: review }
    }

    fn app_with(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
        let client = FakeClient::new(vec![deck("Spanish", 3)], queue);
        let mut app = App::new(client, Config::default(), std::path::PathBuf::from("/tmp"));
        app.start().unwrap();
        app
    }

    #[test]
    fn start_lands_on_picker_with_all_due_entry() {
        let app = app_with(vec![]);
        match &app.screen {
            Screen::Picker { entries, .. } => {
                assert_eq!(entries[0].label, "All due");
                assert!(entries.iter().any(|e| e.label.contains("Spanish")));
            }
            other => panic!("expected picker, got {other:?}"),
        }
    }

    #[test]
    fn selecting_a_deck_enters_review_front() {
        let mut app = app_with(vec![some_card(1)]);
        // move selection to the Spanish entry (index 1) and reveal-select
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // Reveal acts as "select" on the picker
        match &app.screen {
            Screen::Review { side, card, .. } => {
                assert_eq!(*side, Side::Front);
                assert_eq!(card.card_id, 1);
            }
            other => panic!("expected review, got {other:?}"),
        }
    }

    #[test]
    fn reveal_then_grade_advances_and_counts() {
        let mut app = app_with(vec![some_card(1), some_card(2)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck
        app.handle(Action::Reveal).unwrap(); // reveal answer
        assert!(matches!(app.screen, Screen::Review { side: Side::Back, .. }));
        app.handle(Action::Grade(3)).unwrap(); // grade Good -> next card
        match &app.screen {
            Screen::Review { card, side, .. } => {
                assert_eq!(card.card_id, 2);
                assert_eq!(*side, Side::Front);
            }
            other => panic!("expected next card, got {other:?}"),
        }
        assert_eq!(app.reviewed, 1);
    }

    #[test]
    fn grading_last_card_goes_to_done() {
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select
        app.handle(Action::Reveal).unwrap(); // reveal
        app.handle(Action::Grade(4)).unwrap(); // grade -> no more cards
        match app.screen {
            Screen::Done { reviewed } => assert_eq!(reviewed, 1),
            other => panic!("expected done, got {other:?}"),
        }
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test app::`
Expected: FAIL (types not defined).

- [ ] **Step 3: Implement the state machine**

Create `src/app/state.rs` (above the tests):

```rust
use crate::anki::{AnkiClient, CurrentCard, DeckStat};
use crate::config::{Action, Config};
use crate::error::Result;
use crate::media::AudioPlayer;
use crate::render::{render_side, Highlighter, RenderedSide, Theme};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Side {
    Front,
    Back,
}

#[derive(Debug, Clone)]
pub struct PickerEntry {
    pub label: String,
    pub decks: Vec<String>,
}

pub enum Screen {
    Picker { entries: Vec<PickerEntry>, selected: usize },
    Review { card: CurrentCard, side: Side, front: RenderedSide, back: Option<RenderedSide> },
    Done { reviewed: u32 },
    Error { message: String },
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Screen::Picker { entries, selected } => {
                write!(f, "Picker({} entries, sel={selected})", entries.len())
            }
            Screen::Review { card, side, .. } => write!(f, "Review(card={}, {side:?})", card.card_id),
            Screen::Done { reviewed } => write!(f, "Done({reviewed})"),
            Screen::Error { message } => write!(f, "Error({message})"),
        }
    }
}

pub struct App<C: AnkiClient> {
    client: C,
    config: Config,
    media_dir: PathBuf,
    theme: Theme,
    highlighter: Highlighter,
    audio: AudioPlayer,
    deck_queue: Vec<String>,
    quit: bool,
    pub screen: Screen,
    pub reviewed: u32,
    pub scroll: u16,
}

impl<C: AnkiClient> App<C> {
    pub fn new(client: C, config: Config, media_dir: PathBuf) -> App<C> {
        let highlighter = Highlighter::new(&config.default_code_language);
        App {
            client,
            config,
            media_dir,
            theme: Theme::default(),
            highlighter,
            audio: AudioPlayer::new(),
            deck_queue: Vec::new(),
            quit: false,
            screen: Screen::Done { reviewed: 0 }, // replaced by start()
            reviewed: 0,
            scroll: 0,
        }
    }

    pub fn should_quit(&self) -> bool {
        self.quit
    }

    pub fn start(&mut self) -> Result<()> {
        let stats = self.client.deck_stats()?;
        let mut top: Vec<&DeckStat> = stats
            .iter()
            .filter(|d| !d.name.contains("::") && d.total() > 0)
            .collect();
        top.sort_by(|a, b| a.name.cmp(&b.name));

        let mut entries = Vec::new();
        let all_due: Vec<String> = top.iter().map(|d| d.name.clone()).collect();
        if !all_due.is_empty() {
            entries.push(PickerEntry { label: "All due".to_string(), decks: all_due });
        }
        for d in top {
            entries.push(PickerEntry {
                label: format!("{}  ({} due)", d.name, d.total()),
                decks: vec![d.name.clone()],
            });
        }
        self.screen = Screen::Picker { entries, selected: 0 };
        Ok(())
    }

    pub fn handle(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Quit => self.quit = true,
            _ => match &self.screen {
                Screen::Picker { .. } => self.handle_picker(action)?,
                Screen::Review { .. } => self.handle_review(action)?,
                Screen::Done { .. } | Screen::Error { .. } => {
                    if matches!(action, Action::Reveal) {
                        self.quit = true;
                    }
                }
            },
        }
        Ok(())
    }

    fn handle_picker(&mut self, action: Action) -> Result<()> {
        if let Screen::Picker { entries, selected } = &mut self.screen {
            match action {
                Action::ScrollDown => *selected = (*selected + 1).min(entries.len().saturating_sub(1)),
                Action::ScrollUp => *selected = selected.saturating_sub(1),
                Action::Reveal => {
                    self.deck_queue = entries[*selected].decks.clone();
                    self.deck_queue.reverse(); // pop from the back
                    self.advance_deck_or_finish()?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Starts reviewing the next deck in the queue and loads its first card,
    /// or transitions to Done when the queue is exhausted.
    fn advance_deck_or_finish(&mut self) -> Result<()> {
        while let Some(deck) = self.deck_queue.pop() {
            self.client.gui_deck_review(&deck)?;
            if let Some(card) = self.client.gui_current_card()? {
                self.enter_front(card);
                return Ok(());
            }
        }
        self.audio.stop();
        self.screen = Screen::Done { reviewed: self.reviewed };
        Ok(())
    }

    fn enter_front(&mut self, card: CurrentCard) {
        self.scroll = 0;
        let front = render_side(&card.question, &self.theme, &self.highlighter);
        if self.config.autoplay {
            self.audio.play_all(&self.media_dir, &front.audio);
        }
        self.screen = Screen::Review { card, side: Side::Front, front, back: None };
    }

    fn handle_review(&mut self, action: Action) -> Result<()> {
        match action {
            Action::ScrollDown => self.scroll = self.scroll.saturating_add(1),
            Action::ScrollUp => self.scroll = self.scroll.saturating_sub(1),
            Action::Replay => {
                if let Screen::Review { side, front, back, .. } = &self.screen {
                    let files = match (side, back) {
                        (Side::Back, Some(b)) => &b.audio,
                        _ => &front.audio,
                    };
                    self.audio.play_all(&self.media_dir, &files.clone());
                }
            }
            Action::Reveal => self.reveal()?,
            Action::Grade(ease) => self.grade(ease)?,
            Action::Suspend => {
                if let Screen::Review { card, .. } = &self.screen {
                    let id = card.card_id;
                    self.client.suspend(&[id])?;
                    self.grade_advance()?;
                }
            }
            Action::Undo => {
                self.client.gui_undo()?;
                if let Some(card) = self.client.gui_current_card()? {
                    self.enter_front(card);
                }
            }
            Action::Quit => self.quit = true,
        }
        Ok(())
    }

    fn reveal(&mut self) -> Result<()> {
        if let Screen::Review { side: Side::Front, .. } = &self.screen {
            self.client.gui_show_answer()?;
            // Re-fetch to get the answer-side rendered HTML + buttons/intervals.
            if let Some(card) = self.client.gui_current_card()? {
                let back = render_side(&card.answer, &self.theme, &self.highlighter);
                let front_audio: Vec<String> =
                    if let Screen::Review { front, .. } = &self.screen { front.audio.clone() } else { vec![] };
                let back_only: Vec<String> =
                    back.audio.iter().filter(|a| !front_audio.contains(a)).cloned().collect();
                if self.config.autoplay && !back_only.is_empty() {
                    self.audio.play_all(&self.media_dir, &back_only);
                }
                if let Screen::Review { side, back: b, card: c, .. } = &mut self.screen {
                    *side = Side::Back;
                    *b = Some(back);
                    *c = card;
                }
            }
        }
        Ok(())
    }

    fn grade(&mut self, ease: u8) -> Result<()> {
        if let Screen::Review { side: Side::Back, .. } = &self.screen {
            self.client.gui_answer_card(ease)?;
            self.grade_advance()?;
        }
        Ok(())
    }

    fn grade_advance(&mut self) -> Result<()> {
        self.reviewed += 1;
        if let Some(card) = self.client.gui_current_card()? {
            self.enter_front(card);
        } else {
            self.advance_deck_or_finish()?;
        }
        Ok(())
    }
}
```

- [ ] **Step 4: Wire the app module**

Replace `src/app/mod.rs`:

```rust
//! Application state machine.
pub mod state;

#[cfg(test)]
mod fake;

pub use state::{App, PickerEntry, Screen, Side};
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test app::`
Expected: all four state-machine tests PASS.

- [ ] **Step 6: Commit**

```bash
git add src/app/
git commit -m "feat(app): review state machine driven by AnkiClient trait"
```

---

### Task 10: UI rendering

**Files:**
- Create: `src/ui/draw.rs`
- Modify: `src/ui/mod.rs`
- Test: inline `#[cfg(test)]` in `src/ui/draw.rs` (ratatui `TestBackend`)

**Interfaces:**
- Consumes: `App`, `Screen`, `Side`, `PickerEntry` (Task 9).
- Produces: `fn draw<C: AnkiClient>(frame: &mut ratatui::Frame, app: &mut App<C>)` and `fn image_area_and_body(area: Rect) -> (Rect, Rect)` helper.
- Image rendering hook: `App` gains a public `pub image: Option<ratatui_image::protocol::StatefulProtocol>` field and `pub picker: Option<ratatui_image::picker::Picker>` — set by Task 11; `draw` renders the image only when both are present.

- [ ] **Step 1: Add the image fields to `App`**

In `src/app/state.rs`, add to `struct App<C>`:

```rust
    pub image: Option<ratatui_image::protocol::StatefulProtocol>,
    pub picker: Option<ratatui_image::picker::Picker>,
```

Initialize both to `None` in `App::new`. In `enter_front`, after computing `front`, load the first image if a picker is present:

```rust
        self.image = None;
        if let (Some(picker), Some(file)) = (self.picker.as_mut(), front.images.first()) {
            if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                self.image = Some(picker.new_resize_protocol(img));
            }
        }
```

Do the equivalent in `reveal()` after computing `back` (load `back.images.first()`), so the answer's image shows.

- [ ] **Step 2: Write the failing UI tests**

Create `src/ui/draw.rs`:

```rust
use crate::anki::AnkiClient;
use crate::app::{App, Screen, Side};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{some_card, FakeClient};
    use crate::anki::DeckStat;
    use crate::config::{Action, Config};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn buffer_text(t: &Terminal<TestBackend>) -> String {
        t.backend().buffer().content().iter().map(|c| c.symbol()).collect()
    }

    fn app(queue: Vec<Option<crate::anki::CurrentCard>>) -> App<FakeClient> {
        let decks = vec![DeckStat { name: "Spanish".into(), new_count: 0, learn_count: 0, review_count: 3 }];
        let mut a = App::new(FakeClient::new(decks, queue), Config::default(), std::path::PathBuf::from("/tmp"));
        a.start().unwrap();
        a
    }

    #[test]
    fn picker_lists_deck_names() {
        let mut a = app(vec![]);
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("All due"));
        assert!(text.contains("Spanish"));
    }

    #[test]
    fn review_footer_shows_interval_labels() {
        let mut a = app(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck
        a.handle(Action::Reveal).unwrap(); // reveal answer
        let mut term = Terminal::new(TestBackend::new(80, 16)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("Again"));
        assert!(text.contains("Good"));
    }
}
```

- [ ] **Step 3: Run tests to verify they fail**

Run: `cargo test ui::`
Expected: FAIL (`draw` not defined).

- [ ] **Step 4: Implement `draw`**

Add to `src/ui/draw.rs` (above tests):

```rust
pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    match &app.screen {
        Screen::Picker { .. } => draw_picker(frame, app, area),
        Screen::Review { .. } => draw_review(frame, app, area),
        Screen::Done { reviewed } => {
            let msg = format!("Done — {reviewed} cards reviewed.\n\nPress space or q to exit.");
            frame.render_widget(Paragraph::new(msg).block(bordered("tanki")), area);
        }
        Screen::Error { message } => {
            let p = Paragraph::new(message.clone()).wrap(Wrap { trim: false }).block(bordered("Error"));
            frame.render_widget(p, area);
        }
    }
}

fn bordered(title: &str) -> Block<'_> {
    Block::default().borders(Borders::ALL).title(title.to_string())
}

fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect) {
    if let Screen::Picker { entries, selected } = &app.screen {
        let items: Vec<ListItem> = entries.iter().map(|e| ListItem::new(e.label.clone())).collect();
        let list = List::new(items)
            .block(bordered("Pick a deck  (j/k move · space select · q quit)"))
            .highlight_style(Style::default().reversed());
        let mut state = ListState::default();
        state.select(Some(*selected));
        frame.render_stateful_widget(list, area, &mut state);
    }
}

fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(3), Constraint::Length(3)])
        .split(area);

    // Header
    if let Screen::Review { card, side, .. } = &app.screen {
        let hint = match side {
            Side::Front => "space: reveal",
            Side::Back => "1 Again · 2 Hard · 3 Good · 4 Easy",
        };
        let header = Line::from(format!(" {}  —  reviewed {}   [{hint}]", card.deck_name, app.reviewed));
        frame.render_widget(Paragraph::new(header).style(Style::default().reversed()), chunks[0]);
    }

    // Body: text on the left, image (if any) on the right.
    let body = chunks[1];
    let (text_area, image_area) = if app.image.is_some() {
        let split = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(body);
        (split[0], Some(split[1]))
    } else {
        (body, None)
    };

    let text: Text = match &app.screen {
        Screen::Review { side: Side::Front, front, .. } => front.text.clone(),
        Screen::Review { side: Side::Back, back: Some(b), .. } => b.text.clone(),
        Screen::Review { front, .. } => front.text.clone(),
        _ => Text::default(),
    };
    let para = Paragraph::new(text).wrap(Wrap { trim: false }).scroll((app.scroll, 0)).block(bordered(""));
    frame.render_widget(para, text_area);

    if let (Some(img_area), Some(proto)) = (image_area, app.image.as_mut()) {
        let widget = ratatui_image::StatefulImage::new();
        frame.render_stateful_widget(widget, img_area, proto);
    }

    // Footer: grade buttons + next intervals (Back only).
    if let Screen::Review { side: Side::Back, card, .. } = &app.screen {
        let labels = ["Again", "Hard", "Good", "Easy"];
        let mut spans: Vec<Line> = Vec::new();
        for (i, label) in labels.iter().enumerate() {
            let interval = card.next_reviews.get(i).cloned().unwrap_or_default();
            spans.push(Line::from(format!(" [{}] {label} {interval} ", i + 1)));
        }
        let footer = Paragraph::new(spans).block(bordered("grade"));
        frame.render_widget(footer, chunks[2]);
    } else {
        frame.render_widget(Paragraph::new(" space: show answer ").block(bordered("")), chunks[2]);
    }
}
```

- [ ] **Step 5: Wire the ui module**

Replace `src/ui/mod.rs`:

```rust
//! Terminal rendering.
pub mod draw;
pub use draw::draw;
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cargo test ui::`
Expected: both UI tests PASS.

- [ ] **Step 7: Commit**

```bash
git add src/app/state.rs src/ui/
git commit -m "feat(ui): picker, review body with image pane, and grade footer"
```

---

### Task 11: Terminal wiring, preflight, and event loop

**Files:**
- Create: `src/run.rs`
- Modify: `src/lib.rs` (add `pub mod run;`), `src/main.rs`
- Test: inline `#[cfg(test)]` in `src/run.rs` (preflight only)

**Interfaces:**
- Consumes: everything above.
- Produces:
  - `fn preflight<C: AnkiClient>(client: &C) -> Result<PathBuf>` (checks `version`, returns media dir) — testable.
  - `fn run() -> Result<()>` — sets up crossterm, builds the real client, runs the loop, restores the terminal.

- [ ] **Step 1: Write the failing preflight test**

Create `src/run.rs`:

```rust
use crate::anki::AnkiClient;
use crate::app::App;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::ui::draw;
use std::path::PathBuf;
use std::time::Duration;

pub fn preflight<C: AnkiClient>(client: &C) -> Result<PathBuf> {
    let v = client.version()?;
    if v < 6 {
        return Err(Error::BadResponse(format!("AnkiConnect version {v} < 6")));
    }
    client.media_dir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::FakeClient;

    #[test]
    fn preflight_returns_media_dir() {
        let client = FakeClient::new(vec![], vec![]);
        let dir = preflight(&client).unwrap();
        assert_eq!(dir, PathBuf::from("/tmp"));
    }
}
```

Note: make `FakeClient` visible to `run.rs` tests by changing `src/app/mod.rs`'s `#[cfg(test)] mod fake;` to `#[cfg(test)] pub mod fake;`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test run::`
Expected: FAIL (`preflight` / module not wired).

- [ ] **Step 3: Implement `run` and the event loop**

Add to `src/run.rs` (above tests):

```rust
use crate::anki::HttpAnkiClient;
use crossterm::event::{self, Event};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::execute;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use ratatui_image::picker::Picker;

pub fn run() -> Result<()> {
    let config = Config::load()?;
    let client = HttpAnkiClient::new(config.anki_url.clone());

    let media_dir = match preflight(&client) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("tanki: {e}");
            eprintln!("Start Anki (with the AnkiConnect add-on) and try again.");
            return Err(e);
        }
    };

    // Detect the terminal graphics protocol before entering the alt screen.
    let picker = Picker::from_query_stdio().ok();

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Restore the terminal even on panic.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(std::io::stdout(), LeaveAlternateScreen);
        default_hook(info);
    }));

    let mut app = App::new(client, config, media_dir);
    app.picker = picker;
    let loop_result = event_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    loop_result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App<HttpAnkiClient>,
) -> Result<()> {
    app.start()?;
    loop {
        terminal.draw(|f| draw(f, app))?;
        if event::poll(Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == event::KeyEventKind::Press {
                    if let Some(action) = app.config_keymap_action(key) {
                        if let Err(e) = app.handle(action) {
                            app.screen = crate::app::Screen::Error { message: e.to_string() };
                        }
                    }
                }
            }
        }
        if app.should_quit() {
            break;
        }
    }
    Ok(())
}
```

Add a small accessor on `App` in `src/app/state.rs` so the loop can map keys with the app's configured keymap:

```rust
    pub fn config_keymap_action(&self, key: crossterm::event::KeyEvent) -> Option<Action> {
        self.config.keys.action_for(key)
    }
```

- [ ] **Step 4: Wire `run` into lib and main**

Add to `src/lib.rs`:

```rust
pub mod run;
```

Replace `src/main.rs`:

```rust
fn main() {
    if let Err(e) = tanki::run::run() {
        std::process::exit(match e {
            tanki::error::Error::Unreachable(_) => 2,
            _ => 1,
        });
    }
}
```

- [ ] **Step 5: Run the test and build the binary**

Run: `cargo test run:: && cargo build`
Expected: `preflight_returns_media_dir` PASSES; binary builds.

- [ ] **Step 6: Commit**

```bash
git add src/run.rs src/lib.rs src/main.rs src/app/
git commit -m "feat: terminal setup, preflight, and event loop wiring"
```

---

### Task 12: Live smoke test and README

**Files:**
- Create: `tests/live.rs`, `README.md`, `config.example.toml`
- Modify: `Cargo.toml` (add a `live` feature)

**Interfaces:**
- Consumes: `HttpAnkiClient` (Task 3/4).

- [ ] **Step 1: Add the `live` feature**

In `Cargo.toml`, add:

```toml
[features]
live = []
```

- [ ] **Step 2: Write the feature-gated live test**

Create `tests/live.rs`:

```rust
//! Run with a real Anki + AnkiConnect running:
//!   cargo test --features live --test live -- --nocapture
#![cfg(feature = "live")]

use tanki::anki::{AnkiClient, HttpAnkiClient};

#[test]
fn connects_and_lists_decks() {
    let client = HttpAnkiClient::new("http://127.0.0.1:8765");
    let version = client.version().expect("Anki must be running with AnkiConnect");
    assert!(version >= 6);
    let stats = client.deck_stats().expect("deck stats");
    println!("connected to AnkiConnect v{version}; {} decks", stats.len());
}
```

- [ ] **Step 3: Verify the normal suite ignores the live test**

Run: `cargo test`
Expected: passes without needing Anki (live test compiled out).

- [ ] **Step 4: Run the live test against your running Anki**

Run: `cargo test --features live --test live -- --nocapture`
Expected: prints the AnkiConnect version and deck count; PASSES (Anki is currently running).

- [ ] **Step 5: Write the README and example config**

Create `config.example.toml`:

```toml
# Copy to ~/.config/tanki/config.toml
anki_url = "http://127.0.0.1:8765"
autoplay = true
default_code_language = "JavaScript"

[keys]
reveal = ["space", "enter"]
again = ["1"]
hard = ["2"]
good = ["3"]
easy = ["4"]
replay = ["r"]
undo = ["u"]
suspend = ["s"]
quit = ["q"]
scroll_up = ["k", "up"]
scroll_down = ["j", "down"]
```

Create `README.md`:

```markdown
# tanki

A terminal reviewer for Anki. Drives Anki's own scheduler through the
AnkiConnect add-on, so every grade syncs exactly as it would on desktop.

## Requirements
- Anki running with the AnkiConnect add-on (listening on `:8765`).
- `mpv` on PATH for audio playback.
- A terminal supporting the kitty graphics protocol (kitty, ghostty) for
  inline images. Other terminals fall back to a text placeholder.

## Install
    cargo install --path .

## Usage
    tanki

Pick a deck (or "All due"), press `space` to reveal, `1`–`4` to grade.
See `config.example.toml` for keybindings and options; copy it to
`~/.config/tanki/config.toml` to customize.
```

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml tests/live.rs README.md config.example.toml
git commit -m "test: feature-gated live AnkiConnect smoke test; add README and example config"
```

---

## Self-Review notes (addressed)

- **Spec coverage:** preflight/"Anki running" (Task 11) · deck picker with "All due" (Task 9) · cloze via `.cloze` class (Task 6) · code highlighting + tables (Task 7) · images incl. SVG rasterization (Task 8/10) · audio front/back split + replay (Task 8/9) · non-graphics fallback (picker `None` → text-only, Task 10/11) · configurable keybindings (Task 2) · drive real reviewer via `gui*` (Task 4/9) · suspend/undo (Task 9) · testing strategy incl. mock HTTP + fake client + TestBackend + live feature (Tasks 3–12). Out-of-scope items (add/edit/browse/stats/occlusion masking) are intentionally absent.
- **Type consistency:** `AnkiClient` method set, `CurrentCard`/`DeckStat` fields, `RenderedSide`, `Action`, `Screen`/`Side`, and `render_side(html, theme, highlighter)` signature are used identically across Tasks 3–11. `render_side` gains the `Highlighter` argument in Task 7; Task 9/10 callers use that final three-arg form.
- **Known simplifications (documented, not defects):** audio plays the first file per side (`play_all`); a card's first image is shown when multiple exist; code highlighting keys off a `language-*` class and otherwise uses the configured default language.
```
