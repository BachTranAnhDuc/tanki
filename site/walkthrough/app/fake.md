# `src/app/fake.rs`

A scripted, in-memory `AnkiClient` implementation used only by tests,
so `App<C>`'s logic can be exercised deterministically without a real
Anki instance or AnkiConnect server.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct FakeClient { decks, queue, answered, reviews_started, fail_undo, ord, fail_cards_info, deck_browser_calls, replays, fail_replay }` | scripted `AnkiClient`, driven by whatever the test pre-loads |
| `pub fn FakeClient::new(decks: Vec<DeckStat>, queue: Vec<Option<CurrentCard>>) -> Self` | constructs with default (non-failing, zeroed) behavior flags |
| `pub fn some_card(id: i64) -> Option<CurrentCard>` | a plain Basic card |
| `pub fn some_type_card(id: i64) -> Option<CurrentCard>` | a supported `[[type:Answer]]` card |
| `pub fn some_cloze_card(id: i64) -> Option<CurrentCard>` | a supported <code v-pre>{{type:cloze:Text}}</code> card |
| `pub fn some_missing_field_card(id: i64) -> Option<CurrentCard>` | an unsupported type card (token names a field the note doesn't have) |
| `impl AnkiClient for FakeClient` | every trait method, scripted or trivially successful |
| `pub fn some_long_type_card(id: i64) -> Option<CurrentCard>` | a supported type card whose answer is too long to share the strip's one row |
| `pub const LONG_ANSWER: &str` | that card's expected answer, so a render test can assert on it verbatim |
| `pub fn deck(name: &str, review: u32) -> DeckStat` | a `DeckStat` with everything in the review queue — the shape almost every test wants |
| `pub fn app_with(queue: Vec<Option<CurrentCard>>) -> App<FakeClient>` | the default app: one `Spanish` deck, three cards due, parked on the picker |
| `pub fn app_with_decks(decks: Vec<DeckStat>, queue: Vec<Option<CurrentCard>>) -> App<FakeClient>` | an app started over an arbitrary deck list and card queue |
| `pub fn app_with_config(queue: Vec<Option<CurrentCard>>, config: Config) -> App<FakeClient>` | `app_with` with an explicit `Config`, for tests whose claim is config-controlled geometry |
| `pub fn picker_app(decks: Vec<DeckStat>) -> App<FakeClient>` | an app parked on the picker with no cards queued — for tests about the tree |
| `pub fn picker_rows(app: &App<FakeClient>) -> Vec<DeckRow>` | the picker's currently visible rows; panics off the picker |
| `pub fn press(c: char) -> KeyEvent` | a bare `KeyCode::Char` with no modifiers |
| `pub fn enter_type_front(queue: Vec<Option<CurrentCard>>) -> App<FakeClient>` | drives the app to the front of a type-answer card in one call |

Note: this whole module is only reachable under `#[cfg(test)]` — see
below — so every item here is `pub` only within that build, never in a
release binary.

## Internal walkthrough

The file opens with a comment explaining its own gating rather than
gating itself: `src/app/mod.rs` declares `#[cfg(test)] pub(crate) mod
fake;`, so this file does not repeat `#![cfg(test)]` internally (doing
so would duplicate the attribute and trip `clippy::duplicated_attributes`).
That's the answer to "why does this exist instead of hitting real
AnkiConnect": a real client needs a running Anki process and a live
collection, which is unusable for testing `App`'s state transitions —
undo bookkeeping, cloze ordinal resolution, grade tallying — in
isolation and without flakiness.

`FakeClient` holds its mutable call-tracking state (`queue`, `answered`,
`reviews_started`, `deck_browser_calls`, `replays`) in `RefCell`s so the
`AnkiClient` trait methods can take `&self` — matching the real
`HttpAnkiClient`'s shape — while still recording what was called.
`queue: RefCell<Vec<Option<CurrentCard>>>` is the core scripting
mechanism: each test pre-loads the exact sequence of cards
`gui_current_card`/`wait_for_current_card` should hand back, one `Some`
per card and a `None` where the deck runs out.

