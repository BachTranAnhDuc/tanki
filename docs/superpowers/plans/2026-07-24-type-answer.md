# Type-in-the-Answer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add Anki's type-in-the-answer to the tanki review loop — on `{{type:Field}}` cards, type on the front and see a character-level diff against the expected answer on reveal.

**Architecture:** A new pure `render/typeans.rs` module owns detection (`parse_type_field`), extraction (`expected_answer`), and the char diff (`compare`). `anki::CurrentCard` is extended to deserialize the field values AnkiConnect already returns. `Screen::Review` carries optional per-card type state; the event loop routes raw keys to a text buffer while typing; `ui` renders an input strip on the front and a two-line diff on the back. Grading is unchanged.

**Tech Stack:** Rust 2021, ratatui 0.30, crossterm 0.29, serde, scraper, regex, and one new dependency — `similar` (char-level diff).

## Global Constraints

- **Scope:** Only cards whose rendered HTML carries a `[[type:Field]]` token get the input box. All other cards behave exactly as today.
- **Default strictness = desktop Anki:** case-sensitive and whitespace-sensitive, after stripping HTML and `[sound:…]`/`<img>` media. Leniency only via config toggles `ignore_case` / `ignore_whitespace`, both default `false`.
- **Grading stays manual** (`1`–`4`); the diff is feedback only. Never auto-grade.
- **Backward compatibility:** existing AnkiConnect mocks/JSON without a `fields` map must still deserialize (serde `#[serde(default)]`); existing configs without `[type]` must still load.
- **No new dependencies except `similar`.** Audio, image, and existing render paths are untouched.
- **`{{type:cloze:…}}` is out of scope** this iteration: detect it, skip the comparison, show a note.
- Every task ends green: `cargo test` passes and `cargo clippy -- -D warnings` is clean.

---

### Task 1: Diff engine — `typeans` types and `compare`

**Files:**
- Modify: `Cargo.toml` (add `similar` dependency)
- Create: `src/render/typeans.rs`
- Modify: `src/render/mod.rs` (declare + re-export the module)

**Interfaces:**
- Produces:
  - `enum DiffKind { Good, Bad, Missed }` (derives `Debug, Clone, Copy, PartialEq, Eq`)
  - `struct DiffSpan { pub kind: DiffKind, pub text: String }`
  - `struct TypeComparison { pub provided: Vec<DiffSpan>, pub correct: Vec<DiffSpan>, pub exact: bool }`
  - `struct CompareOpts { pub ignore_case: bool, pub ignore_whitespace: bool }` (derives `Debug, Clone, Copy, Default`)
  - `fn compare(typed: &str, expected: &str, opts: CompareOpts) -> TypeComparison`

- [ ] **Step 1: Add the `similar` dependency**

In `Cargo.toml`, under `[dependencies]` (keep the list alphabetical — insert after `serde_json`):

```toml
similar = "2"
```

- [ ] **Step 2: Write the failing test**

Create `src/render/typeans.rs` with only the tests first:

```rust
//! Type-in-the-answer detection, extraction, and diffing.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_is_all_good() {
        let c = compare("paris", "paris", CompareOpts::default());
        assert!(c.exact);
        assert_eq!(c.provided, vec![DiffSpan { kind: DiffKind::Good, text: "paris".into() }]);
        assert_eq!(c.correct, vec![DiffSpan { kind: DiffKind::Good, text: "paris".into() }]);
    }

    #[test]
    fn extra_char_is_bad_on_provided() {
        let c = compare("pariss", "paris", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(c.provided, vec![
            DiffSpan { kind: DiffKind::Good, text: "paris".into() },
            DiffSpan { kind: DiffKind::Bad, text: "s".into() },
        ]);
        assert_eq!(c.correct, vec![DiffSpan { kind: DiffKind::Good, text: "paris".into() }]);
    }

    #[test]
    fn missing_char_is_missed_on_correct() {
        let c = compare("algoritm", "algorithm", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(c.provided, vec![DiffSpan { kind: DiffKind::Good, text: "algoritm".into() }]);
        assert_eq!(c.correct, vec![
            DiffSpan { kind: DiffKind::Good, text: "algorit".into() },
            DiffSpan { kind: DiffKind::Missed, text: "h".into() },
            DiffSpan { kind: DiffKind::Good, text: "m".into() },
        ]);
    }

    #[test]
    fn wrong_char_is_bad_and_missed() {
        let c = compare("cat", "car", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(c.provided, vec![
            DiffSpan { kind: DiffKind::Good, text: "ca".into() },
            DiffSpan { kind: DiffKind::Bad, text: "t".into() },
        ]);
        assert_eq!(c.correct, vec![
            DiffSpan { kind: DiffKind::Good, text: "ca".into() },
            DiffSpan { kind: DiffKind::Missed, text: "r".into() },
        ]);
    }

    #[test]
    fn empty_input_is_all_missed() {
        let c = compare("", "paris", CompareOpts::default());
        assert!(!c.exact);
        assert!(c.provided.is_empty());
        assert_eq!(c.correct, vec![DiffSpan { kind: DiffKind::Missed, text: "paris".into() }]);
    }

    #[test]
    fn ignore_case_makes_it_exact() {
        assert!(!compare("Paris", "paris", CompareOpts::default()).exact);
        let opts = CompareOpts { ignore_case: true, ignore_whitespace: false };
        assert!(compare("Paris", "paris", opts).exact);
    }

    #[test]
    fn ignore_whitespace_trims_and_collapses() {
        let opts = CompareOpts { ignore_case: false, ignore_whitespace: true };
        assert!(compare("  hi  ", "hi", opts).exact);
    }
}
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --lib render::typeans`
Expected: FAIL — compile errors (`compare`, `DiffSpan`, `DiffKind`, `CompareOpts`, `TypeComparison` not found).

