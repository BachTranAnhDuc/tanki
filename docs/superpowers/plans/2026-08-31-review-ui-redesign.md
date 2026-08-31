# Review UI Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restyle and re-lay-out tanki's review screen so colour carries meaning (state, queue, grades, typing, card content) while chrome stays grey, reclaiming a row of border budget for the card.

**Architecture:** No new AnkiConnect calls and no event-loop change. `DeckTree` starts carrying the new/learn/review split it already receives; `App` gains three plain session fields; `src/ui/draw.rs` is re-laid-out around pure, unit-testable helpers (`status_line`, `progress_cells`, `grade_row`, `review_constraints`) and one bordered card instead of three boxes.

**Tech Stack:** Rust 2021, ratatui 0.30.2, ratatui-image 11.0.6, crossterm; tests use `ratatui::backend::TestBackend` plus the in-repo `App::fake::FakeClient`.

**Spec:** `docs/superpowers/specs/2026-08-31-review-ui-redesign-design.md`
**Wireframe:** `docs/superpowers/specs/2026-08-31-review-ui-redesign-wireframe.html` (open it; the 80-column frames are the acceptance target)

## Global Constraints

- Terminal width target is **80 columns**; no rendered line may exceed the area width.
- **Chrome is never coloured.** Borders, rules and the progress track use `theme.rule` / `theme.dim` only.
- Colour vocabularies, fixed: state = blue front / green back; queue = blue new / red learn / green review; grades = red / peach / green / blue for again / hard / good / easy; typing = green matched / red wrong / yellow-underline missing.
- New UI styles live in `src/render/theme.rs` as compiled defaults. They are **not** wired to `[styles."<class>"]` — that table feeds `ClassMap` (card HTML classes) only.
- Grade entries rendered must equal `card.buttons.len()`, never a hardcoded 4.
- No test asserts a concrete colour value; assert structure, counts and widths.
- Run only the crate's own tests: `cargo test --lib`. `tests/live.rs` needs a running Anki and is out of scope — never invoke it.
- After each task: `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must be clean.
- Commit after every task, using the message given in the task's final step.

---

## File Structure

| File | Responsibility | Change |
|---|---|---|
| `src/app/deck_tree.rs` | deck hierarchy, visible rows | `DeckNode`/`DeckRow` carry `new`/`learn`/`review`; `insert` signature widens |
| `src/app/state.rs` | app state, actions | `session_total`, `started`, `grades`; `Screen::Done` payload widens; `Action::Replay` retries on `Error` |
| `src/render/theme.rs` | terminal styles | new `state_front`, `state_back`, `grades[4]`, `queue_new`, `queue_learn`, `queue_review`, `key` |
| `src/ui/draw.rs` | all drawing | new helpers + rewritten `draw_review`, `draw_picker`, done and error screens |
| `README.md`, `config.example.toml` | user docs | describe the new screen and the `r`-retries-on-error binding |

Everything stays in existing files. `draw.rs` grows; it is already the single drawing module and splitting it is a separate refactor.

---

### Task 1: Deck rows carry the queue split

**Files:**
- Modify: `src/app/deck_tree.rs:10-19` (`DeckNode`), `:28-36` (`DeckRow`), `:41-49` (`build`), `:110-136` (`insert`), `:156-170` (`push_rows`)
- Test: `src/app/deck_tree.rs` (existing `mod tests` at `:205`)

**Interfaces:**
- Consumes: `crate::anki::DeckStat { new_count, learn_count, review_count }` (`src/anki/types.rs:39-45`)
- Produces: `DeckRow { path, leaf, depth, due, new: u32, learn: u32, review: u32, has_children, expanded }` — Task 8 draws these three columns. `due` keeps its current meaning (`DeckStat::total()`), so pruning and every existing caller are unaffected.

- [ ] **Step 1: Write the failing test**

Add to `mod tests` in `src/app/deck_tree.rs`:

```rust
#[test]
fn rows_carry_the_queue_split() {
    let stats = vec![
        DeckStat { deck_id: 1, name: "Spanish".into(), new_count: 4, learn_count: 3, review_count: 33 },
        DeckStat { deck_id: 2, name: "Spanish::Verbs".into(), new_count: 1, learn_count: 0, review_count: 9 },
    ];
    let mut tree = DeckTree::build(&stats);
    tree.set_expanded("Spanish", true);
    let rows = tree.visible_rows();

    let parent = &rows[0];
    assert_eq!((parent.new, parent.learn, parent.review), (4, 3, 33));
    assert_eq!(parent.due, 40, "due stays the aggregate total");

    let child = &rows[1];
    assert_eq!((child.new, child.learn, child.review), (1, 0, 9));
    assert_eq!(child.due, 10);
}

