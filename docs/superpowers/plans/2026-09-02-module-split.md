# Module Split Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Split `src/ui/draw.rs` (1321 code lines, four screens) and `src/app/state.rs` (744 code lines, three handlers) into per-screen modules, changing no behaviour.

**Architecture:** `ui/` gains flat sibling modules plus one `review/` subdirectory, with the shared primitives (`text.rs`, `chrome.rs`) marked `pub(super)`. `app/state.rs` becomes `app/state/` with three *child* modules, so `App`'s private fields stay reachable without widening. Every step is a move-and-annotate; the 190 existing tests plus a whole-buffer snapshot diff are the proof nothing changed.

**Tech Stack:** Rust 2021, ratatui + ratatui-image, `cargo test` / `cargo clippy`.

**Spec:** `docs/plans/2026-09-02-module-split-design.md`

## Global Constraints

- **No behaviour change.** Rendered output must be byte-identical. No logic edits, no reordering of statements, no "while I'm here" fixes. If you find a bug, note it and leave it.
- **Test gate at every task:** `cargo test --lib` reports **190 passed, 0 failed**, and the sorted test leaf-name list is identical to the baseline. Module paths change; names and counts must not.
- **Clippy gate from Task 5 onward:** `cargo clippy --all-targets --features live -- -D warnings` is clean. This is what prunes unused imports, so treat its output as the authority on `use` blocks.
- **No test renames, no new tests, no deleted tests.**
- **`pub mod draw` in `src/ui/mod.rs` must stay `pub`.** `tests/live.rs:10` does `use tanki::ui::draw;`, and `live.rs:14` uses `tanki::run::preflight`. Note that `tests/live.rs:3` is `#![cfg(feature = "live")]`, so a plain `--all-targets` clippy compiles it to an empty crate and type-checks none of this. Every clippy gate in this plan therefore passes `--features live`, which is the only check that enforces the frozen public surface.
- **Public surface is frozen:** `tanki::ui::draw` and `tanki::app::{App, Screen, Side, TypeAnswerState}` must resolve exactly as before. Every new module is a private `mod`.
- **`src/app/fake.rs` must not gain an inner `#![cfg(test)]`.** It is gated by `#[cfg(test)] pub(crate) mod fake;` in `src/app/mod.rs`; a second attribute trips `clippy::duplicated_attributes` (see the comment at `fake.rs:1-3`).
- **Locate items by name, not by line number.** Line numbers in this plan are locators against the *pre-refactor* files and go stale as soon as the first task edits them. Run `read src/ui/draw.rs` with no selector to get a fresh structural summary before each extraction.
- Work in the existing worktree: `/home/ducbach/code/tanki/.worktrees/module-split`, branch `module-split`.

---

## Baseline (already captured)

```
190 passed; 0 failed  —  cargo test --lib, 0.78s
```

## File Structure

**`src/ui/` after the split** (code lines / `#[test]` count):

| file | responsibility | code | tests |
|---|---|---|---|
| `mod.rs` | module wiring | 12 | — |
| `draw.rs` | `draw()` — dispatch on `Screen` | ~15 | 0 |
| `text.rs` | cell measurement and truncation | ~75 | 1 |
| `chrome.rs` | `framed`, `hint_line` — used by all four screens | ~60 | 6 |
| `picker.rs` | `Screen::Picker` | ~275 | 7 |
| `review/mod.rs` | `Screen::Review` | ~230 | 8 |
| `review/layout.rs` | review geometry + card frame | ~110 | 5 |
| `review/rows.rs` | review's status/progress/grade rows | ~265 | 11 |
| `review/typing.rs` | type-answer strip | ~65 | 6 |
| `done.rs` | `Screen::Done` | ~130 | 2 |
| `error.rs` | `Screen::Error` | ~50 | 1 |
| `testsupport.rs` | `#[cfg(test)]` buffer readers + image-app builders | — | — |

**`src/app/state/` after the split:**

| file | responsibility | code | tests |
|---|---|---|---|
| `state/mod.rs` | data model (`Side`, `Screen`, `TypeAnswerState`, `App`), construction, dispatch | ~250 | 4 |
| `state/picker.rs` | picker navigation and deck-queue transitions | ~155 | 11 |
| `state/review.rs` | card lifecycle, reveal, grade, undo, suspend | ~300 | 16 |
| `state/typing.rs` | type-answer detection and input | ~120 | 11 |

---

### Task 1: Consolidate test support

The two files maintain two parallel `App`-builder sets. `draw.rs`'s `app(queue)` and `state.rs`'s `app_with(queue)` are provably the same function — both build a `FakeClient` over a single `Spanish` deck with `review_count: 3` and call `start()`. Collapse them before moving anything, so later tasks move tests without dragging duplicated helpers around.

**Files:**
- Modify: `src/app/fake.rs` — add the shared builders
- Create: `src/ui/testsupport.rs` — render-only helpers
- Modify: `src/ui/mod.rs` — declare `testsupport`
- Modify: `src/ui/draw.rs` — delete moved helpers from `mod tests`, rename `app(` → `app_with(`
- Modify: `src/app/state.rs` — delete moved helpers from `mod tests`

**Interfaces:**
- Produces, in `crate::app::fake` (all `pub`, no `#[cfg]` attribute — the module is already gated):
  - `pub fn deck(name: &str, review: u32) -> DeckStat`
  - `pub fn app_with_decks(decks: Vec<DeckStat>, queue: Vec<Option<CurrentCard>>) -> App<FakeClient>`
  - `pub fn app_with_config(queue: Vec<Option<CurrentCard>>, config: Config) -> App<FakeClient>`
  - `pub fn app_with(queue: Vec<Option<CurrentCard>>) -> App<FakeClient>`
  - `pub fn picker_app(decks: Vec<DeckStat>) -> App<FakeClient>`
  - `pub fn picker_rows(app: &App<FakeClient>) -> Vec<DeckRow>`
  - `pub fn press(c: char) -> KeyEvent`
  - `pub fn enter_type_front(queue: Vec<Option<CurrentCard>>) -> App<FakeClient>`
  - `pub fn some_long_type_card(id: i64) -> Option<CurrentCard>`
  - `pub const LONG_ANSWER: &str`
- Produces, in `crate::ui::testsupport` (all `pub(super)`):
  - `pub(super) fn buffer_text(t: &Terminal<TestBackend>) -> String`
  - `pub(super) fn buffer_row(t: &Terminal<TestBackend>, y: u16) -> String`
  - `pub(super) fn wide_pane_config() -> Config`
  - `pub(super) fn app_with_image() -> App<FakeClient>`
  - `pub(super) fn app_with_image_config(config: Config) -> App<FakeClient>`

- [ ] **Step 1: Add the builders to `src/app/fake.rs`**

Append to the file. `deck`, `app_with_decks`, `picker_rows`, `press`, `enter_type_front` are moved verbatim from `src/app/state.rs`'s `mod tests` (lines 753-791, 1166-1176); `app_with_config` is moved verbatim from `src/ui/draw.rs`'s `mod tests` (lines 1374-1393); `some_long_type_card` and `LONG_ANSWER` from `draw.rs` lines 2337-2358. Add these imports at the top of `fake.rs` alongside the existing ones:

```rust
use crate::app::{App, DeckRow, Screen};
use crate::config::{Action, Config};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
```