- [ ] **Step 4: Write the implementation**

At the **top** of `src/render/typeans.rs` (above the `#[cfg(test)] mod tests`), add:

```rust
use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Good,
    Bad,
    Missed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffSpan {
    pub kind: DiffKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeComparison {
    /// The reviewer's typed line: `Good` matches and `Bad` extra characters.
    pub provided: Vec<DiffSpan>,
    /// The expected line: `Good` matches and `Missed` characters not typed.
    pub correct: Vec<DiffSpan>,
    pub exact: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompareOpts {
    pub ignore_case: bool,
    pub ignore_whitespace: bool,
}

/// Appends `ch` to `spans`, coalescing runs of the same `kind` into one span.
fn push_span(spans: &mut Vec<DiffSpan>, kind: DiffKind, ch: char) {
    if let Some(last) = spans.last_mut() {
        if last.kind == kind {
            last.text.push(ch);
            return;
        }
    }
    spans.push(DiffSpan { kind, text: ch.to_string() });
}

/// Character-level diff of the typed answer against the expected answer,
/// mirroring Anki's SequenceMatcher mapping: equal -> Good on both lines,
/// deleted (extra typed) -> Bad on `provided`, inserted (missed) -> Missed
/// on `correct`.
pub fn compare(typed: &str, expected: &str, opts: CompareOpts) -> TypeComparison {
    let normalize = |s: &str| -> String {
        let mut out = s.to_string();
        if opts.ignore_whitespace {
            out = out.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        if opts.ignore_case {
            out = out.to_lowercase();
        }
        out
    };
    let a = normalize(typed);
    let b = normalize(expected);

    let diff = TextDiff::from_chars(&a, &b);
    let mut provided = Vec::new();
    let mut correct = Vec::new();
    let mut exact = true;
    for change in diff.iter_all_changes() {
        let ch = change.value();
        match change.tag() {
            ChangeTag::Equal => {
                push_span(&mut provided, DiffKind::Good, ch);
                push_span(&mut correct, DiffKind::Good, ch);
            }
            ChangeTag::Delete => {
                exact = false;
                push_span(&mut provided, DiffKind::Bad, ch);
            }
            ChangeTag::Insert => {
                exact = false;
                push_span(&mut correct, DiffKind::Missed, ch);
            }
        }
    }
    TypeComparison { provided, correct, exact }
}
```

In `src/render/mod.rs`, add the module declaration (after `pub mod theme;`) and re-export:

```rust
pub mod typeans;
```

and extend the `pub use` list with:

```rust
pub use typeans::{CompareOpts, DiffKind, DiffSpan, TypeComparison};
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test --lib render::typeans`
Expected: PASS (7 tests).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock src/render/typeans.rs src/render/mod.rs
git commit -m "feat(typeans): char-level type-answer diff engine

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

### Task 2: Detection and extraction — `parse_type_field`, `expected_answer`

**Files:**
- Modify: `src/render/typeans.rs`
- Modify: `src/render/mod.rs` (re-export `TypeField`)

**Interfaces:**
- Consumes: nothing new.
- Produces:
  - `struct TypeField { pub name: String, pub cloze: bool }`
  - `fn parse_type_field(html: &str) -> Option<(TypeField, String)>` — the `String` is `html` with the first `[[type:…]]` token removed.
  - `fn expected_answer(field_value: &str) -> String` — HTML tags and `[sound:…]` removed, entities decoded, trimmed.

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `src/render/typeans.rs`:

```rust
    #[test]
    fn parse_plain_type_token() {
        let (tf, stripped) = parse_type_field("<p>Spell: [[type:Answer]]</p>").unwrap();
        assert_eq!(tf.name, "Answer");
        assert!(!tf.cloze);
        assert_eq!(stripped, "<p>Spell: </p>");
    }

    #[test]
    fn parse_cloze_type_token() {
        let (tf, _) = parse_type_field("[[type:cloze:Text]]").unwrap();
        assert_eq!(tf.name, "Text");
        assert!(tf.cloze);
    }

    #[test]
    fn parse_returns_none_without_token() {
        assert!(parse_type_field("<p>no token here</p>").is_none());
    }

    #[test]
    fn expected_answer_strips_html_tags() {
        assert_eq!(expected_answer("<b>Paris</b>"), "Paris");
    }

    #[test]
    fn expected_answer_strips_sound_refs() {
        assert_eq!(expected_answer("Bonjour[sound:b.mp3]"), "Bonjour");
    }

    #[test]
    fn expected_answer_decodes_entities() {
        assert_eq!(expected_answer("A &amp; B"), "A & B");
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --lib render::typeans`
Expected: FAIL — `parse_type_field`, `expected_answer`, `TypeField` not found.