#[test]
fn synthesized_ancestor_has_a_zero_split() {
    // "Word Skills" has no stat row of its own; it exists only as a parent.
    let stats = vec![DeckStat {
        deck_id: 1,
        name: "Word Skills::Taste".into(),
        new_count: 2,
        learn_count: 1,
        review_count: 5,
    }];
    let rows = DeckTree::build(&stats).visible_rows();
    let root = &rows[0];
    assert_eq!(root.leaf, "Word Skills");
    assert_eq!((root.new, root.learn, root.review, root.due), (0, 0, 0, 0));
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib deck_tree`
Expected: FAIL — `no field 'new' on type 'DeckRow'`.

- [ ] **Step 3: Widen the node, the row and the insert path**

In `src/app/deck_tree.rs`, add the three fields to both structs and thread them through. `DeckNode`:

```rust
/// One deck in the tree. `due` is `DeckStat::total()`, i.e. already the
/// aggregate over subdecks, so a parent row is meaningful on its own.
/// `new`/`learn`/`review` are the same aggregate, split into Anki's three
/// queues; a synthesized ancestor with no stat row of its own keeps zeros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckNode {
    pub leaf: String,
    pub path: String,
    pub due: u32,
    pub new: u32,
    pub learn: u32,
    pub review: u32,
    pub children: Vec<DeckNode>,
    pub expanded: bool,
}
```

`DeckRow` gains the same three `pub new: u32, pub learn: u32, pub review: u32`.

`build` passes the stat straight through:

```rust
pub fn build(stats: &[DeckStat]) -> DeckTree {
    let mut roots: Vec<DeckNode> = Vec::new();
    for stat in stats {
        insert(&mut roots, &stat.name, stat);
    }
    prune(&mut roots);
    sort_level(&mut roots);
    DeckTree { roots }
}
```

`insert` takes the stat instead of a bare total. Only the signature, the zero-initializer and the leaf assignment change:

```rust
fn insert(roots: &mut Vec<DeckNode>, name: &str, stat: &DeckStat) {
    let mut level = roots;
    let mut cursor = 0usize;
    let mut segments = name.split("::").peekable();
    while let Some(segment) = segments.next() {
        let end = cursor + segment.len();
        let path = &name[..end];
        cursor = end + "::".len();
        let idx = match level.iter().position(|n| n.leaf == segment) {
            Some(idx) => idx,
            None => {
                level.push(DeckNode {
                    leaf: segment.to_string(),
                    path: path.to_string(),
                    due: 0,
                    new: 0,
                    learn: 0,
                    review: 0,
                    children: Vec::new(),
                    expanded: false,
                });
                level.len() - 1
            }
        };
        if segments.peek().is_none() {
            level[idx].due = stat.total();
            level[idx].new = stat.new_count;
            level[idx].learn = stat.learn_count;
            level[idx].review = stat.review_count;
        }
        level = &mut level[idx].children;
    }
}
```

`push_rows` copies the three fields into the row alongside `due`.

- [ ] **Step 4: Fix the existing tests that build `DeckNode` literals**

Run: `cargo test --lib deck_tree`
Any existing test constructing a `DeckNode` by literal now fails to compile. Add `new: 0, learn: 0, review: 0` to those literals — do not change their assertions.
Expected after fixing: PASS, all `deck_tree` tests.

- [ ] **Step 5: Verify nothing else broke**

Run: `cargo test --lib`
Expected: PASS. `prune` still keys on `due`, so pruning behaviour is unchanged.

- [ ] **Step 6: Commit**

```bash
git add src/app/deck_tree.rs
git commit -m "feat(picker): deck rows carry Anki's new/learn/review split"
```

---

### Task 2: Session metrics on `App`

**Files:**
- Modify: `src/app/state.rs:77-95` (`App` struct), `:101-122` (`new`), `:38-56` (`Screen::Done`), `:214-224` (picker `Reveal`), `:240-264` (`return_to_picker`), `:268-281` (`advance_deck_or_finish`), `:479-489` (`grade_advance`)
- Test: `src/app/state.rs` (existing `mod tests` at `:583`)

**Interfaces:**
- Consumes: `DeckRow.due` (Task 1 leaves `due` unchanged), `DeckTree::visible_rows`
- Produces, all on `App`:
  - `pub session_total: u32` — cards due in the chosen subtree when the session started; `0` means "unknown", and callers must render `reviewed` alone rather than `n/0`.
  - `pub started: std::time::Instant`
  - `pub grades: [u32; 4]` — tallies indexed `ease - 1`.
  - `pub fn elapsed(&self) -> String` — `"m:ss"`.
  - `Screen::Done { reviewed: u32, elapsed: String, grades: [u32; 4] }` — Task 9 draws this.

- [ ] **Step 1: Write the failing tests**

Add to `mod tests` in `src/app/state.rs`:

```rust
#[test]
fn session_total_is_captured_from_the_selected_row() {
    let decks = vec![
        DeckStat { deck_id: 1, name: "Spanish".into(), new_count: 1, learn_count: 1, review_count: 1 },
    ];
    let mut a = App::new(
        FakeClient::new(decks, vec![some_card(1)]),
        Config::default(),
        std::path::PathBuf::from("/tmp"),
    )
    .unwrap();
    a.start().unwrap();
    a.handle(Action::ScrollDown).unwrap(); // move off "All due" onto Spanish
    a.handle(Action::Reveal).unwrap(); // enter the deck
    assert_eq!(a.session_total, 3, "3 due in Spanish at entry");
}

#[test]
fn grading_tallies_by_ease_and_counts_reviewed() {
    let decks = vec![
        DeckStat { deck_id: 1, name: "Spanish".into(), new_count: 0, learn_count: 0, review_count: 2 },
    ];
    let mut a = App::new(
        FakeClient::new(decks, vec![some_card(1), some_card(2)]),
        Config::default(),
        std::path::PathBuf::from("/tmp"),
    )
    .unwrap();
    a.start().unwrap();
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap(); // front
    a.handle(Action::Reveal).unwrap(); // back
    a.handle(Action::Grade(1)).unwrap(); // again
    a.handle(Action::Reveal).unwrap(); // back of card 2
    a.handle(Action::Grade(3)).unwrap(); // good
    assert_eq!(a.grades, [1, 0, 1, 0]);
    assert_eq!(a.reviewed, 2);
}

#[test]
fn elapsed_formats_as_minutes_and_padded_seconds() {
    assert_eq!(format_elapsed(0), "0:00");
    assert_eq!(format_elapsed(9), "0:09");
    assert_eq!(format_elapsed(59), "0:59");
    assert_eq!(format_elapsed(60), "1:00");
    assert_eq!(format_elapsed(671), "11:11");
}