```rust
/// A `DeckStat` with everything in the review queue, which is the shape
/// almost every test wants: a deck with cards due and no new/learning split
/// to reason about.
pub fn deck(name: &str, review: u32) -> DeckStat {
    DeckStat {
        deck_id: 0,
        name: name.into(),
        new_count: 0,
        learn_count: 0,
        review_count: review,
    }
}

/// An app started over an arbitrary deck list and card queue.
pub fn app_with_decks(
    decks: Vec<DeckStat>,
    queue: Vec<Option<CurrentCard>>,
) -> App<FakeClient> {
    let client = FakeClient::new(decks, queue);
    let mut app = App::new(client, Config::default(), PathBuf::from("/tmp"))
        .expect("default config has no style overrides to reject");
    app.start().unwrap();
    app
}

/// `app_with` with an explicit `Config`, for tests whose claim is arithmetic
/// about a geometry config controls -- the image pane's width share. Those
/// tests must pin it rather than move whenever the default is retuned.
pub fn app_with_config(
    queue: Vec<Option<CurrentCard>>,
    config: Config,
) -> App<FakeClient> {
    let client = FakeClient::new(vec![deck("Spanish", 3)], queue);
    let mut app = App::new(client, config, PathBuf::from("/tmp"))
        .expect("default config has no style overrides to reject");
    app.start().unwrap();
    app
}

/// The default app: one `Spanish` deck with three cards due, parked on the
/// picker, over `queue`.
pub fn app_with(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
    app_with_config(queue, Config::default())
}

/// An app parked on the picker over an arbitrary deck list, with no cards
/// queued -- for tests about the tree rather than about reviewing.
pub fn picker_app(decks: Vec<DeckStat>) -> App<FakeClient> {
    app_with_decks(decks, vec![])
}

/// The picker's currently visible rows. Panics off the picker, because a test
/// that asked for rows and got another screen has already failed.
pub fn picker_rows(app: &App<FakeClient>) -> Vec<DeckRow> {
    match &app.screen {
        Screen::Picker { tree, .. } => tree.visible_rows(),
        other => panic!("expected picker, got {other:?}"),
    }
}

pub fn press(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

/// Drives the app to the front of a type-answer card: select the deck, then
/// reveal-select it.
pub fn enter_type_front(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
    let mut app = app_with(queue);
    app.handle(Action::ScrollDown).unwrap();
    app.handle(Action::Reveal).unwrap();
    app
}
```

Then move `some_long_type_card` and `LONG_ANSWER` from `draw.rs` (lines 2337-2358) verbatim, changing `fn` to `pub fn` and `const` to `pub const`, and dropping the `crate::anki::` / `crate::app::fake::` path prefixes that are already imported here.

- [ ] **Step 2: Create `src/ui/testsupport.rs`**

`buffer_text`, `buffer_row`, `wide_pane_config`, `app_with_image` and `app_with_image_config` are moved verbatim from `src/ui/draw.rs`'s `mod tests` (lines 1332-1352, 1395-1402, 1441-1454), with `pub(super)` added.

```rust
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
```

- [ ] **Step 3: Declare it in `src/ui/mod.rs`**

```rust
pub mod draw;

#[cfg(test)]
mod testsupport;

pub use draw::draw;
```

- [ ] **Step 4: Delete the moved helpers and fix imports**

In `src/ui/draw.rs`'s `mod tests`: delete `buffer_text`, `buffer_row`, `picker_app`, `app`, `app_with_config`, `wide_pane_config`, `app_with_image`, `app_with_image_config`, `some_long_type_card`, `LONG_ANSWER`. Replace the test module's import block (lines 1326-1330) with:

```rust
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{
        app_with, app_with_config, picker_app, some_card, some_long_type_card, FakeClient,
        LONG_ANSWER,
    };
    use crate::config::{Action, Config};
    use crate::ui::testsupport::{
        app_with_image, app_with_image_config, buffer_row, buffer_text, wide_pane_config,
    };
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
```

In `src/app/state.rs`'s `mod tests`: delete `deck`, `app_with`, `app_with_decks`, `picker_rows`, `press`, `enter_type_front`, and import them from `fake` instead:

```rust
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{
        app_with, app_with_decks, deck, enter_type_front, picker_app, picker_rows, press,
        some_card, FakeClient,
    };
    use crate::config::{Action, Config};
```

- [ ] **Step 5: Rename `app(` to `app_with(` in `draw.rs`'s tests**

`draw.rs` has ~25 calls to the now-deleted local `app(...)`. Rewrite them structurally rather than by hand:

Write to `xd://ast_edit`:
```json
{"ops":[{"pat":"app($$$A)","out":"app_with($$$A)"}],"paths":["src/ui/draw.rs"]}
```
Then finalize by writing a one-sentence reason to `xd://resolve`. Verify it did not touch `picker_app(` or `app_with_image(` — those are distinct identifiers and must be unchanged.

- [ ] **Step 6: Build and gate**

```bash
cargo test --lib 2>&1 | tail -3
cargo test --lib -- --list 2>/dev/null | sed -n 's/^\(.*\): test$/\1/p' | sed 's/.*:://' | sort > /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt
diff /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/test-names-baseline.txt /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt && echo "NAMES IDENTICAL"
```
Expected: `190 passed; 0 failed`, and `NAMES IDENTICAL`.

The baseline list is committed to the plan workspace at
`/home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/test-names-baseline.txt` (190 names, generated from the branch
point). Never regenerate it, and never run a command inside the parent
checkout `/home/ducbach/code/tanki` — that is a different working tree.

- [ ] **Step 7: Commit**

```bash
git add src/app/fake.rs src/ui/testsupport.rs src/ui/mod.rs src/ui/draw.rs src/app/state.rs
git commit -m "test: consolidate the two parallel App-builder sets into fake.rs"
```

---

### Task 2: Whole-buffer snapshot harness

The 47 render tests assert on *fragments* of the terminal buffer. This harness dumps every cell of every screen at four terminal sizes, so the refactor can be proven byte-identical including the regions no test looks at. It is scaffolding and gets deleted in Task 7.

**Files:**
- Create: `src/ui/snapshot.rs`
- Modify: `src/ui/mod.rs`

**Interfaces:**
- Consumes: `crate::app::fake::{app_with, app_with_decks, deck, enter_type_front, some_card, some_type_card}` and `crate::ui::testsupport::{app_with_image, buffer_row}` from Task 1.
- Produces: nothing other tasks import. Run with `cargo test --lib -- --ignored dump_screens`.

- [ ] **Step 1: Write the harness**

**The committed `src/ui/snapshot.rs` at commit b7969a4 is the authoritative source.**
The block below predates two fix rounds and is retained for shape only: it lacks the
style dump, the `Screen::Done` clock pin, and the tenth `review-back-scrolled` state.

The harness dumps **both** the glyph grid and the per-cell style grid. A glyph-only
reference would diff clean through a lost or swapped `Style`, and in tanki the colours
*are* the rendering: the question/answer state words, the three queue-count colours, the
four grade colours, the dim chrome. Styles are run-length encoded per row, one entry per
run, carrying foreground, background and the add-modifier set — the three things a bad
theme-threading refactor corrupts. The authoritative source is the committed
`src/ui/snapshot.rs` (commit db523c3); the block below is its symbol-dump core.

```rust
// TEMPORARY scaffolding for docs/superpowers/plans/2026-09-02-module-split.md.
// Dumps every cell of every screen at four terminal sizes so the module split
// can be proven byte-identical. Deleted in Task 7.
use crate::app::fake::{
    app_with, app_with_decks, deck, enter_type_front, press, some_card, some_type_card,
    FakeClient,
};
use crate::app::{App, Screen};
use crate::config::Action;
use crate::ui::draw::draw;
use crate::ui::testsupport::{app_with_image, buffer_row};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::fmt::Write as _;

/// 80x24 is the stock terminal, 80x19 is one row below `COMPACT_ROWS` so the
/// compact layout is covered, and the two narrow sizes exercise every
/// stand-down rule the rows have.
const SIZES: [(u16, u16); 4] = [(80, 24), (80, 19), (40, 24), (17, 12)];

fn dump(out: &mut String, name: &str, mut a: App<FakeClient>) {
    for (w, h) in SIZES {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        // The status row carries a live clock. Reset it immediately before
        // each draw so every dump reads 0:00 rather than racing a second
        // boundary between the two runs.
        a.started = std::time::Instant::now();
        t.draw(|f| draw(f, &mut a)).unwrap();
        writeln!(out, "=== {name} {w}x{h} ===").unwrap();
        for y in 0..h {
            writeln!(out, "|{}|", buffer_row(&t, y)).unwrap();
        }
    }
}

#[test]
#[ignore = "snapshot harness; run explicitly during the module split"]
fn dump_screens() {
    let mut out = String::new();

    dump(&mut out, "picker", app_with(vec![some_card(1)]));

    let mut nested = app_with_decks(
        vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)],
        vec![some_card(1)],
    );
    nested.handle(Action::ScrollDown).unwrap();
    nested.handle(Action::Expand).unwrap();
    dump(&mut out, "picker-nested", nested);

    let mut front = app_with(vec![some_card(1)]);
    front.handle(Action::ScrollDown).unwrap();
    front.handle(Action::Reveal).unwrap();
    dump(&mut out, "review-front", front);

    let mut back = app_with(vec![some_card(1)]);
    back.handle(Action::ScrollDown).unwrap();
    back.handle(Action::Reveal).unwrap();
    back.handle(Action::Reveal).unwrap();
    dump(&mut out, "review-back", back);

    dump(&mut out, "review-image", app_with_image());

    dump(
        &mut out,
        "type-front",
        enter_type_front(vec![some_type_card(1)]),
    );

    let mut type_back = enter_type_front(vec![some_type_card(1)]);
    for c in "algoritm".chars() {
        type_back.type_key(press(c)).unwrap();
    }
    type_back
        .type_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
        .unwrap();
    dump(&mut out, "type-back", type_back);

    let mut done = app_with(vec![some_card(1), None]);
    done.handle(Action::ScrollDown).unwrap();
    done.handle(Action::Reveal).unwrap();
    done.handle(Action::Reveal).unwrap();
    done.handle(Action::Grade(3)).unwrap();
    dump(&mut out, "done", done);

    let mut error = app_with(vec![some_card(1)]);
    error.screen = Screen::Error {
        message: "Anki did not answer".into(),
    };
    dump(&mut out, "error", error);

    let path = std::env::var("TANKI_SNAPSHOT")
        .unwrap_or_else(|_| "/home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-fallback.txt".to_string());
    std::fs::write(&path, out).unwrap();
    eprintln!("wrote {path}");
}
```