- [ ] **Step 3: Write the implementation**

Add near the top of `src/render/typeans.rs` (below the existing `use similar::…`):

```rust
use regex::Regex;
use scraper::Html;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeField {
    pub name: String,
    pub cloze: bool,
}

fn type_token_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\[type:(?:(cloze):)?([^\]]+)\]\]").unwrap())
}

fn sound_ref_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[sound:[^\]]*\]").unwrap())
}

/// Detects the first `[[type:Field]]` / `[[type:cloze:Field]]` token Anki
/// embeds in rendered card HTML. Returns the field plus the HTML with that
/// token removed, or `None` when the card is not a type-answer card.
pub fn parse_type_field(html: &str) -> Option<(TypeField, String)> {
    let caps = type_token_re().captures(html)?;
    let cloze = caps.get(1).is_some();
    let name = caps.get(2)?.as_str().trim().to_string();
    let m = caps.get(0)?;
    let mut stripped = String::with_capacity(html.len());
    stripped.push_str(&html[..m.start()]);
    stripped.push_str(&html[m.end()..]);
    Some((TypeField { name, cloze }, stripped))
}

/// Reduces a note field's raw value to the plain text Anki compares against:
/// media refs removed, HTML tags stripped, entities decoded, trimmed.
pub fn expected_answer(field_value: &str) -> String {
    let no_sound = sound_ref_re().replace_all(field_value, "");
    let frag = Html::parse_fragment(&no_sound);
    let text: String = frag.root_element().text().collect::<Vec<_>>().join("");
    text.trim().to_string()
}
```

In `src/render/mod.rs`, extend the `typeans` re-export to include `TypeField`:

```rust
pub use typeans::{CompareOpts, DiffKind, DiffSpan, TypeComparison, TypeField};
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --lib render::typeans`
Expected: PASS (13 tests total).

- [ ] **Step 5: Commit**

```bash
git add src/render/typeans.rs src/render/mod.rs
git commit -m "feat(typeans): detect [[type:Field]] token and extract expected answer

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

### Task 3: Expose field values on `CurrentCard`

**Files:**
- Modify: `src/anki/types.rs`
- Modify: `src/anki/mod.rs` (re-export `FieldValue`)
- Modify: `src/app/fake.rs` (fix the `card()` literal)
- Modify: `src/app/state.rs` (fix two test-only `CurrentCard` literals)

**Interfaces:**
- Produces:
  - `struct FieldValue { pub value: String, pub order: u32 }` (derives `Debug, Clone, Deserialize, Default`)
  - `CurrentCard` gains `pub fields: BTreeMap<String, FieldValue>` and `pub model_name: String` (both `#[serde(default)]`).

- [ ] **Step 1: Write the failing test**

Add to the `tests` module in `src/anki/client.rs`:

```rust
    #[test]
    fn gui_current_card_parses_fields_map() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"guiCurrentCard"}"#);
            then.status(200).json_body(json!({
                "result": {
                    "cardId": 7,
                    "question": "<p>Q</p>",
                    "answer": "<p>A</p>",
                    "deckName": "Deck",
                    "modelName": "Typing",
                    "buttons": [1, 2, 3],
                    "nextReviews": ["<1m", "1d", "4d"],
                    "fields": {
                        "Answer": {"value": "algorithm", "order": 1}
                    }
                },
                "error": null
            }));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        let card = client.gui_current_card().unwrap().unwrap();
        assert_eq!(card.model_name, "Typing");
        assert_eq!(card.fields.get("Answer").unwrap().value, "algorithm");
    }
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --lib anki::client::tests::gui_current_card_parses_fields_map`
Expected: FAIL — compile error (no `model_name` / `fields` fields on `CurrentCard`).

- [ ] **Step 3: Extend the struct and fix every literal**

In `src/anki/types.rs`, add the import and type, and extend `CurrentCard`:

```rust
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FieldValue {
    pub value: String,
    #[serde(default)]
    pub order: u32,
}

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
    #[serde(default)]
    pub fields: BTreeMap<String, FieldValue>,
    #[serde(rename = "modelName", default)]
    pub model_name: String,
}
```

In `src/anki/mod.rs`, re-export `FieldValue`:

```rust
pub use types::{CurrentCard, DeckStat, FieldValue};
```

In `src/app/fake.rs`, update the `card()` helper's literal (add the two fields before the closing brace):

```rust
fn card(id: i64) -> CurrentCard {
    CurrentCard {
        card_id: id,
        question: format!("<p>Q{id}</p>"),
        answer: format!("<p>A{id}</p>"),
        deck_name: "Deck".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
        fields: std::collections::BTreeMap::new(),
        model_name: "Basic".into(),
    }
}
```

In `src/app/state.rs`, both test-only `CurrentCard { … }` literals (in `space_on_back_grades_good_three_button` and `grade_beyond_button_count_is_ignored`) need the two new fields. Add these two lines before the closing `}` of each literal:

```rust
            fields: std::collections::BTreeMap::new(),
            model_name: "Basic".into(),
```

- [ ] **Step 4: Run the suite to verify it passes**

Run: `cargo test --lib`
Expected: PASS — the new deserialization test passes and every existing test still compiles and passes (the `gui_current_card_parses_card` test, whose JSON omits `fields`/`modelName`, still parses via serde defaults).

- [ ] **Step 5: Commit**

```bash
git add src/anki/types.rs src/anki/mod.rs src/app/fake.rs src/app/state.rs
git commit -m "feat(anki): deserialize CurrentCard fields map and modelName

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

### Task 4: Config — `[type]` strictness toggles

**Files:**
- Modify: `src/config.rs`
- Modify: `config.example.toml`

**Interfaces:**
- Produces:
  - `struct TypeConfig { pub ignore_case: bool, pub ignore_whitespace: bool }` (both default `false`)
  - `Config` gains `pub type_cfg: TypeConfig`, deserialized from the `[type]` TOML table.

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `src/config.rs`:

```rust
    #[test]
    fn type_config_defaults_to_strict() {
        let c = Config::default();
        assert!(!c.type_cfg.ignore_case);
        assert!(!c.type_cfg.ignore_whitespace);
    }

    #[test]
    fn type_section_merges_over_defaults() {
        let toml = r#"
[type]
ignore_case = true
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert!(c.type_cfg.ignore_case);
        assert!(!c.type_cfg.ignore_whitespace); // untouched keeps default
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --lib config`
Expected: FAIL — no `type_cfg` field on `Config`.

- [ ] **Step 3: Write the implementation**

In `src/config.rs`, add the struct (after the `Config` block is fine):

```rust
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct TypeConfig {
    pub ignore_case: bool,
    pub ignore_whitespace: bool,
}

impl Default for TypeConfig {
    fn default() -> Self {
        TypeConfig {
            ignore_case: false,
            ignore_whitespace: false,
        }
    }
}
```

Add the field to `Config` (renamed from the `type` table, since `type` is a Rust keyword):

```rust
pub struct Config {
    pub anki_url: String,
    pub autoplay: bool,
    pub default_code_language: String,
    pub keys: Keymap,
    #[serde(rename = "type")]
    pub type_cfg: TypeConfig,
}
```

And in `impl Default for Config`, add the field:

```rust
            keys: Keymap::default(),
            type_cfg: TypeConfig::default(),
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --lib config`
Expected: PASS.

- [ ] **Step 5: Document it in the example config**

Append to `config.example.toml`:

```toml

# Type-in-the-answer cards ({{type:Field}}).
# On these cards, letters/space/digits are typed into the box; press
# `enter` to check (space types a space, it does not reveal).
[type]
ignore_case = false        # true = case-insensitive comparison
ignore_whitespace = false  # true = trim and collapse whitespace before comparing
```

- [ ] **Step 6: Commit**

```bash
git add src/config.rs config.example.toml
git commit -m "feat(config): [type] strictness toggles for type-answer matching

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

### Task 5: App state — type detection on entering a card

**Files:**
- Modify: `src/app/state.rs`
- Modify: `src/app/fake.rs` (add a `some_type_card` fixture)

**Interfaces:**
- Consumes: `typeans::parse_type_field`, `typeans::expected_answer`, `typeans::TypeComparison`, `anki::FieldValue`.
- Produces:
  - `pub struct TypeAnswerState { pub field: String, pub expected: String, pub input: String, pub comparison: Option<TypeComparison>, pub unsupported: Option<String> }`
  - `Screen::Review` gains `type_answer: Option<TypeAnswerState>`
  - `pub fn App::is_typing(&self) -> bool`
  - `pub fn some_type_card(id: i64) -> Option<CurrentCard>` (test helper; expected answer is `"algorithm"`, field `"Answer"`)

- [ ] **Step 1: Add the `some_type_card` fixture**

In `src/app/fake.rs`, add after `some_card`:

```rust
pub fn some_type_card(id: i64) -> Option<CurrentCard> {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "Answer".to_string(),
        crate::anki::FieldValue { value: "algorithm".into(), order: 1 },
    );
    Some(CurrentCard {
        card_id: id,
        question: "<p>Spell it: [[type:Answer]]</p>".into(),
        answer: "<p>algorithm [[type:Answer]]</p>".into(),
        deck_name: "Deck".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
        fields,
        model_name: "Typing".into(),
    })
}
```

- [ ] **Step 2: Write the failing tests**

Add to the `tests` module in `src/app/state.rs`:

```rust
    use crate::app::fake::some_type_card;

    #[test]
    fn entering_a_type_card_enables_typing() {
        let mut app = app_with(vec![some_type_card(1)]);
        app.handle(Action::ScrollDown).unwrap(); // select the Spanish entry
        app.handle(Action::Reveal).unwrap(); // select deck -> front
        assert!(app.is_typing());
        // The raw token must never reach the rendered front.
        if let Screen::Review { front, type_answer, .. } = &app.screen {
            let rendered: String = format!("{:?}", front.text);
            assert!(!rendered.contains("[[type:"));
            let ta = type_answer.as_ref().unwrap();
            assert_eq!(ta.field, "Answer");
            assert_eq!(ta.expected, "algorithm");
            assert!(ta.unsupported.is_none());
        } else {
            panic!("expected review front");
        }
    }

    #[test]
    fn entering_a_regular_card_does_not_enable_typing() {
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap();
        assert!(!app.is_typing());
        if let Screen::Review { type_answer, .. } = &app.screen {
            assert!(type_answer.is_none());
        } else {
            panic!("expected review front");
        }
    }
```

- [ ] **Step 3: Run tests to verify they fail**

Run: `cargo test --lib app::state`
Expected: FAIL — `is_typing` and `type_answer` don't exist.

- [ ] **Step 4: Write the implementation**

In `src/app/state.rs`, add the import at the top:

```rust
use crate::render::typeans::{self, TypeComparison};
```

Add the state struct (near `PickerEntry`):

```rust
/// Per-card type-in-the-answer state. Present only for cards whose HTML
/// carries a `[[type:Field]]` token. `unsupported` is `Some(note)` for
/// cloze type-in or a missing field — those show the note and fall back to
/// a normal reveal instead of an input box.
pub struct TypeAnswerState {
    pub field: String,
    pub expected: String,
    pub input: String,
    pub comparison: Option<TypeComparison>,
    pub unsupported: Option<String>,
}
```

Add the field to the `Screen::Review` variant:

```rust
    Review {
        card: CurrentCard,
        side: Side,
        front: RenderedSide,
        back: Option<RenderedSide>,
        type_answer: Option<TypeAnswerState>,
    },
```

Add this free function (below the `impl` block or near `enter_front`):

```rust
/// Inspects a card's question for a `[[type:Field]]` token and builds the
/// type state. Returns the HTML to render the front from (token stripped
/// for type cards, unchanged otherwise) and the optional state.
fn build_type_answer(card: &CurrentCard) -> (String, Option<TypeAnswerState>) {
    let Some((tf, stripped)) = typeans::parse_type_field(&card.question) else {
        return (card.question.clone(), None);
    };
    let state = if tf.cloze {
        TypeAnswerState {
            field: tf.name,
            expected: String::new(),
            input: String::new(),
            comparison: None,
            unsupported: Some("cloze type-in not yet supported".into()),
        }
    } else if let Some(fv) = card.fields.get(&tf.name) {
        TypeAnswerState {
            field: tf.name,
            expected: typeans::expected_answer(&fv.value),
            input: String::new(),
            comparison: None,
            unsupported: None,
        }
    } else {
        let note = format!("type field '{}' not found", tf.name);
        TypeAnswerState {
            field: tf.name,
            expected: String::new(),
            input: String::new(),
            comparison: None,
            unsupported: Some(note),
        }
    };
    (stripped, Some(state))
}
```

Update `enter_front` to use it. Replace the body's front-render and screen assignment:

```rust
    fn enter_front(&mut self, card: CurrentCard) {
        self.audio.stop();
        self.scroll = 0;
        let (front_html, type_answer) = build_type_answer(&card);
        let front = render_side(&front_html, &self.theme, &self.highlighter);
        if self.config.autoplay {
            self.audio.play_all(&self.media_dir, &front.audio);
        }
        self.image = None;
        if let (Some(picker), Some(file)) = (self.picker.as_mut(), front.images.first()) {
            if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                self.image = Some(picker.new_resize_protocol(img));
            }
        }
        self.screen = Screen::Review {
            card,
            side: Side::Front,
            front,
            back: None,
            type_answer,
        };
    }
```

Add the accessor in the `impl<C: AnkiClient> App<C>` block:

```rust
    /// True while the reviewer should be typing an answer: the front of a
    /// supported type-answer card.
    pub fn is_typing(&self) -> bool {
        matches!(
            &self.screen,
            Screen::Review { side: Side::Front, type_answer: Some(ta), .. }
                if ta.unsupported.is_none()
        )
    }
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --lib app::state`
Expected: PASS (the two new tests plus all existing ones — the only `Screen::Review` construction site is `enter_front`, and every match uses `..`).

- [ ] **Step 6: Commit**

```bash
git add src/app/state.rs src/app/fake.rs
git commit -m "feat(app): detect type-answer cards on entry and expose is_typing

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

### Task 6: App input handling — `type_key` and diff-on-reveal

**Files:**
- Modify: `src/app/state.rs`

**Interfaces:**
- Consumes: `typeans::compare`, `typeans::CompareOpts`, `config.type_cfg`, `crossterm::event::{KeyEvent, KeyCode}`.
- Produces:
  - `pub fn App::type_key(&mut self, key: crossterm::event::KeyEvent) -> Result<()>`
  - `reveal()` now fills `type_answer.comparison` and strips the token from the answer HTML for type cards.

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `src/app/state.rs`:

```rust
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }

    fn enter_type_front(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
        let mut app = app_with(queue);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck -> type-card front
        app
    }

    #[test]
    fn type_key_appends_and_backspaces() {
        let mut app = enter_type_front(vec![some_type_card(1)]);
        for c in "algo".chars() {
            app.type_key(press(c)).unwrap();
        }
        app.type_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)).unwrap();
        if let Screen::Review { type_answer: Some(ta), .. } = &app.screen {
            assert_eq!(ta.input, "alg");
        } else {
            panic!("expected typing front");
        }
    }

    #[test]
    fn space_is_literal_while_typing() {
        let mut app = enter_type_front(vec![some_type_card(1)]);
        app.type_key(press(' ')).unwrap();
        // Still on the front — space did NOT reveal.
        assert!(matches!(app.screen, Screen::Review { side: Side::Front, .. }));
        if let Screen::Review { type_answer: Some(ta), .. } = &app.screen {
            assert_eq!(ta.input, " ");
        }
    }

    #[test]
    fn enter_reveals_and_computes_exact_match() {
        let mut app = enter_type_front(vec![some_type_card(1)]);
        for c in "algorithm".chars() {
            app.type_key(press(c)).unwrap();
        }
        app.type_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)).unwrap();
        if let Screen::Review { side, type_answer: Some(ta), .. } = &app.screen {
            assert_eq!(*side, Side::Back);
            let cmp = ta.comparison.as_ref().unwrap();
            assert!(cmp.exact);
        } else {
            panic!("expected back with comparison");
        }
    }

    #[test]
    fn enter_computes_diff_for_wrong_answer() {
        let mut app = enter_type_front(vec![some_type_card(1)]);
        for c in "algoritm".chars() {
            app.type_key(press(c)).unwrap();
        }
        app.type_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)).unwrap();
        if let Screen::Review { type_answer: Some(ta), .. } = &app.screen {
            assert!(!ta.comparison.as_ref().unwrap().exact);
        } else {
            panic!("expected comparison");
        }
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --lib app::state`
Expected: FAIL — `type_key` not found.

- [ ] **Step 3: Update `reveal` to compute the diff**

In `src/app/state.rs`, add the import:

```rust
use crate::render::typeans::{self, CompareOpts, TypeComparison};
```

(Replace the Task 5 import line — it now also needs `CompareOpts`.)

In `reveal`, after `gui_show_answer` and after extracting `(answer_html, front_audio)`, insert the comparison computation and token stripping. The updated method body:

```rust
    fn reveal(&mut self) -> Result<()> {
        if let Screen::Review { side: Side::Front, .. } = &self.screen {
            self.client.gui_show_answer()?;
            let (answer_html, front_audio) =
                if let Screen::Review { card, front, .. } = &self.screen {
                    (card.answer.clone(), front.audio.clone())
                } else {
                    unreachable!("guarded by the outer if let")
                };

            // Type-answer cards: compute the diff from what was typed, and
            // strip the `[[type:…]]` token so it never renders raw.
            let opts = CompareOpts {
                ignore_case: self.config.type_cfg.ignore_case,
                ignore_whitespace: self.config.type_cfg.ignore_whitespace,
            };
            if let Screen::Review { type_answer: Some(ta), .. } = &mut self.screen {
                if ta.unsupported.is_none() {
                    ta.comparison = Some(typeans::compare(&ta.input, &ta.expected, opts));
                }
            }
            let answer_html = match typeans::parse_type_field(&answer_html) {
                Some((_, stripped)) => stripped,
                None => answer_html,
            };

            let back = render_side(&answer_html, &self.theme, &self.highlighter);
            self.image = None;
            if let (Some(picker), Some(file)) = (self.picker.as_mut(), back.images.first()) {
                if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                    self.image = Some(picker.new_resize_protocol(img));
                }
            }
            let back_only: Vec<String> = back
                .audio
                .iter()
                .filter(|a| !front_audio.contains(a))
                .cloned()
                .collect();
            if self.config.autoplay && !back_only.is_empty() {
                self.audio.play_all(&self.media_dir, &back_only);
            }
            if let Screen::Review { side, back: b, .. } = &mut self.screen {
                *side = Side::Back;
                *b = Some(back);
            }
            self.scroll = 0;
        }
        Ok(())
    }