Four fields exist purely to force specific `App` code paths under
test rather than to model real AnkiConnect behavior: `fail_undo` makes
`gui_undo` return AnkiConnect's own "nothing to undo" error so the
undo handler's tolerant-error path can be exercised; `fail_cards_info`
makes `cards_info` fail so a cloze type card can be shown degrading to
a plain reveal instead of crashing the session; `fail_replay` makes
`gui_play_audio` fail the way an older AnkiConnect does; `ord` is the ordinal
`cards_info` reports back for every card, letting a test pick which
<code v-pre>{{cN::…}}</code> deletion a cloze card resolves to (`ord == 0` selects
<code v-pre>{{c1::…}}</code>). `deck_browser_calls` just counts calls, so a test can
assert that leaving a session also leaves Anki's own reviewer, and
`replays` does the same for `r`.

The five `some_*_card` builders are fixtures, not client behavior:
each returns a `CurrentCard` shaped to exercise one specific code
path (see [Review actions](/walkthrough/app/review-actions)) — plain
reveal, a supported literal-field type card, a supported cloze type
card mirroring a real "Word Skills" note, an unsupported type card
whose token names a field absent from `fields`, and one whose answer
(`LONG_ANSWER`) is deliberately too long for the type strip to fit on
one row.

The rest of the free functions are *app* builders rather than card
fixtures, and they exist so no test repeats the four-line
construct-and-start dance. `app_with_decks` is the base: build a
`FakeClient` over the given decks and queue, wrap it in an `App` with
`Config::default()`, call `start()`, and hand back an app parked on
the picker. `app_with_config` is the same over one `Spanish` deck with
an explicit `Config` — that is the entry point for any test whose
claim is arithmetic about a config-controlled geometry, such as the
image pane's width share, which must be pinned rather than move when
the default is retuned. `app_with` is `app_with_config` with the
default config, and `picker_app` is `app_with_decks` with an empty
queue, for tests about the tree rather than about reviewing. `deck`
builds the all-in-review `DeckStat` those two take. `picker_rows`
reads the visible rows back off an app and panics if it is not on the
picker, because a test that asked for rows and got another screen has
already failed. `press` is a bare `KeyEvent`, and `enter_type_front`
drives an app all the way to the front of a type-answer card — select
the deck, then reveal-select it — which is the precondition every
typing test starts from.

`impl AnkiClient for FakeClient` mirrors the trait one method at a
time: most just record the call and return `Ok(true)`/`Ok(6)`;
`gui_current_card` pops the next scripted entry off `queue`;
`wait_for_current_card` calls straight through to `gui_current_card`
rather than polling, since the scripted queue is already deterministic
and there's nothing to wait for.

## Key excerpts

The cloze fixture is worth reading in full since it's the one other
pages (review-actions' cloze-ordinal tests) reason about by name:

```rust
pub fn some_cloze_card(id: i64) -> Option<CurrentCard> {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "Text".to_string(),
        crate::anki::FieldValue {
            value: "And the coffee afterwards was a bit {{c1::weak}}.".into(),
            order: 0,
        },
    );
    Some(CurrentCard {
        card_id: id,
        question: "<p>And the coffee afterwards was a bit [...] [[type:cloze:Text]]</p>".into(),
        ...
        model_name: "Cloze Vocab".into(),
    })
}
```

`gui_current_card`'s scripted pop is the whole mechanism the rest of
the test suite relies on to drive a fixed sequence of cards through a
session:

```rust
fn gui_current_card(&self) -> Result<Option<CurrentCard>> {
    let mut q = self.queue.borrow_mut();
    if q.is_empty() {
        Ok(None)
    } else {
        Ok(q.remove(0))
    }
}
```

## Callers / callees

Everything that drives an `App` under test uses `FakeClient`: the
state tests on [App state](/walkthrough/app/state) and
[Review actions](/walkthrough/app/review-actions), the render tests on
the [`src/ui/`](/walkthrough/ui/index) pages (through
`src/ui/testsupport.rs`, which wraps `app_with_config`), and
[`run.rs`](/walkthrough/run)'s own tests. It implements the same
[`AnkiClient`](/walkthrough/anki/client) trait
`HttpAnkiClient` implements, and constructs
[`CurrentCard`/`DeckStat`/`FieldValue`](/walkthrough/anki/types) values.

## Tests

This file defines no `#[cfg(test)]` module of its own — it *is* test
infrastructure. Its consumers are the `#[cfg(test)]` modules of
`src/app/state/{mod,picker,review,typing}.rs`, of
`src/ui/{chrome,done,error,picker}.rs` and
`src/ui/review/{mod,typing}.rs`, plus `src/run.rs`'s, and
`src/ui/testsupport.rs`, which builds its render fixtures on top of
`app_with_config`.

## See also

[Anki client](/architecture/anki-client)