- [ ] **Step 2: Declare it**

Add to `src/ui/mod.rs`, below `testsupport`:

```rust
#[cfg(test)]
mod snapshot;
```

- [ ] **Step 3: Capture the "before" dump**

```bash
TANKI_SNAPSHOT=/home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-before.txt cargo test --lib -- --ignored dump_screens --nocapture 2>&1 | tail -3
wc -l /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-before.txt
```
Expected: `1 passed`, and a file of **1660** lines. Each of the 10 screens emits 4 sections, and each section is a symbol header + H symbol rows + a style header + H style rows: `4x2 + 2x79 = 166` lines per screen, `x10 = 1660` (40 symbol headers + 790 symbol rows + 40 style headers + 790 style rows). If the line count differs, the section list is wrong — fix it before continuing, because this file is the whole verification.

- [ ] **Step 4: Confirm the normal run is unaffected**

```bash
cargo test --lib 2>&1 | tail -3
```
Expected: `190 passed; 0 failed; 1 ignored`. The ignored one is `dump_screens`; the 190 count must not move.

Note: `--list` now emits `dump_screens` too. For every later gate use:
```bash
cargo test --lib -- --list 2>/dev/null | sed -n 's/^\(.*\): test$/\1/p' | sed 's/.*:://' | sort | grep -v '^dump_screens$' > /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt
```

- [ ] **Step 5: Commit**

```bash
git add src/ui/snapshot.rs src/ui/mod.rs
git commit -m "test: add a temporary whole-buffer snapshot harness for the split"
```

---

### Task 3: Extract the `ui` shared layer

Move the primitives every screen depends on, so the screen extractions that follow have somewhere to import from. `framed` and `hint_line` are called by all four `draw_*` functions; the three text primitives are called by every row builder.

**Files:**
- Create: `src/ui/text.rs` — from `draw.rs:145-209`
- Create: `src/ui/chrome.rs` — from `draw.rs:70-114` and `draw.rs:420-431`
- Modify: `src/ui/mod.rs`, `src/ui/draw.rs`

**Interfaces:**
- Produces `crate::ui::text`: `pub(super) fn cell_width(s: &str) -> usize`, `pub(super) fn cut_to_cells(s: &str, width: usize) -> String`, `pub(super) fn clamp_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>>`, `pub(super) fn progress_cells(done: u32, total: u32, width: u16) -> (u16, u16)`
- Produces `crate::ui::chrome`: `pub(super) fn framed(left: Span<'static>, right: Option<Span<'static>>, width: u16, theme: &Theme) -> Block<'static>`, `pub(super) fn hint_line(pairs: &[(&str, &str)], width: u16, theme: &Theme) -> Line<'static>`

- [ ] **Step 1: Create `src/ui/text.rs`**

`progress_cells` belongs here, not with the review rows: it is a pure cell-count
helper with no theme and no spans, and it is called from **both** review
(`progress_line`, `compact_line`) and the done screen (`grade_bar_line`, which Task 4
moves into `src/ui/done.rs`). Putting it in `review::rows` as `pub(super)` would mean
`pub(in crate::ui::review)`, which `ui::done` cannot reach.

Move `cell_width`, `cut_to_cells`, `clamp_spans` and `progress_cells` verbatim — **including their doc comments**, which carry the CJK and halfwidth-katakana reasoning and are the most valuable prose in the file. Add `pub(super)` to each. Header:

```rust
//! Terminal-cell measurement and truncation. Every row builder in `ui` takes
//! a width budget in cells, and `chars().count()` is not that number.

use ratatui::text::Span;
```

- [ ] **Step 2: Create `src/ui/chrome.rs`**