#[test]
fn done_screen_carries_the_session_summary() {
    let decks = vec![
        DeckStat { deck_id: 1, name: "Spanish".into(), new_count: 0, learn_count: 0, review_count: 1 },
    ];
    let mut a = App::new(
        FakeClient::new(decks, vec![some_card(1), None]),
        Config::default(),
        std::path::PathBuf::from("/tmp"),
    )
    .unwrap();
    a.start().unwrap();
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    a.handle(Action::Reveal).unwrap();
    a.handle(Action::Grade(4)).unwrap(); // easy; queue then runs dry -> Done
    match &a.screen {
        Screen::Done { reviewed, grades, .. } => {
            assert_eq!(*reviewed, 1);
            assert_eq!(*grades, [0, 0, 0, 1]);
        }
        other => panic!("expected Done, got {other:?}"),
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib state`
Expected: FAIL — `no field 'session_total'`, `cannot find function 'format_elapsed'`.

- [ ] **Step 3: Add the fields and the formatter**

In `src/app/state.rs`, add to `App` (after `pub reviewed: u32`):

```rust
    /// Cards due in the chosen subtree when the session started, from the
    /// `DeckStat` rows the picker already fetched. `0` means unknown (the
    /// synthetic "All due" row across a rebuilt tree), and the UI must then
    /// show `reviewed` alone rather than `n/0`.
    pub session_total: u32,
    pub started: std::time::Instant,
    /// Grade tallies indexed `ease - 1`, for the session summary.
    pub grades: [u32; 4],
```

Initialize in `new`: `session_total: 0, started: std::time::Instant::now(), grades: [0; 4],`.

Add the free function next to `build_type_answer`:

```rust
/// `m:ss`. Sessions run minutes, not hours, so no hour field.
pub fn format_elapsed(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}
```

And the method on `App`:

```rust
    pub fn elapsed(&self) -> String {
        format_elapsed(self.started.elapsed().as_secs())
    }
```

- [ ] **Step 4: Capture the total on deck entry and tally on grade**

In `handle_picker`'s `Action::Reveal` arm (`state.rs:214-224`), the row is already resolved — capture the total there. Replace the arm body with:

```rust
                Action::Reveal => {
                    // Remember the shape so `Back` can restore it after the
                    // rebuild that refreshes due counts.
                    self.saved_picker = Some((tree.expanded_paths(), *selected));
                    let row = row_at(&rows, *selected);
                    // "All due" has no row of its own; sum the visible roots.
                    let total = match row {
                        Some(row) => row.due,
                        None => rows.iter().filter(|r| r.depth == 0).map(|r| r.due).sum(),
                    };
                    let queue = Some(match row {
                        // Anki's `guiDeckReview` recurses into subdecks itself,
                        // so one qualified path covers the selected subtree.
                        Some(row) => vec![row.path.clone()],
                        None => tree.root_paths(),
                    });
                    self.session_total = total;
                    queue
                }
```

`self.session_total` is assigned inside the block that mutably borrows `self.screen`; if the borrow checker rejects it, hoist `total` out of the block next to `queue` and assign after the block — the block already returns a value, so widen it to a tuple `(queue, total)`.

Reset the clock and tallies for the new session in the same place, immediately before `self.advance_deck_or_finish()?` in `handle_picker`:

```rust
        if let Some(mut queue) = queue {
            queue.reverse(); // popped from the back
            self.deck_queue = queue;
            self.started = std::time::Instant::now();
            self.reviewed = 0;
            self.grades = [0; 4];
            self.advance_deck_or_finish()?;
        }
```

In `grade` (`state.rs:458-477`), tally after the answer is accepted and before advancing:

```rust
        self.client.gui_answer_card(ease)?;
        if let Some(slot) = self.grades.get_mut((ease as usize).saturating_sub(1)) {
            *slot += 1;
        }
        self.grade_advance()?;
```

- [ ] **Step 5: Widen `Screen::Done`**

In the `Screen` enum (`state.rs:38-56`):

```rust
    Done {
        reviewed: u32,
        elapsed: String,
        grades: [u32; 4],
    },
```

Add a private constructor on `App` so the three construction sites stay in step:

```rust
    fn done_screen(&self) -> Screen {
        Screen::Done {
            reviewed: self.reviewed,
            elapsed: self.elapsed(),
            grades: self.grades,
        }
    }
```

Replace every `Screen::Done { reviewed: … }` construction with `self.done_screen()`: `advance_deck_or_finish` (`:277`), `return_to_picker` (`:252`), and `start`'s empty-tree branch (`:142`). `new`'s placeholder (`:115`) cannot call `self` — use `Screen::Done { reviewed: 0, elapsed: String::new(), grades: [0; 4] }` there, keeping the existing `// replaced by start()` comment.

Update the `impl std::fmt::Debug for Screen` arm (`state.rs:58-75`) for the new fields if it names them.

- [ ] **Step 6: Run the tests**

Run: `cargo test --lib`
Expected: PASS. Fix any `Screen::Done` pattern in existing tests by adding `..` to the pattern.

- [ ] **Step 7: Commit**

```bash
git add src/app/state.rs
git commit -m "feat(app): session total, clock and grade tallies"
```

---

### Task 3: `status_line` and `progress_cells` helpers

**Files:**
- Modify: `src/ui/draw.rs:21-36` (replaces `header_line`), `src/render/theme.rs:3-20` and `:22-49`
- Test: `src/ui/draw.rs` `mod tests` (`:283`), replacing `deep_deck_path_keeps_the_header_hint` and `short_deck_path_is_not_truncated`

**Interfaces:**
- Consumes: `App { reviewed, session_total, grades }`, `Theme`
- Produces:
  - `fn breadcrumb(deck: &str, width: usize) -> Vec<(bool, String)>` — segments in order, `bool` = "is the last (current) segment"; truncated from the left with a leading `…` segment when needed.
  - `fn progress_cells(done: u32, total: u32, width: u16) -> (u16, u16)` — `(filled, track)`, summing to `width`.
  - `Theme` gains `state_front`, `state_back`, `grades: [Style; 4]`, `queue_new`, `queue_learn`, `queue_review`, `key`.

- [ ] **Step 1: Write the failing tests**

Replace the two `header_line` tests in `src/ui/draw.rs` `mod tests` with:

```rust
#[test]
fn breadcrumb_keeps_the_deepest_segment_when_truncated() {
    let deck = "Word Skills::02 - SENSES::2.2 - Taste";
    let segs = breadcrumb(deck, 24);
    let rendered: String = segs
        .iter()
        .map(|(_, s)| s.as_str())
        .collect::<Vec<_>>()
        .join(" \u{203a} ");
    assert!(rendered.chars().count() <= 24, "overflows: {rendered:?}");
    assert!(rendered.contains("2.2 - Taste"), "deepest lost: {rendered:?}");
    assert!(rendered.starts_with('\u{2026}'), "not left-truncated: {rendered:?}");
    assert!(segs.last().unwrap().0, "last segment must be flagged current");
}

#[test]
fn breadcrumb_is_untouched_when_it_fits() {
    let segs = breadcrumb("Spanish::Verbs", 40);
    assert_eq!(
        segs,
        vec![(false, "Spanish".to_string()), (true, "Verbs".to_string())]
    );
}

#[test]
fn breadcrumb_of_a_single_segment_is_current() {
    assert_eq!(breadcrumb("Spanish", 40), vec![(true, "Spanish".to_string())]);
}

#[test]
fn progress_cells_split_the_track() {
    assert_eq!(progress_cells(0, 40, 20), (0, 20));
    assert_eq!(progress_cells(40, 40, 20), (20, 0));
    assert_eq!(progress_cells(12, 40, 20), (6, 14));
    // Unknown total must not divide by zero, and must not claim progress.
    assert_eq!(progress_cells(3, 0, 20), (0, 20));
    // More reviewed than the entry total (daily limits shift under us).
    assert_eq!(progress_cells(50, 40, 20), (20, 0));
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib draw`
Expected: FAIL — `cannot find function 'breadcrumb'`.

- [ ] **Step 3: Implement the helpers**

In `src/ui/draw.rs`, delete `header_line` (`:21-36`) and add:

```rust
/// Splits a `::`-qualified deck path into breadcrumb segments, flagging the
/// last one as the current deck. When the joined form would exceed `width`,
/// leading segments are dropped and replaced by a single `…` segment: the
/// deepest name is the informative one, so truncation eats ancestors first.
fn breadcrumb(deck: &str, width: usize) -> Vec<(bool, String)> {
    let parts: Vec<&str> = deck.split("::").collect();
    let sep = 3; // " › "
    let joined = |from: usize| -> usize {
        parts[from..].iter().map(|p| p.chars().count()).sum::<usize>()
            + sep * (parts.len() - from).saturating_sub(1)
    };
    let mut from = 0;
    // Keep dropping ancestors while the rest still does not fit, but never
    // drop the deepest segment: an over-long leaf is shown in full and the
    // caller's fill absorbs it.
    while from + 1 < parts.len() && joined(from) + if from > 0 { 1 + sep } else { 0 } > width {
        from += 1;
    }
    let mut out: Vec<(bool, String)> = Vec::with_capacity(parts.len() - from + 1);
    if from > 0 {
        out.push((false, "\u{2026}".to_string()));
    }
    let last = parts.len() - 1;
    for (i, part) in parts.iter().enumerate().skip(from) {
        out.push((i == last, (*part).to_string()));
    }
    out
}

/// Splits a progress track into `(filled, remaining)` cells. `total == 0`
/// means the session total is unknown, which shows as an empty track rather
/// than a full or panicking one.
fn progress_cells(done: u32, total: u32, width: u16) -> (u16, u16) {
    if total == 0 {
        return (0, width);
    }
    let done = done.min(total) as u64;
    let filled = ((done * width as u64) / total as u64) as u16;
    (filled, width - filled)
}
```

- [ ] **Step 4: Add the UI styles to `Theme`**

In `src/render/theme.rs`, add to the struct:

```rust
    /// Blue: the front of a card is a question being asked.
    pub state_front: Style,
    /// Green: the back of a card is the answer.
    pub state_back: Style,
    /// again / hard / good / easy, in Anki's own colours.
    pub grades: [Style; 4],
    pub queue_new: Style,
    pub queue_learn: Style,
    pub queue_review: Style,
    /// Key letters in hint rows.
    pub key: Style,
```

And to `Default`:

```rust
            state_front: Style::default()
                .fg(Color::Blue)
                .add_modifier(Modifier::BOLD),
            state_back: Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
            grades: [
                Style::default().fg(Color::Red),
                Style::default().fg(Color::Rgb(250, 179, 135)),
                Style::default().fg(Color::Green),
                Style::default().fg(Color::Blue),
            ],
            queue_new: Style::default().fg(Color::Blue),
            queue_learn: Style::default().fg(Color::Red),
            queue_review: Style::default().fg(Color::Green),
            key: Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
```

- [ ] **Step 5: Run the tests**

Run: `cargo test --lib`
Expected: the new helper tests PASS. `draw_review` still calls `header_line`, so compilation fails there — leave it broken only if the next task follows immediately; otherwise stub the header call as `let _ = breadcrumb(&card.deck_name, chunks[0].width as usize);` and keep the old string header until Task 4. Prefer doing Task 4 in the same session.

- [ ] **Step 6: Commit**

```bash
git add src/ui/draw.rs src/render/theme.rs
git commit -m "feat(ui): breadcrumb and progress helpers, UI theme styles"
```

---

### Task 4: Re-lay-out `draw_review`

**Files:**
- Modify: `src/ui/draw.rs:147-281` (`draw_review`), `:108-112` (`bordered`)
- Test: `src/ui/draw.rs` `mod tests`

**Interfaces:**
- Consumes: `breadcrumb`, `progress_cells` (Task 3), `App { reviewed, session_total, elapsed() }` (Task 2)
- Produces:
  - `fn review_constraints(height: u16, has_strip: bool) -> Vec<Constraint>` — the vertical split; compact below the threshold.
  - `const COMPACT_ROWS: u16 = 26;`
  - `fn card_block(state: &str, chip: &str, theme: &Theme, side: &Side) -> Block<'static>` — rounded borders, dim title left, dim chip right.
  - `fn state_label(side: &Side) -> &'static str` — `"question"` / `"answer"`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn review_front_titles_the_card_question() {
    let mut a = app(vec![some_card(1)]);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("question"), "no state title:\n{text}");
    assert!(!text.contains("answer"), "front must not say answer:\n{text}");
}

#[test]
fn review_back_titles_the_card_answer_and_keeps_the_question() {
    let mut a = app(vec![some_card(1)]);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    a.handle(Action::Reveal).unwrap();
    let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("answer"), "no state title:\n{text}");
    // `fake::card` renders question "<p>Q1</p>" and answer "<p>A1</p>", so the
    // recap is what proves the question survived the reveal.
    assert!(text.contains("Q1"), "question recap lost:\n{text}");
    assert!(text.contains("A1"), "answer body missing:\n{text}");
}