```

- [ ] **Step 4: Add `type_key`**

Add to the `impl<C: AnkiClient> App<C>` block:

```rust
    /// Routes a raw key while the reviewer is typing an answer. Printable
    /// characters (including space and digits) are literal text; `enter`
    /// reveals; `up`/`down` scroll the body.
    pub fn type_key(&mut self, key: crossterm::event::KeyEvent) -> Result<()> {
        use crossterm::event::KeyCode;
        match key.code {
            KeyCode::Char(c) => {
                if let Screen::Review { type_answer: Some(ta), .. } = &mut self.screen {
                    ta.input.push(c);
                }
            }
            KeyCode::Backspace => {
                if let Screen::Review { type_answer: Some(ta), .. } = &mut self.screen {
                    ta.input.pop();
                }
            }
            KeyCode::Enter => self.reveal()?,
            KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down => self.scroll = self.scroll.saturating_add(1),
            _ => {}
        }
        Ok(())
    }
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --lib app::state`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add src/app/state.rs
git commit -m "feat(app): type_key input handling and diff-on-reveal

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

### Task 7: Event loop — route keys while typing

**Files:**
- Modify: `src/run.rs`

**Interfaces:**
- Consumes: `App::is_typing`, `App::type_key`, `App::config_keymap_action`, `App::handle`, `config::Action`.
- Produces: `fn is_ctrl_c(key: crossterm::event::KeyEvent) -> bool` (module-private, unit-tested).

- [ ] **Step 1: Write the failing test**

Add to the `tests` module in `src/run.rs`:

```rust
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn ctrl_c_is_a_hard_quit() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(is_ctrl_c(ctrl_c));
        let plain_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE);
        assert!(!is_ctrl_c(plain_c));
    }
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --lib run::tests::ctrl_c_is_a_hard_quit`
Expected: FAIL — `is_ctrl_c` not found.

- [ ] **Step 3: Write the implementation**

In `src/run.rs`, add the import near the top:

```rust
use crate::config::Action;
```

Add the helper (above `event_loop`):

```rust
/// Ctrl-C is the universal exit — it must quit even while typing an answer,
/// where every printable key is captured as literal text.
fn is_ctrl_c(key: crossterm::event::KeyEvent) -> bool {
    use crossterm::event::{KeyCode, KeyModifiers};
    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}