Move `framed` (with its 11-line doc comment about ratatui's title arbitration) and `hint_line` verbatim, adding `pub(super)`. Header:

```rust
//! Chrome shared by every screen: the rounded two-title frame and the
//! key/word hint row.

use crate::render::Theme;
use crate::ui::text::clamp_spans;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders};
```

- [ ] **Step 3: Move the six `framed` tests into `chrome.rs`**

Create a `#[cfg(test)] mod tests` in `chrome.rs` and move these six verbatim from `draw.rs`:
`image_label_is_empty_without_a_picker`, `image_pane_is_framed_and_labelled`, `narrow_image_pane_drops_the_label_but_keeps_the_title`, `a_narrow_card_keeps_the_state_word_whole_and_drops_the_chip`, `an_image_card_drops_a_long_chip_rather_than_cutting_the_state_word`, `a_narrow_deck_box_keeps_its_title_and_drops_the_count`.

They drive the full `draw()` but exist to pin `framed`'s two-title arbitration, which is why they belong here. Their import block:

```rust
#[cfg(test)]
mod tests {
    use crate::app::fake::{app_with, app_with_config, some_card, FakeClient};
    use crate::config::{Action, Config};
    use crate::ui::draw::draw;
    use crate::ui::testsupport::{
        app_with_image, app_with_image_config, buffer_row, buffer_text, wide_pane_config,
    };
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
```

Prune whatever `cargo clippy` reports unused.

- [ ] **Step 4: Wire and re-import**

`src/ui/mod.rs`:
```rust
pub mod draw;

mod chrome;
mod text;

#[cfg(test)]
mod testsupport;
#[cfg(test)]
mod snapshot;

pub use draw::draw;
```

In `src/ui/draw.rs`, delete the five moved functions and add:
```rust
use crate::ui::chrome::{framed, hint_line};
use crate::ui::text::{cell_width, clamp_spans, cut_to_cells};
```

- [ ] **Step 5: Gate**

```bash
cargo test --lib 2>&1 | tail -3
cargo test --lib -- --list 2>/dev/null | sed -n 's/^\(.*\): test$/\1/p' | sed 's/.*:://' | sort | grep -v '^dump_screens$' > /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt
diff /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/test-names-baseline.txt /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt && echo "NAMES IDENTICAL"
```
Expected: `190 passed; 0 failed; 1 ignored` and `NAMES IDENTICAL`.

Then the buffer check. The reference exists from Task 2 onward, so run it after
*every* extraction rather than waiting for Task 5 — a diff here names the task that
caused it instead of leaving four tasks to bisect:

```bash
TANKI_SNAPSHOT=/home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-t3.txt \
  cargo test --lib -- --ignored dump_screens 2>&1 | tail -1
diff /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-before.txt \
     /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-t3.txt && echo "BUFFERS IDENTICAL"
```
Expected: `BUFFERS IDENTICAL`. Treat any difference as a regression in *this* task's
extraction and find it before committing — clock cells included, for the reason given
in Task 5 Step 8.

- [ ] **Step 6: Commit**

```bash
git add src/ui/text.rs src/ui/chrome.rs src/ui/mod.rs src/ui/draw.rs
git commit -m "refactor(ui): extract the shared text and chrome primitives"
```

---

### Task 4: Extract `picker`, `done` and `error`

The three screens that do not need a subdirectory. Each becomes one file holding its `draw_*` function, its own row builders, and its own tests.

**Files:**
- Create: `src/ui/picker.rs` — from `draw.rs:819-980` (constants and row builders) and `draw.rs:982-1093` (`draw_picker`)
- Create: `src/ui/done.rs` — from `draw.rs:621-713` and `draw.rs:715-767`
- Create: `src/ui/error.rs` — from `draw.rs:769-817`
- Modify: `src/ui/mod.rs`, `src/ui/draw.rs`

**Interfaces:**
- Produces: `pub(super) fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect)`, `pub(super) fn draw_done(frame: &mut Frame, reviewed: u32, elapsed: &str, grades: &[u32; 4], theme: &Theme, area: Rect)`, `pub(super) fn draw_error(frame: &mut Frame, message: &str, theme: &Theme, area: Rect)`. Signatures are unchanged from `draw.rs`; only `pub(super)` is added.
- Everything else in each file stays private to it.

- [ ] **Step 1: Create `src/ui/picker.rs`**

Move `TICK_W`, `RAIL_W`, `COUNTS_W`, `count_cols`, `picker_summary_line`, `picker_header_line`, `picker_row_line`, `deck_row_line`, `draw_picker` verbatim with their doc comments. Only `draw_picker` gets `pub(super)`.

```rust
//! The deck picker: `Screen::Picker`. A tree of decks with three
//! right-aligned queue-count columns, a rail-marked selection, and the
//! synthetic "All due" row above it.

use crate::anki::AnkiClient;
use crate::app::{App, DeckRow, Screen};
use crate::render::Theme;
use crate::ui::chrome::{framed, hint_line};
use crate::ui::text::{cell_width, clamp_spans, cut_to_cells};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use ratatui::Frame;
```

- [ ] **Step 2: Move the seven picker tests**

Verbatim from `draw.rs`: `picker_lists_deck_names`, `picker_rows_show_the_queue_split_in_columns`, `picker_marks_the_selected_row_with_a_rail`, `picker_lines_never_exceed_their_width`, `narrow_deck_row_keeps_the_name_over_the_counts`, `cjk_deck_name_cannot_clip_the_counts`, `picker_summary_row_sums_the_collection`.

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{app_with, picker_app, some_card};
    use crate::ui::draw::draw;
    use crate::ui::testsupport::{buffer_row, buffer_text};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
```

- [ ] **Step 3: Create `src/ui/done.rs`**

Move `average_secs`, `done_summary_line`, `GRADE_BAR`, `GRADE_LABEL_W`, `grade_bar_line`, `draw_done` verbatim. Only `draw_done` gets `pub(super)`. Tests: `done_screen_shows_bars_counts_and_elapsed`, `grade_bars_stand_their_numbers_down_rather_than_truncate_them`.

```rust
//! The session summary: `Screen::Done`. Every number here was tallied
//! locally as the grades were pressed, so the screen costs no call to Anki.

use crate::render::Theme;
use crate::ui::chrome::{framed, hint_line};
use crate::ui::text::{cell_width, clamp_spans, progress_cells};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::Paragraph;
use ratatui::Frame;
```

- [ ] **Step 4: Create `src/ui/error.rs`**

Move `draw_error` verbatim with its doc comment, adding `pub(super)`. Test: `error_screen_offers_retry`.

```rust
//! The failure screen: `Screen::Error`. The message is Anki's own words and
//! is reproduced verbatim, so the colour goes on the title instead.

use crate::render::Theme;
use crate::ui::chrome::{framed, hint_line};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::Span;
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;
```

- [ ] **Step 5: Wire and re-import**

`src/ui/mod.rs` gains `mod done; mod error; mod picker;` (alphabetical, alongside `chrome` and `text`). In `draw.rs`, delete the moved items and import the three entry points:

```rust
use crate::ui::done::draw_done;
use crate::ui::error::draw_error;
use crate::ui::picker::draw_picker;
```

- [ ] **Step 6: Gate**

Same three checks as Task 3 Step 5 — tests, name list, and the buffer diff — with the dump written to `screens-t4.txt` instead of `screens-t3.txt`. Expected: `190 passed; 0 failed; 1 ignored`, `NAMES IDENTICAL`, `BUFFERS IDENTICAL`.

- [ ] **Step 7: Commit**

```bash
git add src/ui/picker.rs src/ui/done.rs src/ui/error.rs src/ui/mod.rs src/ui/draw.rs
git commit -m "refactor(ui): extract the picker, done and error screens"
```

---

### Task 5: Extract `ui/review/`

The largest screen, and the one that earns a subdirectory. Note that all seven geometry helpers are review-only — each is called from `draw_review` and nowhere else — which is why they land inside `review/` rather than in a shared "layout helpers" module.

**Files:**
- Create: `src/ui/review/mod.rs` — `draw_review` from `draw.rs:1095-1321`
- Create: `src/ui/review/layout.rs` — from `draw.rs:11-29, 31-35, 37-42, 44-68, 116-129, 131-143, 526-543`
- Create: `src/ui/review/rows.rs` — from `draw.rs:211-250, 252-304, 306-418, 433-458, 460-487, 501-524` (`progress_cells`, formerly at `489-499`, went to `ui/text.rs` in Task 3)
- Create: `src/ui/review/typing.rs` — from `draw.rs:545-592, 594-605`
- Modify: `src/ui/mod.rs`; reduce `src/ui/draw.rs` to the dispatcher

**Interfaces:**
- Produces `crate::ui::review`: `pub(super) fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect)`
- `review::layout` exports, all `pub(super)` (visible throughout `ui::review`): `COMPACT_ROWS: u16`, `image_area_and_body(area: Rect, width_percent: u16) -> (Rect, Rect)`, `review_constraints(height: u16, strip_rows: u16) -> Vec<Constraint>`, `card_block(side: &Side, chip: &str, width: u16, theme: &Theme) -> Block<'static>`, `card_body(area: Rect, framed: bool) -> Rect`, `state_label(side: &Side) -> &'static str`, `expand_rules(text: Text<'static>, width: u16) -> Text<'static>`
- `review::rows` exports, all `pub(super)`: `status_line`, `progress_line`, `compact_line`, `recap_line`, `breadcrumb`, `grade_row` — signatures unchanged. `progress_cells` is **not** here: Task 3 placed it in `ui::text`, because the done screen's `grade_bar_line` calls it too.
- `review::typing` exports: `pub(super) fn type_strip_lines(ta: &TypeAnswerState, side: &Side, theme: &Theme, width: u16) -> Vec<Line<'static>>`; `diff_spans` stays private to `typing.rs`

- [ ] **Step 1: Create `src/ui/review/layout.rs`**

Move the seven items verbatim with doc comments, each `pub(super)`. `card_block` calls `state_label` and `framed`.

```rust
//! The review screen's geometry: the vertical row split, the horizontal
//! text/image split, the card's frame and body inset, and the rule-sentinel
//! expansion that needs the drawn body width.

use crate::app::Side;
use crate::render::{Theme, RULE_SENTINEL};
use crate::ui::chrome::framed;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::Block;
```

Tests, moved verbatim: `image_pane_takes_its_configured_share_of_the_width`, `review_constraints_are_seven_rows_of_chrome_with_a_strip`, `review_constraints_drop_the_strip_when_absent`, `compact_drops_the_gaps_below_the_threshold_only`, `rule_sentinel_expands_to_the_body_width`.

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{app_with, some_card};
    use crate::config::Action;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::buffer_row;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
```

- [ ] **Step 2: Create `src/ui/review/rows.rs`**

Move the six row builders verbatim with doc comments — `compact_line`'s 18-line comment documents the whole stand-down order and must survive intact. All `pub(super)`.

```rust
//! The review screen's rows: the roomy status and progress pair, their
//! compact merge, the question recap, the deck breadcrumb, and the grade
//! buttons.

use crate::render::Theme;
use crate::ui::text::{cell_width, clamp_spans, cut_to_cells};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};
```

Tests, moved verbatim (11): `breadcrumb_keeps_the_deepest_segment_when_truncated`, `breadcrumb_is_untouched_when_it_fits`, `breadcrumb_of_a_single_segment_is_current`, `grade_row_renders_one_entry_per_button`, `grade_row_honours_a_three_button_card`, `grade_row_tolerates_missing_intervals`, `status_line_never_overflows_a_narrow_area`, `cjk_deck_path_cannot_clip_the_status_counts`, `the_compact_row_never_overflows_and_never_cuts_its_count`, `the_compact_row_carries_the_whole_design_frame`, `the_progress_row_stands_its_numbers_down_rather_than_truncate_them`.

Several build a `Span` for the state word directly and need `crate::render::Theme` plus `ratatui::style::Style`; add what the compiler asks for.

- [ ] **Step 3: Create `src/ui/review/typing.rs`**

Move `type_strip_lines` (with its doc comment about why a sentence-length cloze answer must never be the thing truncated) and `diff_spans`.

```rust
//! The type-in-the-answer strip: the input row on the front, the character
//! diff on the back.