#[test]
fn review_header_shows_progress_against_the_session_total() {
    let mut a = app(vec![some_card(1)]);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("0/3"), "no n/total:\n{text}");
}

#[test]
fn review_no_longer_boxes_the_type_strip() {
    let mut a = app(vec![some_type_card(1)]);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(!text.contains("type-answer"), "strip still boxed:\n{text}");
}

#[test]
fn review_constraints_are_seven_rows_of_chrome_with_a_strip() {
    let c = review_constraints(30, true);
    assert_eq!(c.len(), 8, "status, bar, gap, card, gap, strip, rule, keys");
    assert_eq!(c[3], Constraint::Min(3), "the card takes the slack");
}

#[test]
fn review_constraints_drop_the_strip_when_absent() {
    let c = review_constraints(30, false);
    assert_eq!(c.len(), 7);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib draw`
Expected: FAIL — `cannot find function 'review_constraints'`; the title assertions fail.

- [ ] **Step 3: Implement the layout**

Add above `draw_review` in `src/ui/draw.rs`:

```rust
/// Terminals shorter than this lose the card's frame and both gap rows.
const COMPACT_ROWS: u16 = 26;

fn state_label(side: &Side) -> &'static str {
    match side {
        Side::Front => "question",
        Side::Back => "answer",
    }
}