```

Replace the key-dispatch block inside `event_loop` (the `if let Some(action) = app.config_keymap_action(key)` block) with:

```rust
                if key.kind == event::KeyEventKind::Press {
                    let result = if is_ctrl_c(key) {
                        app.handle(Action::Quit)
                    } else if app.is_typing() {
                        app.type_key(key)
                    } else if let Some(action) = app.config_keymap_action(key) {
                        app.handle(action)
                    } else {
                        Ok(())
                    };
                    if let Err(e) = result {
                        app.screen = crate::app::Screen::Error {
                            message: e.to_string(),
                        };
                    }
                }
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --lib run`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/run.rs
git commit -m "feat(run): route keys to the type buffer while typing; Ctrl-C hard-quit

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

### Task 8: UI — input strip and two-line diff

**Files:**
- Modify: `src/render/theme.rs` (three diff styles)
- Modify: `src/app/state.rs` (expose `theme()` accessor)
- Modify: `src/ui/draw.rs` (type strip)

**Interfaces:**
- Consumes: `Screen::Review.type_answer`, `TypeAnswerState`, `DiffKind`, `DiffSpan`, `Theme`.
- Produces:
  - `Theme` gains `pub type_good: Style`, `pub type_bad: Style`, `pub type_missed: Style`.
  - `pub fn App::theme(&self) -> &Theme`.

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `src/ui/draw.rs`:

```rust
    use crate::app::fake::some_type_card;

    #[test]
    fn type_front_shows_input_strip_not_raw_token() {
        let mut a = app(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> type front
        for c in "algo".chars() {
            a.type_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ))
            .unwrap();
        }
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("algo"));
        assert!(!text.contains("[[type:"));
    }

    #[test]
    fn type_back_shows_provided_and_correct_lines() {
        let mut a = app(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> type front
        for c in "algoritm".chars() {
            a.type_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ))
            .unwrap();
        }
        a.type_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ))
        .unwrap(); // reveal
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("you"));
        assert!(text.contains("correct"));
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --lib ui::draw`
Expected: FAIL — no type strip rendered (`you`/`correct` labels absent; and/or `theme()` not found once referenced).

- [ ] **Step 3: Add theme styles and the accessor**

In `src/render/theme.rs`, add the three fields to `Theme`:

```rust
    pub type_good: Style,
    pub type_bad: Style,
    pub type_missed: Style,