use crate::app::{Side, TypeAnswerState};
use crate::render::{DiffKind, DiffSpan, Theme};
use crate::ui::text::cell_width;
use ratatui::text::{Line, Span};
```

Tests, moved verbatim (6): `supported_type_front_header_and_footer_show_enter_check`, `unsupported_type_front_does_not_show_enter_check`, `type_front_shows_input_strip_not_raw_token`, `type_front_uses_a_prompt_and_a_thin_cursor`, `type_back_labels_the_diff_you_and_ans_on_one_row`, `type_back_stacks_the_diff_when_one_row_cannot_hold_it`.

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{
        app_with, some_missing_field_card, some_type_card, LONG_ANSWER,
    };
    use crate::config::Action;
    use crate::render::TypeComparison;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::{buffer_row, buffer_text};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
```

- [ ] **Step 4: Create `src/ui/review/mod.rs`**

Move `draw_review` verbatim, adding `pub(super)`.

```rust
//! The review screen: `Screen::Review`.

mod layout;
mod rows;
mod typing;

use crate::anki::AnkiClient;
use crate::app::{App, Screen, Side};
use crate::render::{Theme, RULE_SENTINEL};
use crate::ui::chrome::{framed, hint_line};
use crate::ui::text::clamp_spans;
use layout::{
    card_block, card_body, expand_rules, image_area_and_body, review_constraints, state_label,
    COMPACT_ROWS,
};
use rows::{compact_line, grade_row, progress_line, recap_line, status_line};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;
use ratatui_image::FilterType;
use typing::type_strip_lines;
```

Tests, moved verbatim (8): `review_footer_shows_interval_labels`, `footer_shows_every_grade_button_on_one_line`, `review_front_titles_the_card_question`, `review_back_titles_the_card_answer_and_keeps_the_question`, `review_header_shows_progress_against_the_session_total`, `review_no_longer_boxes_the_type_strip`, `a_compact_terminal_still_names_the_card_type`, `review_draws_both_rows_of_a_stacked_diff`.

- [ ] **Step 5: Reduce `src/ui/draw.rs` to the dispatcher**

The whole file becomes:

```rust
use crate::anki::AnkiClient;
use crate::app::{App, Screen};
use crate::ui::done::draw_done;
use crate::ui::error::draw_error;
use crate::ui::picker::draw_picker;
use crate::ui::review::draw_review;
use ratatui::Frame;

pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    match &app.screen {
        Screen::Picker { .. } => draw_picker(frame, app, area),
        Screen::Review { .. } => draw_review(frame, app, area),
        Screen::Done {
            reviewed,
            elapsed,
            grades,
        } => draw_done(frame, *reviewed, elapsed, grades, app.theme(), area),
        Screen::Error { message } => draw_error(frame, message, app.theme(), area),
    }
}
```

Its `#[cfg(test)] mod tests` is gone entirely — every test has a new home.

`src/ui/mod.rs` gains `mod review;`.

- [ ] **Step 6: Retire the `image_area_and_body` public path**

`image_area_and_body` is currently `pub fn` inside `pub mod draw`, so
`tanki::ui::draw::image_area_and_body` is part of the crate's public API today, and
`src/config.rs:42` names that exact path in prose. Moving it into `ui::review::layout`
as `pub(super)` inside a private `mod review` removes that path.

**That removal is intended.** The `pub` was incidental — a layout helper with no
external consumer: `tests/live.rs` never touches it, nothing outside the crate depends
on `tanki` as a library, and a private layout helper is the correct end state. Note that
the `--features live` clippy gate cannot catch this one, because `live.rs` does not use
the symbol, so it is being decided here rather than discovered later.

Update the prose at `src/config.rs:42` in the same commit:
`ui::draw::image_area_and_body` → `ui::review::layout::image_area_and_body`.

- [ ] **Step 7: Gate, now including clippy**

```bash
cargo test --lib 2>&1 | tail -3
cargo clippy --all-targets --features live -- -D warnings 2>&1 | tail -5
cargo test --lib -- --list 2>/dev/null | sed -n 's/^\(.*\): test$/\1/p' | sed 's/.*:://' | sort | grep -v '^dump_screens$' > /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt
diff /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/test-names-baseline.txt /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt && echo "NAMES IDENTICAL"
```
Expected: `190 passed; 0 failed; 1 ignored`, clippy clean, `NAMES IDENTICAL`.

- [ ] **Step 8: Verify the buffers are unchanged**

```bash
TANKI_SNAPSHOT=/home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-ui.txt cargo test --lib -- --ignored dump_screens --nocapture 2>&1 | tail -2
diff /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-before.txt /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-ui.txt && echo "BUFFERS IDENTICAL"
```
Expected: `BUFFERS IDENTICAL`. Treat **any** difference as a regression and find it before committing — including a clock cell. The harness resets `App::started` immediately before each draw and pins `Screen::Done`'s baked elapsed string at its call site, so a clock diff would require a single draw to straddle a wall-clock second. That is not a flake to re-run away; it means something now reads the clock that did not before.

- [ ] **Step 9: Commit**

```bash
git add src/ui/
git commit -m "refactor(ui): extract the review screen into its own module tree"
```

---

### Task 6: Split `app/state.rs` into `app/state/`

Child modules, not siblings under `app/`. Rust visibility extends to descendants, so `App`'s 11 private fields — declared in `state/mod.rs` — stay reachable from all three children with **zero widening**. Sibling modules would have forced `pub(super)` onto the fields, exposing them to `deck_tree` and `fake` as well, and the "`image_label` is kept in lockstep with `image`" invariant would stop being enforceable in one module.

**Files:**
- Move: `src/app/state.rs` → `src/app/state/mod.rs` (via `git mv`, so blame follows the bulk)
- Create: `src/app/state/picker.rs`, `src/app/state/review.rs`, `src/app/state/typing.rs`

**Interfaces:**
- `state/mod.rs` keeps: `Side`, `TypeAnswerState`, `Screen` (with its `#[allow(clippy::large_enum_variant)]` and its hand-written `Debug` impl), `App`, and the methods `new`, `should_quit`, `theme`, `image_width_percent`, `config_keymap_action`, `start`, `handle`, `elapsed`, `done_screen`, plus `pub fn format_elapsed`.
- Methods moved out become `pub(super)`, which in a child of `state` means visible throughout `state` and its descendants:
  - `state::picker`: `pub(super) fn handle_picker(&mut self, action: Action) -> Result<()>`, `pub(super) fn return_to_picker(&mut self) -> Result<()>`, `pub(super) fn advance_deck_or_finish(&mut self) -> Result<()>`; plus the free `fn row_at(rows: &[DeckRow], selected: usize) -> Option<&DeckRow>`, private to the module.
  - `state::review`: `pub(super) fn handle_review(&mut self, action: Action) -> Result<()>`, `pub(super) fn enter_front(&mut self, card: CurrentCard)`, `pub(super) fn leave_card(&mut self)`, `pub(super) fn reveal(&mut self) -> Result<()>`, `pub(super) fn grade(&mut self, ease: u8) -> Result<()>`, `pub(super) fn grade_advance(&mut self) -> Result<()>`; plus the free `fn image_pane_label(...)`, private.
  - `state::typing`: `pub fn is_typing(&self) -> bool` and `pub fn type_key(&mut self, key: KeyEvent) -> Result<()>` stay **`pub`** — `run.rs` and `ui/review` call them. Plus the free `build_type_answer(...)`, which needs **`pub(super)`**, not private: its only caller `enter_front` lives in `state::review`. This is not a widening — pre-split it was a bare free `fn` at `state` module scope, so `pub(super)` in `state::typing` (= `pub(in crate::app::state)`) is *exactly* the visibility it already had, and is the unique annotation that preserves it.