/// Vertical split for the review screen: status, progress, gap, card, gap,
/// [strip], rule, keys. `has_strip` is false on a non-type front, which has
/// nothing to put between the card and the hint row.
fn review_constraints(height: u16, has_strip: bool) -> Vec<Constraint> {
    let mut c = vec![
        Constraint::Length(1), // status
        Constraint::Length(1), // progress
    ];
    if height >= COMPACT_ROWS {
        c.push(Constraint::Length(1)); // gap
    }
    c.push(Constraint::Min(3)); // card
    if height >= COMPACT_ROWS {
        c.push(Constraint::Length(1)); // gap
    }
    if has_strip {
        c.push(Constraint::Length(1));
    }
    c.push(Constraint::Length(1)); // rule
    c.push(Constraint::Length(1)); // keys
    c
}

/// Rounded, grey-bordered card frame: state word on the left, card-type chip
/// on the right. Colour lives on the title word, never on the border.
fn card_block(side: &Side, chip: &str, theme: &Theme) -> Block<'static> {
    let state = match side {
        Side::Front => Span::styled(state_label(side), theme.state_front),
        Side::Back => Span::styled(state_label(side), theme.state_back),
    };
    Block::default()
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(theme.rule)
        .title(Line::from(vec![Span::raw(" "), state, Span::raw(" ")]))
        .title_top(
            Line::from(vec![
                Span::raw(" "),
                Span::styled(chip.to_string(), theme.dim),
                Span::raw(" "),
            ])
            .right_aligned(),
        )
}
```

Then rewrite `draw_review`'s body in this order, reusing the existing text/image/type logic verbatim where it is unchanged:

1. `let is_type = …; let type_front = app.is_typing();` (unchanged, `:148-159`).
2. `let has_strip = is_type;` and `let chunks = Layout::default().direction(Direction::Vertical).constraints(review_constraints(area.height, has_strip)).split(area);`
3. Index the rows by name, computed from the constraint list rather than hardcoded: keep a small `let compact = area.height < COMPACT_ROWS;` and derive `let card_i = if compact { 2 } else { 3 };` etc. Assign `status_i = 0`, `bar_i = 1`, `keys_i = chunks.len() - 1`, `rule_i = chunks.len() - 2`, and `strip_i = if has_strip { Some(chunks.len() - 3) } else { None }`.
4. **Status row.** Build one `Line` from the breadcrumb segments (`theme.dim` for ancestors, `theme.bold` for the current), then the queue counts right-aligned. Widths come from `chunks[0].width`; pad with a raw spacer span so the counts sit at the right edge:

```rust
    if let Screen::Review { card, .. } = &app.screen {
        let theme = app.theme().clone();
        let counts_txt = format!(
            "new {} \u{b7} lrn {} \u{b7} due {}",
            app.queue_new, app.queue_learn, app.queue_review
        );
        let segs = breadcrumb(
            &card.deck_name,
            (chunks[0].width as usize).saturating_sub(counts_txt.chars().count() + 4),
        );
        let mut spans = vec![Span::raw("  ")];
        for (i, (current, name)) in segs.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(" \u{203a} ", theme.dim));
            }
            spans.push(Span::styled(
                name.clone(),
                if *current { theme.bold } else { theme.dim },
            ));
        }
        let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        let pad = (chunks[0].width as usize).saturating_sub(used + counts_txt.chars().count() + 2);
        spans.push(Span::raw(" ".repeat(pad)));
        spans.push(Span::styled("new ", theme.dim));
        spans.push(Span::styled(app.queue_new.to_string(), theme.queue_new));
        spans.push(Span::styled(" \u{b7} lrn ", theme.dim));
        spans.push(Span::styled(app.queue_learn.to_string(), theme.queue_learn));
        spans.push(Span::styled(" \u{b7} due ", theme.dim));
        spans.push(Span::styled(app.queue_review.to_string(), theme.queue_review));
        spans.push(Span::raw("  "));
        frame.render_widget(Paragraph::new(Line::from(spans)), chunks[0]);
    }
```

`app.queue_new` / `queue_learn` / `queue_review` do not exist yet — add them to `App` as `pub queue_new: u32` etc., assigned in the same `handle_picker` `Reveal` arm as `session_total` (from the selected `DeckRow`'s `new`/`learn`/`review`, or the sum over depth-0 rows for "All due"). Extend Task 2's `session_total_is_captured_from_the_selected_row` test with `assert_eq!((a.queue_new, a.queue_learn, a.queue_review), (1, 1, 1));`.

5. **Progress row.** `let (fill, track) = progress_cells(app.reviewed, app.session_total, bar_width);` where `bar_width = chunks[1].width - 2 - suffix_len`, and the suffix is `format!("   {}/{}   {}", app.reviewed, app.session_total, app.elapsed())` — when `session_total == 0`, use `format!("   {}   {}", app.reviewed, app.elapsed())` instead. Render `"━".repeat(fill)` in `theme.type_good` and `"╌".repeat(track)` in `theme.rule`, then the suffix in `theme.dim`.

6. **Card.** Same text/scroll/image code as today (`:200-231`), but the block comes from `card_block(side, &chip, theme)` when `!compact`, and no block at all when `compact`. `chip` is `card.model_name.clone()` — lowercased, and with `" · type-in"` appended when `type_front`. On `Side::Back`, prepend two lines to the body text: the front's first line truncated to the inner width with a trailing `" …"` in `theme.dim`, then a `RULE_SENTINEL` line, so `expand_rules` draws the divider at the real width.

7. **Strip, rule, keys.** Strip = `type_strip_lines` output, unboxed. Rule row = a full-width `"─"` in `theme.rule`. Keys row = the grade row on `Side::Back` (Task 5) or the hint row otherwise, built from `theme.key` for the letters and `theme.dim` for the words.

Delete `bordered` once nothing calls it, and drop now-unused imports (`Borders` stays; `Wrap` stays).

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib`
Expected: the six new tests PASS. Existing tests that assert `"enter: check"` will fail — the hint row now reads `enter check`. Update those two tests (`supported_type_front_header_and_footer_show_enter_check`, `unsupported_type_front_does_not_show_enter_check`) to assert `"enter check"`, keeping their intent.

- [ ] **Step 5: Verify against the wireframe by eye**

Run: `cargo run` with Anki open, enter a deck, and compare the front and back to sections 1 and 2 of the wireframe HTML. Check: one box only, breadcrumb top-left, counts top-right, hairline progress, `question`/`answer` title, chip right-aligned.

