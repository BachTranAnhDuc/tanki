# App state

`src/app/state/` owns the entire mutable state of a tanki process:
`Screen`, the enum every frame is drawn from, and `App<C: AnkiClient>`,
which holds it alongside the session's bookkeeping (`reviewed`,
`grades`, `last_ease`, `started`, the queue snapshot) and the handles
that outlive a single card (the graphics `Picker`, the
`Highlighter`/`ClassMap`/`Theme` triple). It is a module because it is
the only place a keypress turns into a state change: `run` decides
*which* action a key means, `ui` decides how the resulting state looks,
and everything in between happens here.

The module is four files. `state/mod.rs` declares the types — `Side`,
`TypeAnswerState`, `Screen`, `App` — and the lifecycle and dispatch
methods (`App::new`, `App::start`, `App::handle`, `elapsed`,
`done_screen`, `format_elapsed`). The three handler files are its
*children*, not siblings under `app/`: `state/picker.rs`,
`state/review.rs` and `state/typing.rs` each add more `impl App<C>`
blocks. Rust visibility extends to descendants, so `App`'s private
fields stay private to `state` while all three files mutate them —
sibling modules under `app/` would have forced those fields open to
`deck_tree` and `fake` as well.

```mermaid
stateDiagram-v2
    [*] --> Picker: start() — deck_stats, DeckTree#58;#58;build
    [*] --> Done: start() — nothing due anywhere
    Picker --> Picker: j/k select, l/h expand or collapse<br/>(tree shape and selection only)
    Picker --> Review: space — a deck in deck_queue yields a card
    Picker --> Done: space — no deck in the queue yields a card
    Review --> Review: reveal (space/enter) — Side#58;#58;Front → Side#58;#58;Back<br/>grade (1-4, Back only) — guiAnswerCard, then the next card<br/>suspend (s) — no grade tallied, then the next card<br/>undo (u) — rolls back this session's last grade<br/>replay (r) — re-plays the current side's audio
    Review --> Done: grade or suspend exhausts every deck in the queue
    Review --> Picker: esc — counters keep running, saved_picker restored
    Review --> Done: esc — the refetched tree came back empty
    Done --> Picker: esc — saved_picker restored
    Done --> Picker: r — counters and clock reset, tree rebuilt from scratch
    Done --> Done: r — nothing due; an empty summary at a reset clock
    Done --> [*]: q, or space/enter
    Error --> Picker: esc, or r (counters and clock reset)
    Error --> Done: esc or r — nothing left due
    Error --> [*]: q, or space/enter
    Picker --> [*]: q
    Review --> [*]: q
    Picker --> Error: an AnkiConnect Err reaches run#58;#58;event_loop
    Review --> Error: an AnkiConnect Err reaches run#58;#58;event_loop
```