- Methods that stay in `mod.rs` need **no** annotation change, for two different reasons: `done_screen` is private-in-`state`, which is already visible to all three children; `elapsed` is `pub` and must stay `pub`, because `ui::review` and the snapshot harness call `app.elapsed()`. Leave both byte-identical.
- `src/app/mod.rs` is unchanged. `pub use state::{App, Screen, Side, TypeAnswerState}` keeps working because those types stay in `state`.

- [ ] **Step 1: Move the file**

```bash
mkdir -p src/app/state
git mv src/app/state.rs src/app/state/mod.rs
cargo test --lib 2>&1 | tail -3
```
Expected: still `190 passed`. Rust resolves `mod state;` to `state/mod.rs` identically, so this step alone changes nothing.

Commit it on its own so the rename is a clean, reviewable step:
```bash
git commit -m "refactor(app): move state.rs to state/mod.rs ahead of the split"
```

- [ ] **Step 2: Declare the children in `state/mod.rs`**

Directly under the existing `use` block:

```rust
mod picker;
mod review;
mod typing;
```

- [ ] **Step 3: Create `src/app/state/picker.rs`**

Move `row_at`, `handle_picker`, `return_to_picker`, `advance_deck_or_finish` verbatim with doc comments. The three methods go in a fresh `impl<C: AnkiClient> App<C> { … }` block and take `pub(super)`.

```rust
//! Picker navigation and the deck-queue transitions into and out of a
//! session.

use crate::anki::AnkiClient;
use crate::app::deck_tree::{parent_path, DeckRow};
use crate::app::state::{App, Screen};
use crate::app::DeckTree;
use crate::config::Action;
use crate::error::Result;
```

Tests, moved verbatim (11): `start_lands_on_picker_with_all_due_and_top_level_rows`, `nested_decks_are_hidden_until_expanded`, `collapse_on_a_leaf_steps_up_to_its_parent`, `selecting_a_nested_deck_reviews_exactly_that_path`, `down_arrow_and_j_move_the_picker_selection`, `session_total_is_captured_from_the_selected_row`, `session_total_survives_a_trip_back_to_the_picker`, `all_due_sums_the_session_total_and_queue_split`, `back_from_review_returns_to_the_picker_and_leaves_ankis_reviewer`, `back_from_done_returns_to_the_picker`, `back_with_nothing_left_due_lands_on_done`, `retry_drops_the_abandoned_session_tree_shape`.

That list is 12 names; `start_lands_on_picker_with_all_due_and_top_level_rows` belongs to `mod.rs` (it tests `start`). Move the other 11 here.

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{app_with, app_with_decks, deck, picker_rows, some_card};
    use crate::app::Side;
    use crate::config::Action;
```

- [ ] **Step 4: Create `src/app/state/review.rs`**

Move `handle_review`, `enter_front`, `leave_card`, `reveal`, `grade`, `grade_advance` into one `impl<C: AnkiClient> App<C>` block with `pub(super)`, plus the free `image_pane_label`. Keep every comment — the `Fix B` / `Fix D` notes and the `last_ease` reasoning are load-bearing.

```rust
//! The card lifecycle: entering a front, revealing the back, grading,
//! suspending and undoing.

use crate::anki::{AnkiClient, CurrentCard};
use crate::app::state::{App, Screen, Side};
use crate::config::Action;
use crate::error::Result;
use crate::render::render_side;
```

Tests, moved verbatim (16): `image_pane_label_names_the_protocol_and_the_pixel_size`, `selecting_a_deck_enters_review_front`, `reveal_resets_scroll`, `reveal_then_grade_advances_and_counts`, `grading_last_card_goes_to_done`, `space_on_back_grades_good`, `space_on_back_grades_good_three_button`, `grade_beyond_button_count_is_ignored`, `undo_error_stays_in_review`, `undo_rolls_back_the_grade_it_took_back`, `undo_without_a_grade_of_ours_changes_no_counter`, `undo_after_a_suspend_leaves_the_earlier_grade_on_the_tally`, `grading_tallies_by_ease_and_counts_reviewed`, `replay_on_the_error_screen_restarts`, `replay_tears_down_the_abandoned_card`, `retry_resets_the_session_clock_and_counters`.

- [ ] **Step 5: Create `src/app/state/typing.rs`**

Move `is_typing` and `type_key` (staying `pub`) plus the free `build_type_answer` with its doc comment about the lazy `ord` closure.

```rust
//! Type-in-the-answer: detecting the token on a card, and routing raw keys
//! into the input buffer while the front is showing.

use crate::anki::{AnkiClient, CurrentCard};
use crate::app::state::{App, Screen, Side, TypeAnswerState};
use crate::error::Result;
use crate::render::typeans;
```

Tests, moved verbatim (11): `entering_a_type_card_enables_typing`, `entering_a_regular_card_does_not_enable_typing`, `type_key_appends_and_backspaces`, `space_is_literal_while_typing`, `enter_reveals_and_computes_exact_match`, `enter_computes_diff_for_wrong_answer`, `cloze_type_card_resolves_expected_from_ordinal`, `cloze_type_card_with_wrong_ordinal_falls_back_to_reveal`, `cards_info_failure_degrades_one_card_not_the_session`, `missing_type_field_is_unsupported`, `esc_while_typing_returns_to_the_picker`.

- [ ] **Step 6: Trim `state/mod.rs`'s test module**

Only four tests stay: `start_lands_on_picker_with_all_due_and_top_level_rows`, `start_with_no_due_decks_goes_to_done`, `elapsed_formats_as_minutes_and_padded_seconds`, `done_screen_carries_the_session_summary`. Delete the rest and prune the imports clippy flags.

- [ ] **Step 7: Fix the stale source doc comment**

`src/app/state/mod.rs`, on `image_width_percent`: `ui::draw`'s → `ui::review`'s.

(`src/config.rs:42` was corrected in Task 5, where `image_area_and_body` actually moved. `class_style.rs:18` and `html.rs:53` reference `draw_review` by name only, which is still correct.)

- [ ] **Step 8: Gate**

```bash
cargo test --lib 2>&1 | tail -3
cargo clippy --all-targets --features live -- -D warnings 2>&1 | tail -5
cargo test --lib -- --list 2>/dev/null | sed -n 's/^\(.*\): test$/\1/p' | sed 's/.*:://' | sort | grep -v '^dump_screens$' > /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt
diff /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/test-names-baseline.txt /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-after.txt && echo "NAMES IDENTICAL"
```
Expected: `190 passed; 0 failed; 1 ignored`, clippy clean, `NAMES IDENTICAL`.

- [ ] **Step 9: Commit**

```bash
git add src/app/state/ src/config.rs
git commit -m "refactor(app): split state.rs into picker, review and typing modules"
```

---

### Task 7: Final verification and harness removal

**Files:**
- Delete: `src/ui/snapshot.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Prove the whole refactor changed no pixel**

```bash
TANKI_SNAPSHOT=/home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-after.txt cargo test --lib -- --ignored dump_screens --nocapture 2>&1 | tail -2
diff /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-before.txt /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-after.txt && echo "BUFFERS IDENTICAL END-TO-END"
```
Expected: `BUFFERS IDENTICAL END-TO-END`. **Do not proceed past any diff, clock cells included** — see Task 5 Step 8 on why a clock difference is not a flake. Bisect with the per-task commits to find which extraction changed output.