- [ ] **Step 6: Commit**

```bash
git add src/ui/draw.rs src/app/state.rs
git commit -m "feat(ui): one-box review layout with status bar and progress"
```

---

### Task 5: Coloured grade row

**Files:**
- Modify: `src/ui/draw.rs` (the keys row from Task 4, `:249-280` in the pre-Task-4 numbering)
- Test: `src/ui/draw.rs` `mod tests`

**Interfaces:**
- Consumes: `Theme.grades`, `Theme.key`, `Theme.dim`, `card.buttons`, `card.next_reviews`
- Produces: `fn grade_row(buttons: usize, intervals: &[String], theme: &Theme) -> Line<'static>`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn grade_row_renders_one_entry_per_button() {
    let theme = Theme::default();
    let intervals: Vec<String> = ["10m", "1d", "3d", "6d"].iter().map(|s| s.to_string()).collect();
    let line = grade_row(4, &intervals, &theme);
    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
    for label in ["again", "hard", "good", "easy"] {
        assert!(text.contains(label), "missing {label}: {text:?}");
    }
    assert!(text.contains("10m") && text.contains("6d"));
    assert!(text.chars().count() <= 80, "grade row overflows 80: {text:?}");
}

#[test]
fn grade_row_honours_a_three_button_card() {
    let theme = Theme::default();
    let intervals: Vec<String> = ["1m", "10m", "1d"].iter().map(|s| s.to_string()).collect();
    let line = grade_row(3, &intervals, &theme);
    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
    assert!(!text.contains("easy"), "4th button drawn on a 3-button card: {text:?}");
    assert!(text.contains("good"));
}

#[test]
fn grade_row_tolerates_missing_intervals() {
    let theme = Theme::default();
    let line = grade_row(4, &[], &theme);
    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
    assert!(text.contains("again") && text.contains("easy"));
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib grade_row`
Expected: FAIL — `cannot find function 'grade_row'`.

- [ ] **Step 3: Implement**

```rust
/// One row of grade choices: underlined key, coloured label, dim interval.
/// Draws exactly `buttons` entries — Anki's v3 scheduler is usually 4, but a
/// card may offer fewer, and answering a button that does not exist is an
/// error.
fn grade_row(buttons: usize, intervals: &[String], theme: &Theme) -> Line<'static> {
    const LABELS: [&str; 4] = ["again", "hard", "good", "easy"];
    let mut spans = vec![Span::raw("  ")];
    for (i, label) in LABELS.iter().take(buttons.min(4)).enumerate() {
        if i > 0 {
            spans.push(Span::raw("    "));
        }
        spans.push(Span::styled(
            (i + 1).to_string(),
            theme.grades[i].add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        ));
        spans.push(Span::raw(" "));
        spans.push(Span::styled((*label).to_string(), theme.grades[i]));
        if let Some(interval) = intervals.get(i) {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(interval.clone(), theme.dim));
        }
    }
    Line::from(spans)
}
```

Call it from the keys row on `Side::Back`, appending a right-aligned `esc decks · u undo` hint in `theme.dim` / `theme.key`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib`
Expected: PASS. The existing `review_footer_shows_interval_labels` and `footer_shows_every_grade_button_on_one_line` assert capitalised `"Again"`/`"Good"` — update them to lowercase, keeping their regression intent (the second one's comment about `Length(3)` clipping stays valid).

- [ ] **Step 5: Commit**

```bash
git add src/ui/draw.rs
git commit -m "feat(ui): grade row in Anki's four colours"
```

---

### Task 6: Type strip and diff restyle

**Files:**
- Modify: `src/ui/draw.rs:57-86` (`type_strip_lines`, `diff_line`)
- Test: `src/ui/draw.rs` `mod tests`

**Interfaces:**
- Consumes: `TypeAnswerState`, `Theme`
- Produces: `type_strip_lines` returns one line on the front (`❯ input▏`) and one line on the back (`you … ans …`), instead of today's `> input█` and two `you`/`correct` lines.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn type_front_uses_a_prompt_and_a_thin_cursor() {
    let mut a = app(vec![some_type_card(1)]);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    for c in "algo".chars() {
        a.type_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char(c),
            crossterm::event::KeyModifiers::NONE,
        ))
        .unwrap();
    }
    let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("\u{276f} algo"), "no prompt+input:\n{text}");
    assert!(!text.contains("> algo"), "old ASCII prompt survives:\n{text}");
}

#[test]
fn type_back_labels_the_diff_you_and_ans_on_one_row() {
    let mut a = app(vec![some_type_card(1)]);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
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
    .unwrap();
    let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("you"), "no typed label:\n{text}");
    assert!(text.contains("ans"), "no expected label:\n{text}");
    assert!(!text.contains("correct"), "old label survives:\n{text}");
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib type_`
Expected: FAIL — the buffer still contains `> algo` and `correct`.

- [ ] **Step 3: Implement**

```rust
/// Builds the input line (front) or the single-row diff (back) for a type
/// card. Everything is owned, so the lines carry a `'static` lifetime.
fn type_strip_lines(ta: &TypeAnswerState, side: &Side, theme: &Theme) -> Vec<Line<'static>> {
    if let Some(note) = &ta.unsupported {
        return vec![Line::from(Span::styled(note.clone(), theme.dim))];
    }
    match side {
        Side::Front => vec![Line::from(vec![
            Span::raw("   "),
            Span::styled("\u{276f} ", theme.cloze),
            Span::raw(ta.input.clone()),
            Span::styled("\u{258f}", theme.bold),
        ])],
        Side::Back => match &ta.comparison {
            Some(cmp) => {
                let mut spans = vec![Span::raw("   ")];
                spans.extend(diff_spans("you", &cmp.provided, theme));
                spans.push(Span::raw("     "));
                spans.extend(diff_spans("ans", &cmp.correct, theme));
                vec![Line::from(spans)]
            }
            None => vec![Line::from(String::new())],
        },
    }
}

fn diff_spans(label: &str, spans: &[DiffSpan], theme: &Theme) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = vec![Span::styled(format!("{label}  "), theme.dim)];
    for s in spans {
        let style = match s.kind {
            DiffKind::Good => theme.type_good,
            DiffKind::Bad => theme.type_bad,
            DiffKind::Missed => theme.type_missed,
        };
        out.push(Span::styled(s.text.clone(), style));
    }
    out
}
```

Delete `diff_line`. The strip is one row, so Task 4's `Constraint::Length(1)` for the strip is correct as written.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib`
Expected: PASS. `type_back_shows_provided_and_correct_lines` asserts `"correct"` — replace it with the new test above (same intent, new labels) rather than keeping both.