Two arrows in that diagram are not this module's doing. `app` never
assigns `Screen::Error`; it returns `Err`, and the funnel is one level
up — see [Error funnel](/architecture/overview#error-funnel).

`Screen` (from `src/app/state/mod.rs`):

```rust
#[allow(clippy::large_enum_variant)]
pub enum Screen {
    Picker { tree: DeckTree, selected: usize },
    Review {
        card: CurrentCard,
        side: Side,
        front: RenderedSide,
        back: Option<RenderedSide>,
        type_answer: Option<TypeAnswerState>,
    },
    Done { reviewed: u32, elapsed: String, grades: [u32; 4] },
    Error { message: String },
}
```

## Boundary

Inbound, all of it from `run`: `App::new(client, config, media_dir)`,
one assignment of `app.picker` (the terminal graphics protocol has to be
probed before raw mode, so `run` detects it and hands it over),
`app.start()`, and then `on_key(key)` per keypress. `on_key` is the whole
input contract: Ctrl-C quits, `type_key` takes the raw key while
`is_typing`, and otherwise the keymap turns it into an `Action` for
`handle`.

The `ui` module is the only other consumer, entered through
`ui::draw`'s dispatcher. It reads `app.screen`, `app.reviewed`,
`app.session_total`, `app.queue_*`, `app.scroll`, `app.elapsed()`,
`app.theme()`, `app.image_width_percent()` — and it writes no session
field, only where the card is scrolled to and `half_page`, which depend on
the size it is drawn at. Those reads happen in the per-screen modules `ui::review`,
`ui::picker` and `ui::done`, not in `ui::draw` itself, which only
matches on `app.screen` and forwards. `draw`'s signature is
`&mut App<C>` for exactly one reason: `app.image.as_mut()` has to reach
`StatefulImage`, whose `&mut` is the image protocol's own encode cache,
not tanki state.

Outbound, `app` is the only module that holds an `AnkiClient`, and the
only one that mutates anything. It calls down into
[`render`](/architecture/rendering-pipeline) (`render_side`,
`typeans::compare`, `typeans::parse_type_field`) and
[`media`](/architecture/media) (`load_image`), and
neither calls back: they take no `App`, and `render` does no I/O at all.
It reads `config::Config` and builds its rows through
`app::deck_tree`.

`App` is generic over `C: AnkiClient` rather than taking the HTTP client
concretely, which is what makes the state machine testable without Anki
running: the `#[cfg(test)]` module drives `App<FakeClient>` through
whole sessions with a scripted card queue — see
[app/fake.rs](/walkthrough/app/fake).

Negatively: `app` never touches the terminal. It holds no `Frame`, no
`Rect`, does no layout and no drawing; the single width fact it exposes
is `image_width_percent`, and even that clamp lives in `ui` with the
code that knows what a usable width is. It also does not decide what a
key means — it receives an `Action`.

## Types across the boundary

| Type | Direction | Defined in | Note |
|---|---|---|---|
| `pub enum Screen` — `Picker { tree: DeckTree, selected: usize }`, `Review { card: CurrentCard, side: Side, front: RenderedSide, back: Option<RenderedSide>, type_answer: Option<TypeAnswerState> }`, `Done { reviewed: u32, elapsed: String, grades: [u32; 4] }`, `Error { message: String }` | out, to `ui`; written by `run` on `Err` | `src/app/state/mod.rs` | `Done` carries a *copy* of the summary rather than reading `App`, so the summary is frozen at the moment the session ended; `Error` carries only `e.to_string()` |
| `pub enum Side { Front, Back }` | out | `src/app/state/mod.rs` | the reveal state of the card in `Screen::Review`; `back` is `None` until the first reveal, so `Side::Back` and `back: Some(_)` are set together in `reveal` |
| `pub struct TypeAnswerState { pub field: String, pub expected: String, pub input: String, pub comparison: Option<TypeComparison>, pub unsupported: Option<String> }` | out | `src/app/state/mod.rs` | `field` is the token's field name, `expected` the answer scraped from `card.fields`, `input` what has been typed, `comparison` `None` until `reveal` computes it. `unsupported: Some(note)` marks a card tanki cannot type-check — cloze with an unresolvable ordinal, or a field the note does not have; the note is shown and the card degrades to a plain reveal, with `expected` left empty |
| `pub struct CurrentCard { pub card_id: i64, pub question: String, pub answer: String, pub deck_name: String, pub buttons: Vec<u8>, pub next_reviews: Vec<String>, pub fields: BTreeMap<String, FieldValue>, pub model_name: String }` | in | [`src/anki/types.rs`](/walkthrough/anki/types) | both sides' HTML arrive together, which is why `reveal` renders the back from data in hand instead of re-querying. `buttons.len()` is this card's real grade-button count and bounds every ease |
| `pub struct RenderedSide { pub text: Text<'static>, pub images: Vec<String>, pub blanks: Vec<String>, pub tables: Vec<CardTable>, pub hints: Vec<Range<usize>> }` | in | [`src/render/html.rs`](/walkthrough/render/html) | owned `'static` output, so `Screen::Review` can hold it across frames. `app` reads `images.first()` and never inspects `text` |
| `pub fn render_side(html: &str, hints_open: bool, theme: &Theme, hl: &Highlighter, classes: &ClassMap) -> RenderedSide` | out | `src/render/html.rs` | pure; `app` supplies the three long-lived tables it built in `App::new` |
| `DeckTree` (opaque roots) and `pub struct DeckRow { pub path: String, pub leaf: String, pub depth: usize, pub due: u32, pub new: u32, pub learn: u32, pub review: u32, pub has_children: bool, pub expanded: bool }` | in | [`src/app/deck_tree.rs`](/walkthrough/app/deck-tree) | `DeckTree` lives inside `Screen::Picker`; `DeckRow` is produced fresh by `visible_rows()` and is what both `handle_picker` and `draw_picker` work from |
| `Vec<DeckStat>` | in | [`src/anki/types.rs`](/walkthrough/anki/types) | the only input to `DeckTree::build`, and the source of `session_total`/`queue_new`/`queue_learn`/`queue_review` |
| `Option<ratatui_image::picker::Picker>` and `Option<ratatui_image::protocol::StatefulProtocol>` | `Picker` in from `run`; both out to `ui` | `ratatui_image` | `picker` is the probed terminal protocol, `None` when the probe failed (no pictures, ever). `image` is one card side's encoded picture; `ui` renders it through `StatefulImage` |
| `pub enum Action { Reveal, Grade(u8), Replay, Undo, Suspend, Hint, Quit, ScrollUp, ScrollDown, PageUp, PageDown, Expand, Collapse, Back }` | in | [`src/config.rs`](/walkthrough/config) | the entire vocabulary `handle` dispatches on. `Grade(u8)` carries an ease that `grade` still validates against `card.buttons.len()` |
| `crossterm::event::KeyEvent` | in | `crossterm` | the one raw-key path, `type_key`, used only while `is_typing()` — every printable key is literal text there, so no `Action` mapping can apply |

## Invariants

- **`last_ease` is the session's own last grade, not Anki's.**
  It is set to `Some(ease)` inside the same `if let Some(slot)` guard
  that increments `grades[ease - 1]`, so it can only ever name a grade
  that was actually tallied, and `Undo` takes it with `Option::take`.
  `guiUndo` reaches Anki's whole history, so a `u` on the first card of
  a session — or a second `u` after one rollback — undoes something
  tanki never counted; decrementing then would report a session shorter
  than it was. `take()` is what makes that case a no-op on both
  counters rather than a silent undercount.
- **A suspend clears `last_ease`.** It books no grade, so there is
  nothing of tanki's left for `u` to take off the tally, and undoing a
  suspend must not roll back the *previous* card's answer — Anki never
  un-answered it. Pinned by
  `undo_after_a_suspend_leaves_the_earlier_grade_on_the_tally`.
- **`image` belongs to one side.** It is cleared at the top of the
  image block in `enter_front` and again in `reveal`, and set only
  after `load_image` succeeded, so a side never shows the other's
  picture.
- **`follow_input` is set by typing and cleared by scrolling.** While it
  is set, `draw_review` keeps the line being typed on in view; the arrow
  keys, a new card and `reveal` clear it, so a scroll of yours is never
  undone by a redraw.
- **`scroll` can be past the end between a key and the next frame.**
  Where a card ends depends on how it wraps, so `scroll_by` only stops at
  the top and `draw_review` brings `scroll` back to the last line. It
  writes the result into `app.scroll`, so presses past the end are not
  owed back.
- **`hint_open` belongs to the card on screen.** `enter_front` clears it
  before it renders the front, `toggle_hint` flips it and renders the front
  again, and `recolour_card` keeps it. The back is always rendered with its
  hints open: there is nothing left to spoil.
- **`saved_picker` is written on the way in, consumed on the way out.**
  `handle_picker` stores `(tree.expanded_paths(), selected)` at the
  moment a deck is chosen; `return_to_picker` refetches `deck_stats`
  (grading changed the counts, so the tree must be rebuilt) and then
  replays the expanded paths and clamps the saved index into the new
  row count. Without it, every `esc` would drop the reviewer at row 0
  of a fully collapsed 100-deck hierarchy.
- **The queue snapshot is taken once and never ticks down.**
  `session_total`, `queue_new`, `queue_learn` and `queue_review` are
  summed from the `DeckStat` rows the picker already had — the selected
  row's own aggregate, or the visible roots' sum for the synthetic
  `All due` entry — and nothing else writes them for the rest of the
  session. They describe the queue at entry, which is what makes
  `reviewed/session_total` a progress fraction instead of two numbers
  chasing each other. `session_total == 0` means *unknown*, and the UI
  must then show `reviewed` alone rather than `n/0`.
- **Picker rows are the tree's rows offset by one.** `row_at` is
  `selected.checked_sub(1).and_then(|i| rows.get(i))`, because index 0
  of the drawn list is the synthetic `All due` entry, which belongs to
  no deck. `None` from `row_at` therefore means "`All due` is selected"
  — which is why the same `match row` appears three times in
  `handle_picker`'s `Reveal` arm, once for the total, once for the
  queue split, and once for the deck queue itself.
- **`screen` starts as a placeholder.** `App::new` sets an empty
  `Screen::Done` (commented `// replaced by start()`) so the struct has
  no `Option<Screen>` to unwrap on every draw; `start()` replaces it
  with either the real picker or a real `done_screen()`. Nothing draws
  between the two calls.
- **`Screen::Review`'s payload is not boxed.** The
  `#[allow(clippy::large_enum_variant)]` above `Screen` is deliberate:
  the source's reason is that `Review`'s `CurrentCard` plus two
  `RenderedSide`s is legitimately larger than the other variants and
  that shape is the fixed interface later code binds to, so the size
  difference is accepted rather than paid for with `Box` indirection on
  every match.
- **Both ways out of a session go through `leave_card`.** It drops
  `image`, zeroes `scroll`, clears `deck_queue`, and
  returns Anki's own window to the deck browser — so neither exit can
  leave the desktop UI parked on a card nobody is looking at.
- **`esc` and `r` are not the same teardown.** `esc` (`Action::Back`)
  calls `return_to_picker`, which runs `leave_card` and rebuilds the
  tree *restoring* `saved_picker`; `reviewed`, `grades`, `last_ease`
  and `started` are left exactly where they were, so the counters and
  the clock keep running and a later grade continues the same tally.
  `r` (`Action::Replay`) on `Done`/`Error` runs `leave_card` and then
  ends the session: `reviewed = 0`, `grades = [0; 4]`,
  `last_ease = None`, `started` restarted, `saved_picker = None`, and
  `start()` rebuilds the tree from scratch at row 0. Resetting
  `started` is load-bearing — `start()` can land straight back on
  `Screen::Done` when nothing is due, and `done_screen()` reads a clock
  that has been running behind the finished screen the whole time, so
  without it, finishing at 6:12 and pressing `r` ten minutes later
  would report the same cards at 16:12.
- **`r` means two different things and that is intentional.**
  `Action::Replay` is bound to `r` once. In `Screen::Review` it has
  Anki replay the current side's audio; on `Done`/`Error` it retries. Correspondingly
  `Action::Reveal` (space/enter) reveals in `Review`, grades Good on the
  back, and *quits* on `Done`/`Error`.
- **`grade` only fires on the back.** `grade` reads
  `card.buttons.len()` out of a `Screen::Review { side: Side::Back, .. }`
  match and returns `Ok(())` for anything else, then returns again if
  `ease > buttons_len`. A three-button card must not be answered with
  ease 4 — that would corrupt scheduling — and a `1` typed at the front
  must not answer a card the reviewer has not seen the answer to.
- **`handle` intercepts `Action::Quit` before dispatch.** `q` has to
  work on every screen, so the global arm runs first;
  `handle_review`'s `Action::Quit` arm is `unreachable!` and exists
  only to keep the match exhaustive against future variants — which is
  how the compiler finds every dispatch site when an `Action` is added.

## Failure modes

| Failure | Raised as | Handled where | User sees |
|---|---|---|---|
| `theme` names no built-in theme | `Err` from `ThemeSource::new` | `App::new`, before anything else is built | the process exits with a message listing the valid names |
| `[styles.*]` names an unparseable colour | `Err` from `ClassMap::new` | `App::new` — its other failure path | the process exits with the message; a mis-typed theme colour is loud once at startup instead of silently ignored on every card |
| `deck_stats` fails in `start` | `Err` from `AnkiClient` | propagated out of `App::start`; `app.start()?` in `run::event_loop` returns *before* the loop | the error printed on exit, never an error screen — see [Error funnel](/architecture/overview#error-funnel) |
| `deck_stats` fails in `return_to_picker` | `Err` | returned from `App::handle` | `Screen::Error { message }`, assigned by `run::event_loop` |
| `gui_deck_review` or `wait_for_current_card` fails in `advance_deck_or_finish` | `Err` | same funnel | `Screen::Error`; the partially-walked `deck_queue` is left as it is |
| `gui_show_answer` fails in `reveal` | `Err` | same funnel | `Screen::Error`; `side` is still `Front`, so nothing half-revealed is ever drawn |
| `gui_answer_card` fails in `grade` | `Err` | same funnel | `Screen::Error`; the tally is untouched because the increment is after the call |
| `gui_current_card` fails in the `Undo` arm | `Err` (the client already maps AnkiConnect's "Gui review is not currently active." to `Ok(None)`) | same funnel | `Screen::Error` — but note the counters were already rolled back above it |
| `gui_undo` fails — AnkiConnect errors when there is nothing to undo | **swallowed**: `if self.client.gui_undo().is_ok()` | `handle_review`'s `Action::Undo` arm | nothing at all; the same card stays on screen and no counter moves. Pinned by `undo_error_stays_in_review` |
| `suspend` fails | **swallowed**: `if self.client.suspend(&[id]).is_ok()` | `handle_review`'s `Action::Suspend` arm | nothing; the card stays and there is no advance. A failed suspend must not become a terminal error screen |
| `gui_play_audio` fails — for one, an AnkiConnect too old to know the action | **swallowed**: `let _ = self.client.gui_play_audio()` | `handle_review`'s `Action::Replay` arm | nothing; the card stays, silent. Pinned by `a_failed_replay_stays_on_the_card` |
| `gui_deck_browser` fails | **swallowed**: `let _ = self.client.gui_deck_browser()` | `leave_card` | nothing; Anki's desktop window stays on the card. Leaving Anki's reviewer is best-effort housekeeping — failing at it is no reason to trap the reviewer on this card |
| `cards_info` fails for a `[[type:cloze:Field]]` card | **swallowed**: `.ok().and_then(…)` collapses it to `None` | the `ord` closure `enter_front` hands to `build_type_answer` | `unsupported: Some("cloze ordinal unavailable")` — the note is shown and this one card degrades to a plain reveal rather than ending the session. Pinned by `cards_info_failure_degrades_one_card_not_the_session` |
| the `[[type:Field]]` token names a field the note does not have | not an error | `build_type_answer` | `unsupported: Some("type field '…' not found")`, plain reveal |
| no `cN` deletion at the resolved ordinal | not an error | `build_type_answer` | `unsupported: Some("no cN deletion in '…'")`, plain reveal |
| `load_image` fails or the file is unreadable | **swallowed**: `if let Ok(img) = …` | `enter_front` and `reveal` | no picture; the card text takes the full width |
| no graphics protocol (`picker` is `None`) | not an error | the `if let (Some(picker), Some(file))` guard | no pictures for the whole session |

`app` raises nothing else and catches nothing else. Every `Err` that
leaves `App::handle` is somebody else's problem by design — see
[Error funnel](/architecture/overview#error-funnel).

## Cost & blocking

Every call in this module runs on the single thread that also draws; see
[Blocking model](/architecture/overview#blocking-model) for what that
costs at the process level. What this module adds:

- **Per card side, synchronously between the keypress and the frame.**
  `enter_front` and `reveal` each call `render_side` and then
  `load_image` inline. HTML parsing, syntax highlighting, image decode
  or SVG rasterisation, and `new_resize_protocol` all land inside one
  `App::handle` call, so a heavy card's decode time is visible as
  latency on the reveal, not as a spinner.
- **Per card, over the wire.** `advance_deck_or_finish` and
  `grade_advance` both go through `wait_for_current_card`, which polls
  and sleeps inside the draw loop. `advance_deck_or_finish` is a
  `while let Some(deck) = self.deck_queue.pop()` loop, so an `All due`
  session with several capped decks pays one `gui_deck_review` plus one
  poll budget *per deck* before it can conclude the session is over.
- **Per card, allocated.** `render` copies the HTML of a type card to put
  a mark in place of its token; `render_side` builds an owned `Text<'static>` plus the
  image filename vector; `reveal` clones `card.answer` to end the
  borrow before it re-matches `self.screen` mutably. All of it is dropped when the next `Screen::Review` replaces
  the last.
- **Per picker keypress, allocated.** `handle_picker` calls
  `tree.visible_rows()`, which flattens the tree into a fresh
  `Vec<DeckRow>`; `Collapse`'s parent re-anchor flattens a second time
  because the indices shifted. Nothing is cached — the tree is tens of
  rows, and a stale row list would be a correctness bug.
- **Once per process, bar a theme switch.** The `Theme`, `Highlighter` and
  `ClassMap` are built in `App::new` and reused for every
  `render_side` call for the rest of the run, except that with
  `theme = "omarchy"` `refresh_theme` rebuilds all three together, and
  renders the card on screen again, when Omarchy switches theme; `picker` is probed once
  in `run` before raw mode. The `cardsInfo` round-trip is the one call
  gated behind laziness: `build_type_answer` takes `ord` as an
  `impl FnOnce`, evaluated only for cloze type-in cards, which
  non-cloze cards must not pay for.
- **Cached and keyed.** `image` is a `StatefulProtocol`, which holds
  its encoded output until the picture's area changes — see
  [Media](/architecture/media). `Screen::Done` copies `reviewed`,
  `elapsed` and `grades` at construction, so the summary screen costs
  no call to Anki no matter how long it is left up.

## Where to change it

- **Add an `Action`.** Add the variant to `Action` and a default
  binding to `Keymap`/`action_for` in
  [`src/config.rs`](/walkthrough/config) (and document it in
  [Configuration](/guide/configuration)), then handle it: the global
  arm of `handle` in `state/mod.rs`, or `handle_picker` in
  `state/picker.rs`, or `handle_review` in `state/review.rs`. Both
  per-screen handlers `match` exhaustively, so `cargo check` names
  every site that needs it — see
  [data model & dispatch](/walkthrough/app/state). If it should be
  usable on the summary or error screen, the `Done`/`Error` arm of
  `handle` is a separate, non-exhaustive `match` and will silently
  ignore it otherwise.
- **Add a `Screen` variant.** Follow
  [Adding a screen](/contributing/adding-a-screen): the variant, its
  `Debug` arm, a dispatch arm in `handle`, and a `draw_*` in `ui`.
- **Add a session counter.** Field on `App` (with its doc comment —
  the fields on this struct are the documentation), initialiser in
  `App::new`, reset alongside `reviewed`/`grades`/`last_ease` in both
  `handle_picker`'s session-entry block *and* `handle`'s `Replay` arm,
  mutation wherever the event it counts happens, and a field in
  `Screen::Done` plus `done_screen()` if it belongs in the summary.
  `done_screen` is the single construction site for the terminal
  screen precisely so every path into `Done` carries the same numbers.
- **Change grading, suspend or undo bookkeeping.** `grade`,
  `grade_advance`, `handle_review`'s `Suspend`/`Undo` arms — see
  [review actions](/walkthrough/app/review-actions) and
  [Grade / suspend / undo](/flows/grade-suspend-undo).
- **Change type-in behaviour.** `build_type_answer`, `is_typing` and
  `type_key`, all three in `src/app/state/typing.rs`; the comparison
  itself is [`render::typeans`](/walkthrough/render/typeans), and the
  whole path is [Type answer](/flows/type-answer).

## Files in this module

Per-file detail: [app/state/mod.rs — data model & dispatch](/walkthrough/app/state)
(which also documents `state/picker.rs`),
[app/state/review.rs — review actions](/walkthrough/app/review-actions)
(which also documents `state/typing.rs`),
[app/deck_tree.rs](/walkthrough/app/deck-tree),
[app/fake.rs](/walkthrough/app/fake).