```

and to `impl Default for Theme`:

```rust
            type_good: Style::default().fg(Color::Green),
            type_bad: Style::default().fg(Color::Red),
            type_missed: Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::UNDERLINED),
```

In `src/app/state.rs`, add the accessor to `impl<C: AnkiClient> App<C>`:

```rust
    pub fn theme(&self) -> &Theme {
        &self.theme
    }
```

- [ ] **Step 4: Render the type strip**

In `src/ui/draw.rs`, add imports at the top:

```rust
use crate::app::TypeAnswerState;
use crate::render::{DiffKind, DiffSpan, Theme};
use ratatui::text::Span;
```

Add these two helpers (module level, near `image_area_and_body`):

```rust
/// Builds the input line (front) or the two-line diff (back) for a type card.
/// Everything is owned, so the lines carry a `'static` lifetime.
fn type_strip_lines(ta: &TypeAnswerState, side: &Side, theme: &Theme) -> Vec<Line<'static>> {
    if let Some(note) = &ta.unsupported {
        return vec![Line::from(note.clone())];
    }
    match side {
        Side::Front => vec![Line::from(format!("> {}\u{2588}", ta.input))],
        Side::Back => match &ta.comparison {
            Some(cmp) => vec![
                diff_line("you", &cmp.provided, theme),
                diff_line("correct", &cmp.correct, theme),
            ],
            None => vec![Line::from("> ".to_string())],
        },
    }
}