- [ ] **Step 5: Commit**

```bash
git add src/ui/draw.rs
git commit -m "feat(ui): prompt-style type strip and one-row diff"
```

---

### Task 7: Image pane frame

**Files:**
- Modify: `src/ui/draw.rs` (the card/image split from Task 4), `src/app/state.rs:283-313` and `:394-456`
- Test: `src/ui/draw.rs` `mod tests`

**Interfaces:**
- Consumes: `ratatui_image::picker::Picker::protocol_type() -> ProtocolType` (derives `Debug`, not `Display` — format with `{:?}` and lowercase it), `crate::media::load_image` (returns `DynamicImage`, so `.width()`/`.height()` are available before the protocol is built)
- Produces: `pub image_label: Option<String>` on `App`, e.g. `"kitty · 480×320"`, set wherever `self.image` is set and cleared wherever it is cleared.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn image_label_is_empty_without_a_picker() {
    // The test backend has no graphics protocol, so no label may be invented.
    let mut a = app(vec![some_card(1)]);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    assert!(a.image_label.is_none());
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test --lib image_label`
Expected: FAIL — `no field 'image_label'`.

- [ ] **Step 3: Implement**

Add `pub image_label: Option<String>` to `App`, initialized `None`. In both places that build a protocol (`enter_front` `:301-305`, `reveal` `:433-437`), set it alongside:

```rust
        self.image = None;
        self.image_label = None;
        if let (Some(picker), Some(file)) = (self.picker.as_mut(), front.images.first()) {
            if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                let label = format!(
                    "{} \u{b7} {}\u{d7}{}",
                    format!("{:?}", picker.protocol_type()).to_lowercase(),
                    img.width(),
                    img.height()
                );
                self.image = Some(picker.new_resize_protocol(img));
                self.image_label = Some(label);
            }
        }
```

`return_to_picker` already clears `self.image`; clear `image_label` there too.

In `draw_review`, when the image pane is drawn, wrap it in a grey rounded block titled `image` with `image_label` right-aligned and dim.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib`
Expected: PASS.

- [ ] **Step 5: Verify by eye in a graphics terminal**

Run `cargo run` in kitty or ghostty on a deck with an image card. The pane title must read `image` with e.g. `kitty · 480×320` at the right.

- [ ] **Step 6: Commit**

```bash
git add src/ui/draw.rs src/app/state.rs
git commit -m "feat(ui): label the image pane with protocol and pixel size"
```

---

### Task 8: Deck picker columns and rail selection

**Files:**
- Modify: `src/ui/draw.rs:114-145` (`draw_picker`)
- Test: `src/ui/draw.rs` `mod tests`, replacing `picker_marks_selected_row_with_visible_arrow`

**Interfaces:**
- Consumes: `DeckRow { new, learn, review, due, depth, leaf, has_children, expanded }` (Task 1), `Theme.queue_*`
- Produces: `fn deck_row_line(row: &DeckRow, selected: bool, width: u16, theme: &Theme) -> Line<'static>`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn picker_rows_show_the_queue_split_in_columns() {
    let mut a = app(vec![]);
    let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("new"), "no column header:\n{text}");
    assert!(text.contains("lrn"));
    assert!(text.contains("due"));
    assert!(!text.contains("(3 due)"), "old single total survives:\n{text}");
}

#[test]
fn picker_marks_the_selected_row_with_a_rail() {
    // Regression: reverse-video alone was invisible on some terminals; the
    // replacement cue must be a printed glyph that moves with the selection.
    let mut a = app(vec![some_card(1)]);
    let mut term = Terminal::new(TestBackend::new(80, 14)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("\u{258f} All due"), "rail should mark All due:\n{text}");

    a.handle(Action::ScrollDown).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("\u{258f}"), "rail lost after moving:\n{text}");
    assert!(!text.contains("\u{258f} All due"), "rail did not move:\n{text}");
}

#[test]
fn deck_row_line_fits_the_width() {
    let theme = Theme::default();
    let row = DeckRow {
        path: "Word Skills::02 - SENSES::2.2 - Taste".into(),
        leaf: "2.2 - Taste".into(),
        depth: 2,
        due: 5,
        new: 1,
        learn: 1,
        review: 3,
        has_children: false,
        expanded: false,
    };
    let line = deck_row_line(&row, false, 80, &theme);
    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(text.chars().count(), 80, "row must fill exactly: {text:?}");
}
```

Import `DeckRow` in the test module: `use crate::app::deck_tree::DeckRow;` (confirm the path exported by `src/app/mod.rs`; if `DeckRow` is re-exported there, use `crate::app::DeckRow`).

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib picker`
Expected: FAIL — old `(3 due)` text present, `deck_row_line` missing.

- [ ] **Step 3: Implement**

Build each row as a `Line` rather than a formatted `String`, so the counts can carry their own styles, and render with `List` as today (keeping `ListState` for scrolling). Right-align three 5-wide count columns; style a zero count with `theme.dim` and a non-zero with the matching `queue_*`; append `"  ✓ "` in `theme.type_good` when `row.due == 0`. Selection is a leading `"▏"` in `theme.state_back` plus `theme.bold` on the name; drop `highlight_symbol` and the `REVERSED` modifier from `highlight_style`.

Keep the synthetic `All due` row first, with the summed columns. Move the keymap out of the border title into a hint row below the list (`Layout` with `Min(3)` + `Length(1)`), built from `theme.key` and `theme.dim`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib`
Expected: PASS. `picker_lists_deck_names` still passes unchanged.

- [ ] **Step 5: Commit**

```bash
git add src/ui/draw.rs
git commit -m "feat(ui): picker queue columns and rail selection"
```

---

### Task 9: Session summary and error screens

**Files:**
- Modify: `src/ui/draw.rs:88-106` (`draw`'s `Done` and `Error` arms), `src/app/state.rs:149-165` (`handle`'s `Done | Error` arm)
- Test: `src/ui/draw.rs` `mod tests`, `src/app/state.rs` `mod tests`

**Interfaces:**
- Consumes: `Screen::Done { reviewed, elapsed, grades }` (Task 2), `Theme.grades`
- Produces:
  - `fn draw_done(frame: &mut Frame, reviewed: u32, elapsed: &str, grades: &[u32; 4], theme: &Theme, area: Rect)`
  - `Action::Replay` on `Screen::Error` calls `App::start()` — a retry that refetches deck stats.

- [ ] **Step 1: Write the failing tests**

In `src/ui/draw.rs` `mod tests`:

```rust
#[test]
fn done_screen_shows_bars_counts_and_elapsed() {
    let mut a = app(vec![some_card(1), None]);
    a.handle(Action::ScrollDown).unwrap();
    a.handle(Action::Reveal).unwrap();
    a.handle(Action::Reveal).unwrap();
    a.handle(Action::Grade(3)).unwrap(); // good, then the queue runs dry
    let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("1 card"), "no card count:\n{text}");
    for label in ["again", "hard", "good", "easy"] {
        assert!(text.contains(label), "missing {label}:\n{text}");
    }
    assert!(text.contains("esc"), "no exit hint:\n{text}");
}