- [ ] **Step 2: End-to-end verification against real Anki**

Every gate so far runs against `TestBackend` and `FakeClient`. Two checks exercise the
real thing. AnkiConnect was confirmed reachable (`version` -> 6) when this step was
written; if it is not reachable when you run it, say so and skip to the fallback below.

**2a. The live integration tests.** `tests/live.rs` is `#![cfg(feature = "live")]` and is
the only end-to-end coverage in the repo. It exercises exactly the public paths this
refactor touched — `tanki::run::preflight`, `tanki::ui::draw`, and
`tanki::app::{App, Screen, Side}`:

```bash
cargo test --features live --test live -- --test-threads=1
```
Expected: `4 passed`. Serialise with `--test-threads=1`: all four tests drive the same
Anki instance, and parallel `guiDeckReview` calls race each other.

These tests are **non-mutating by design** — `tests/live.rs:95-96` states they never
grade, so real scheduling cannot change. They do navigate Anki's own window (entering
its reviewer, then returning it to the deck browser), which is the documented purpose of
the file. They do not suspend, undo, or answer anything.

**2b. Render smoke test.** Launch the actual binary in a PTY and confirm it reaches a
correct first frame. `cargo run` from a captured, non-TTY shell is not a valid test:
`Picker::from_query_stdio()` needs a terminal and `enable_raw_mode()` needs a TTY.

Expected with Anki reachable: the deck picker, showing the real collection's top-level
decks, the three queue-count columns, the selection rail on the `All due` row, and the
hint row `j/k move  space review  l/h open/close  q quit`. Cross-check the masthead
totals against Anki's own deck-browser numbers — they must agree, since both come from
`getDeckStats`.

Note what this step does and does not prove. It proves startup, preflight, the real
AnkiConnect round-trip, deck-tree construction from real data, and one full render of
the picker. It does **not** prove interactive input: driving keys into a PTY from an
automated harness is unreliable (characters can be echoed rather than consumed as key
events). Do not claim input verification from it. Input handling is covered by the 190
unit tests and, more strongly, by 2a, which drives `ScrollDown`/`Expand`/`Reveal`/`Back`
through the real client and asserts the resulting `Screen`.

**Fallback if Anki is unreachable.** The process must exit non-zero with the
AnkiConnect/unreachable message on stderr and the terminal restored — no alternate
screen left behind, no panic. Note that it does *not* draw the error screen:
`event_loop` opens with `app.start()?` (`src/run.rs:78`), so a startup failure
propagates out through `run()`, which restores the terminal and returns the error. The
`Screen::Error` funnel only catches failures from `app.handle` inside the loop.

- [ ] **Step 3: Delete the harness**

```bash
git rm src/ui/snapshot.rs
```
Remove the `#[cfg(test)] mod snapshot;` line from `src/ui/mod.rs`. `src/ui/mod.rs` ends as:

```rust
pub mod draw;

mod chrome;
mod done;
mod error;
mod picker;
mod review;
mod text;

#[cfg(test)]
mod testsupport;

pub use draw::draw;
```

- [ ] **Step 4: Final gate**

```bash
cargo test 2>&1 | tail -6
cargo clippy --all-targets --features live -- -D warnings 2>&1 | tail -5
cargo test --lib -- --list 2>/dev/null | sed -n 's/^\(.*\): test$/\1/p' | sed 's/.*:://' | sort > /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-final.txt
diff /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/test-names-baseline.txt /home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/names-final.txt && echo "NAMES IDENTICAL"
```
Note the deliberate absence of a `grep -v '^dump_screens$'` filter here, unlike
every earlier gate: at this point the harness is gone, so an unfiltered list is
what proves it. A surviving `dump_screens` must fail this check.
```bash
```
Expected: `190 passed; 0 failed; 0 ignored` (the ignored harness is gone), clippy clean, `NAMES IDENTICAL`.

- [ ] **Step 5: Confirm the file-size goal is met**

```bash
for f in $(git ls-files src); do case "$f" in *.rs) printf '%6d  %s\n' "$(wc -l < "$f")" "$f";; esac; done | sort -rn | head -8
```
Expected: no file above ~700 total lines; `src/ui/draw.rs` around 25.

- [ ] **Step 6: Commit**

```bash
git add -A src/ui/
git commit -m "test: remove the temporary snapshot harness"
```

---

### Task 8: Update the docs

58 hard-coded references to the two old paths across 19 files, plus two sidebar labels. Every symbol has exactly one destination, so most of this is a lookup, not a judgement call.

**Files:**
- Modify: `site/architecture/{app-state,event-loop,media,rendering-pipeline}.md`
- Modify: `site/contributing/adding-a-screen.md`
- Modify: `site/flows/{error-retry,grade-suspend-undo,image-render,picker-load,review-session,startup,type-answer}.md`
- Modify: `site/walkthrough/app/{index,state,review-actions,fake}.md`
- Modify: `site/walkthrough/ui/{index,layout-helpers,picker,review,done-and-error}.md`
- Modify: `site/walkthrough/{index,config}.md`
- Modify: `site/walkthrough/media/images.md`, `site/walkthrough/render/{html,index,theme,typeans}.md`, `site/walkthrough/app/deck-tree.md`
- Modify: `site/architecture/{anki-client,overview}.md`
- Modify: `site/.vitepress/config.ts:78-79`

**Interfaces:**
- Consumes: the final module layout from Tasks 3-6.

- [ ] **Step 1: Remap every file attribution**

Find them with the built-in `grep` tool, not shell `grep`. `/usr/bin/grep` here is
`pi-uu-grep 0.2.0`, which treats patterns as ERE and exits 0 even when nothing matched,
so a mis-formed pattern reports success and no hits — you would conclude the docs are
already clean and skip the whole task:

**Two passes are required, not one.** The first pass finds *file-path* references;
the second finds *module-path* and *symbol* references, which live in different files.
Running only the first is how this task's file list came to be four files short.

Pass 1 — file paths:

pattern `src/ui/draw\.rs|src/app/state\.rs`, path `site`.

Pass 2 — module paths and moved symbols:

pattern `ui::draw|app::state|image_area_and_body|progress_cells|status_line|compact_line|breadcrumb|type_strip_lines|diff_spans|grade_bar_line|draw_review|draw_picker|draw_done|draw_error`, path `site`.

Pass 3 — bare filenames with no `src/` prefix, which neither earlier pass matches:

pattern `state\.rs|draw\.rs`, path `site`.

Pass 3 is not redundant. Prose routinely writes `app/state.rs` or just `draw.rs` rather
than the full `src/`-prefixed path, and pass 1's anchored pattern misses every one of
them. Running only passes 1 and 2 leaves hits in `walkthrough/media/images.md`,
`walkthrough/render/{html,index,theme,typeans}.md` and `walkthrough/app/deck-tree.md` —
six files, five of which this task's own file list would otherwise omit.

Pass 2 needs judgement that pass 1 does not, because `ui::draw` is still a real module
and is still the dispatcher. Keep a reference that means *the dispatcher* — for example
the Mermaid node `run -->|every frame| ui[ui::draw]` in `architecture/overview.md:17`,
or `ui::draw::draw` in `rendering-pipeline.md:17`. Rewrite a reference that means *the
place a specific thing happens*, because those places all moved:

- `architecture/anki-client.md:96-99` attributes the review header's chip, the status
  row, the grade hints and the interval labels to `ui::draw`. All four are now
  `ui::review` (`rows.rs` for the status row and grade row, `mod.rs` for the chip).
- `architecture/app-state.md:70` says "`ui::draw` is the only other consumer" of `App`.
  Still true of the `ui` module as a whole, but the fields it lists are read by
  `ui::review`, `ui::picker` and `ui::done` now, not by `ui::draw` itself.
- `rendering-pipeline.md:113` names `ui::draw::draw_review`, now `ui::review::draw_review`.
- `walkthrough/config.md:46` links `` `ui::draw::image_area_and_body` `` to the
  layout-helpers page. The symbol is now `ui::review::layout::image_area_and_body`, and
  it is no longer crate-public.