fn diff_line(label: &str, spans: &[DiffSpan], theme: &Theme) -> Line<'static> {
    let mut out: Vec<Span<'static>> = vec![Span::raw(format!("{label:<8}"))];
    for s in spans {
        let style = match s.kind {
            DiffKind::Good => theme.type_good,
            DiffKind::Bad => theme.type_bad,
            DiffKind::Missed => theme.type_missed,
        };
        out.push(Span::styled(s.text.clone(), style));
    }
    Line::from(out)
}
```

In `draw_review`, make the vertical layout reserve a strip when the current card is a type card. Replace the `let chunks = Layout…` block at the top of `draw_review` with:

```rust
    let is_type = matches!(
        &app.screen,
        Screen::Review { type_answer: Some(_), .. }
    );
    let constraints = if is_type {
        vec![
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(4),
            Constraint::Length(3),
        ]
    } else {
        vec![
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(3),
        ]
    };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);
    let footer_area = chunks[chunks.len() - 1];
```

Everywhere in `draw_review` that the footer is drawn, it uses `chunks[2]`; change those two `chunks[2]` references (the grade footer and the "show answer" footer) to `footer_area`.

Then, immediately before the footer rendering, add the strip render:

```rust
    if is_type {
        if let Screen::Review { side, type_answer: Some(ta), .. } = &app.screen {
            let lines = type_strip_lines(ta, side, app.theme());
            frame.render_widget(
                Paragraph::new(lines).block(bordered("type-answer")),
                chunks[2],
            );
        }
    }
```

Update the front header hint for type cards. Replace the header `hint` match:

```rust
    if let Screen::Review { card, side, type_answer, .. } = &app.screen {
        let hint = match side {
            Side::Front if type_answer.is_some() => "type answer · enter: check",
            Side::Front => "space: reveal",
            Side::Back => "1 Again · 2 Hard · 3 Good · 4 Easy",
        };
```

Also update the non-type front footer text to stay correct: the branch that renders `" space: show answer "` already runs for the `else` (front) case; leave it for regular cards. For type cards the strip carries the guidance, so that footer text is acceptable as-is.

Export `TypeAnswerState` from `src/app/mod.rs` so `ui` can name it:

```rust
pub use state::{App, PickerEntry, Screen, Side, TypeAnswerState};
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --lib ui::draw`
Expected: PASS. Also run `cargo test --lib` to confirm the layout change didn't break `review_footer_shows_interval_labels` (it now reads `footer_area`).

- [ ] **Step 6: Commit**

```bash
git add src/render/theme.rs src/app/state.rs src/app/mod.rs src/ui/draw.rs
git commit -m "feat(ui): type-answer input strip and two-line diff

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

### Task 9: Docs and full verification

**Files:**
- Modify: `README.md`

- [ ] **Step 1: Document the feature in the README**

In `README.md`, under `## Usage`, add a paragraph after the existing deck-picker line:

```markdown

On cards that use Anki's *type-in-the-answer* (`{{type:Field}}`), an input
box appears on the front: type your answer and press `enter` to check it
(`space` types a space here, it does not reveal). The answer side shows a
character diff against the expected text. Comparison is case- and
whitespace-sensitive by default; relax it with `ignore_case` /
`ignore_whitespace` under `[type]` in your config.
```

- [ ] **Step 2: Run the full verification suite**

Run: `cargo test`
Expected: PASS — all unit tests across `render`, `anki`, `config`, `app`, `ui`, `run`.

Run: `cargo clippy --all-targets -- -D warnings`
Expected: no warnings.

Run: `cargo fmt --check`
Expected: clean (if it reports diffs, run `cargo fmt` and re-run).

- [ ] **Step 3: Commit**

```bash
git add README.md
git commit -m "docs: document type-in-the-answer in the README

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

- [ ] **Step 4 (manual, requires live Anki): confirm the token**

This is the one design assumption that could not be verified offline: that
AnkiConnect's `guiCurrentCard` embeds `[[type:Field]]` in the rendered
`question`/`answer`. With Anki running and a due `{{type:Field}}` card, dump
the current card and confirm the token is present:

```bash
curl -s localhost:8765 -d '{"action":"guiCurrentCard","version":6}' | grep -o '\[\[type:[^]]*\]\]'
```

Expected: prints e.g. `[[type:Answer]]`. If the token differs or is absent,
only `typeans::parse_type_field` (Task 2) needs adjusting — everything
downstream consumes its output. If absent entirely, fall back to fetching the
template via `modelName` and scanning for `{{type:` (documented in the spec).

---

## Notes for the implementer

- **Token stripping happens twice by design:** on the front (in `build_type_answer`, Task 5) and on the back (in `reveal`, Task 6). Both reuse `parse_type_field`, so the raw `[[type:…]]` token never reaches `render_side`.
- **The only `Screen::Review` construction site is `enter_front`.** Every other place matches with `..`, so adding `type_answer` touches exactly one constructor.
- **Extending `CurrentCard` (Task 3) is the one change that breaks struct literals** — three of them (one in `fake.rs`, two in `state.rs` tests). They are all fixed in Task 3; the crate must compile before that task's commit.
- **`ignore_case`/`ignore_whitespace` normalize both strings before diffing** (Task 1). Do not pre-normalize `expected` when storing it in `TypeAnswerState` — store it HTML/media-stripped only; `compare` applies the toggles.