#[test]
fn error_screen_offers_retry() {
    let mut a = app(vec![some_card(1)]);
    a.screen = Screen::Error { message: "Anki did not answer".into() };
    let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
    term.draw(|f| draw(f, &mut a)).unwrap();
    let text = buffer_text(&term);
    assert!(text.contains("Anki did not answer"), "message lost:\n{text}");
    assert!(text.contains("retry"), "no retry hint:\n{text}");
}
```

In `src/app/state.rs` `mod tests`:

```rust
#[test]
fn replay_on_the_error_screen_restarts() {
    let decks = vec![
        DeckStat { deck_id: 1, name: "Spanish".into(), new_count: 0, learn_count: 0, review_count: 1 },
    ];
    let mut a = App::new(
        FakeClient::new(decks, vec![some_card(1)]),
        Config::default(),
        std::path::PathBuf::from("/tmp"),
    )
    .unwrap();
    a.screen = Screen::Error { message: "boom".into() };
    a.handle(Action::Replay).unwrap();
    assert!(matches!(a.screen, Screen::Picker { .. }), "retry must reach the picker");
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib done_screen error_screen replay_on_the_error`
Expected: FAIL — `"1 card"` and `"retry"` absent; `Replay` is ignored on `Error`.

- [ ] **Step 3: Implement `draw_done`**

Grey rounded frame titled `session complete`; a summary line (`{reviewed} cards · {elapsed} · avg {n}s / card`, singular `card` when `reviewed == 1`, and no `avg` when `reviewed == 0`); one bar per grade — label in `theme.grades[i]`, `"▬".repeat(filled)` in the same style over `"▬".repeat(rest)` in `theme.rule`, scaled by `progress_cells(count, reviewed.max(1), 28)`; then the `esc` / `q` hint row.

For `Screen::Error`, keep the message verbatim (it is the diagnostic), add a red title from `theme.type_bad`, and a hint row `r retry   q quit`.

In `state.rs`'s `Done | Error` arm, add `Action::Replay => self.start()?` — `start()` refetches deck stats and lands on the picker or `Done`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/ui/draw.rs src/app/state.rs
git commit -m "feat(ui): session summary screen and retryable error screen"
```

---

### Task 10: Docs and final sweep

**Files:**
- Modify: `README.md:17-46`, `config.example.toml:6-24`
- Test: none (documentation)

**Interfaces:**
- Consumes: the shipped behaviour from Tasks 1–9

- [ ] **Step 1: Update the README's usage section**

Describe what the reviewer now sees: breadcrumb with queue counts, the progress hairline with `n/total` and elapsed, `question`/`answer` state titles, the one-row grade line, the picker's three count columns and `✓`, the session summary, and `r` retrying on the error screen. Delete any sentence that describes the removed reverse-video header or the `type-answer` box.

- [ ] **Step 2: Update `config.example.toml`**

Under `[keys]`, document that `replay` (`r`) also retries the connection on the error screen. Add a comment noting that UI colours (state, queue, grades) are compiled defaults and that `[styles."<class>"]` applies to card HTML classes only.

- [ ] **Step 3: Full verification**

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test --lib
```
Expected: clean, all tests passing. Do not run `cargo test` unqualified — that pulls in `tests/live.rs`, which needs a running Anki.

- [ ] **Step 4: Smoke test against real Anki**

Run `cargo run`. Walk: picker (expand, collapse, columns, rail) → a basic card (front, reveal, grade) → a cloze type-in card (type, `enter`, diff, grade) → `esc` back to the picker → finish a deck to reach the summary. Compare each screen against the matching wireframe section. Resize the terminal below 26 rows and confirm the compact layout engages without clipping.

- [ ] **Step 5: Commit**

```bash
git add README.md config.example.toml
git commit -m "docs: describe the redesigned review screen"
```

---

## Self-Review

**Spec coverage:**

| Spec item | Task |
|---|---|
| Status header, breadcrumb, queue counts | 3, 4 |
| Progress hairline, `n/total`, clock | 2, 3, 4 |
| State as blue/green title + rail | 3, 4 |
| One box, unboxed strips, hairline | 4 |
| Question recap above a rule on the back | 4 |
| Grade row in four colours, `buttons.len()` | 5 |
| Typing diff labels and colours | 6 |
| Compact mode below 26 rows | 4 (`review_constraints`), verified in 10 |
| Image pane frame with protocol + size | 7 |
| Picker columns, rail, `✓`, hint row | 1, 8 |
| Session complete screen | 2, 9 |
| Not-connected screen with retry | 9 |
| `App` gains `session_total`, `started`, `grades` | 2 |
| Theme additions, compiled defaults | 3 |
| No new AnkiConnect calls | holds: Tasks 1–9 add no `client.` call |

**Type consistency:** `progress_cells(done, total, width) -> (u16, u16)` is used by Tasks 4 and 9. `breadcrumb(deck, width) -> Vec<(bool, String)>` by Task 4 only. `grade_row(buttons, intervals, theme)` by Tasks 4 and 5. `Screen::Done { reviewed, elapsed, grades }` is defined in Task 2 and consumed in Task 9. `App.queue_new/queue_learn/queue_review` are introduced in Task 4 Step 3 and back-filled into Task 2's test in the same step. `state_label`, `card_block`, `COMPACT_ROWS`, `review_constraints` are all defined in Task 4.

**Note on task ordering:** Task 3 leaves `draw_review` referencing the deleted `header_line`. Tasks 3 and 4 must be executed back to back, or Task 3's Step 5 stub applied. Every other task compiles and tests green on its own.