- `walkthrough/index.md:80-82` describes the Layout helpers page as covering "framing,
  width clamping, breadcrumbs, progress cells". Those four now live in four different
  modules — `ui::chrome`, `ui::text`, `ui::review::rows` and `ui::text` respectively —
  so that sentence needs rewriting rather than repointing.
- `architecture/media.md:159-168` links the pane clamp and the `10..=60` arithmetic to
  the layout-helpers page; the clamp is now in `ui::review::layout`.

Apply this table. Where a doc names a symbol *and* the old file, the file becomes:

| symbol(s) named in the doc | new file |
|---|---|
| `draw` | `src/ui/draw.rs` |
| `framed`, `hint_line` | `src/ui/chrome.rs` |
| `clamp_spans`, `cut_to_cells`, `cell_width` | `src/ui/text.rs` |
| `draw_picker`, `picker_summary_line`, `picker_header_line`, `picker_row_line`, `deck_row_line`, `count_cols` | `src/ui/picker.rs` |
| `draw_review` | `src/ui/review/mod.rs` |
| `image_area_and_body`, `review_constraints`, `COMPACT_ROWS`, `card_block`, `card_body`, `expand_rules`, `state_label` | `src/ui/review/layout.rs` |
| `status_line`, `progress_line`, `compact_line`, `recap_line`, `breadcrumb`, `grade_row` | `src/ui/review/rows.rs` |
| `progress_cells` | `src/ui/text.rs` |
| `type_strip_lines`, `diff_spans` | `src/ui/review/typing.rs` |
| `draw_done`, `done_summary_line`, `grade_bar_line`, `average_secs` | `src/ui/done.rs` |
| `draw_error` | `src/ui/error.rs` |
| `Screen`, `Side`, `TypeAnswerState`, `App::new`, `App::start`, `App::handle`, `done_screen`, `format_elapsed` | `src/app/state/mod.rs` |
| `row_at`, `handle_picker`, `return_to_picker`, `advance_deck_or_finish` | `src/app/state/picker.rs` |
| `enter_front`, `reveal`, `grade`, `grade_advance`, `leave_card`, `image_pane_label` | `src/app/state/review.rs` |
| `build_type_answer`, `is_typing`, `type_key` | `src/app/state/typing.rs` |

Where a doc says "all in `src/app/state.rs` unless noted" over a list spanning several destinations (`flows/grade-suspend-undo.md:82,171`, `flows/review-session.md:152`), replace the blanket claim with "all in `src/app/state/` unless noted" and let the per-item lines carry the specific file.

- [ ] **Step 2: Rewrite the three statements that are now false**

`site/walkthrough/ui/index.md:11-22` — the `mod.rs` excerpt is stale and the claim "Everything else `draw.rs` defines … is private (`fn`, not `pub fn`)" is wrong. Replace with the real module list and the actual rule: the screen entry points and shared primitives are `pub(super)`, visible throughout `ui` and nowhere outside it. Show the new `mod.rs` verbatim.

`site/walkthrough/app/review-actions.md:5-8` — "split across two pages because `state.rs` is one of the two largest source files in the crate" is obsolete. It is now split across two pages because it is two files: say the page covers `src/app/state/review.rs` and retitle the H1 from `` `src/app/state.rs` — review actions `` to `` `src/app/state/review.rs` ``.

`site/walkthrough/app/fake.md:119-120` — "consumed by the test modules in `state.rs`" is now four modules under `app/state/` plus five under `ui/`. Also add the builders this task's Task 1 moved in (`deck`, `app_with`, `app_with_decks`, `app_with_config`, `picker_app`, `picker_rows`, `press`, `enter_type_front`, `some_long_type_card`, `LONG_ANSWER`) to that page's public-surface table — it currently documents only `FakeClient` and the card fixtures.

- [ ] **Step 3: Rewrite `site/contributing/adding-a-screen.md`**

This page tells a contributor exactly where to edit, and both locations moved. Step 1 becomes `src/app/state/mod.rs` for the `Screen` variant. Step 4 becomes: add the match arm in `src/ui/draw.rs`, then create `src/ui/<screen>.rs` holding the new `draw_<screen>` as `pub(super)`, reusing `framed`/`hint_line` from `src/ui/chrome.rs` and the measurement helpers from `src/ui/text.rs`. Step 5 becomes: state tests next to the handler in `src/app/state/`, render tests next to the screen in `src/ui/`, using the builders in `src/app/fake.rs` and the buffer readers in `src/ui/testsupport.rs`.

- [ ] **Step 4: Retitle the walkthrough pages and fix the sidebar**

No pages are added or removed. Retitle:
- `walkthrough/ui/layout-helpers.md` — now covers three files: `src/ui/text.rs`, `src/ui/chrome.rs`, `src/ui/review/layout.rs`. Title it for the concept, and name all three in the opening line.
- `walkthrough/ui/picker.md` → `src/ui/picker.rs`
- `walkthrough/ui/review.md` → `src/ui/review/` (four files)
- `walkthrough/ui/done-and-error.md` → `src/ui/done.rs` + `src/ui/error.rs`
- `walkthrough/ui/index.md` → `src/ui/mod.rs` + `src/ui/draw.rs`
- `walkthrough/app/state.md` → `src/app/state/mod.rs`
- `walkthrough/app/review-actions.md` → `src/app/state/review.rs`

Each of those pages opens with "One part of `src/ui/draw.rs` (see [UI dispatch](/walkthrough/ui/index))" — that framing is now wrong and should read as its own file within the `ui` module.

`site/.vitepress/config.ts:78-79`: `state.rs` → `state/mod.rs`, and `state.rs — review actions` → `state/review.rs`. Leave the `link:` values alone so no URLs break.

Note the two `app/state/` modules with **no** walkthrough page: `picker.rs` and `typing.rs`. The picker handler is currently documented on `walkthrough/app/state.md` and typing on `review-actions.md`. Keep it that way — moving prose between pages is a separate decision — but say on each page which file the prose now describes.

- [ ] **Step 5: Build the site**

```bash
cd site && pnpm install && pnpm docs:build 2>&1 | tail -15
```
Expected: build completes, no dead-link errors. VitePress fails the build on a broken internal link, which is the check that the retitles did not break navigation.

- [ ] **Step 6: Commit**

```bash
cd .. && git add site/
git commit -m "docs: retarget file references at the split ui and state modules"
```

---

## Self-Review

**Spec coverage.** Every section of `docs/plans/2026-09-02-module-split-design.md` maps to a task: the `ui/` target layout → Tasks 3-5; the `app/state/` target layout → Task 6; test relocation and the builder dedup → Task 1 plus the per-file test lists in Tasks 3-6; the migration order → Tasks 1-6 in order; verification → Task 2 (capture) and Task 7 (compare); docs impact → Task 8. The design's non-goals (no `Session` substruct, no mid-tier file changes, no test renames) appear in Global Constraints.

**Placeholder scan.** No TBDs. Every new file has its `use` block and item list written out; every test move names the tests explicitly; every gate names its command and expected output. The one deliberate deferral — which `use` lines to prune — is delegated to `cargo clippy -- -D warnings`, a mechanical authority, not to the implementer's judgement.

**Type consistency.** `app_with` is the single builder name throughout (Task 1 Step 5 renames `draw.rs`'s `app` to match `state.rs`'s existing `app_with`; no task refers to a bare `app(`). `buffer_row`/`buffer_text` keep their names and live in `ui::testsupport` in every task that uses them. `draw_picker`/`draw_review`/`draw_done`/`draw_error` keep their exact pre-refactor signatures, which is what lets Task 5 Step 5's dispatcher be written out verbatim. `state_label` is listed in `review/layout.rs`'s exports and imported by `review/mod.rs`, not by `rows.rs` — `compact_line` takes the state word as a `Span` parameter rather than deriving it.

**One risk called out, and since narrowed.** The harness pins the session clock by resetting `App::started` before each draw. That alone did not cover `Screen::Done`, whose `elapsed` is a `String` baked when the session ends, so Task 2's review found the `done` sections were relying on a sub-millisecond race; fix round 2 pins that string explicitly at its call site. What remains is only that a single draw straddling a wall-clock second would shift one cell — which Tasks 5 and 7 now treat as a regression to investigate rather than a flake to re-run away.
