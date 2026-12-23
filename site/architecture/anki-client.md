# Anki client

`src/anki/` owns the whole of tanki's conversation with Anki: the
AnkiConnect JSON envelope, the single `ureq::Agent` that carries it, and
the `Deserialize` structs the rest of the process reads cards and deck
counts out of. It is a module because it is the only place a URL, an
action name or an HTTP response appears — `app` names AnkiConnect
actions through a trait, and a test names them through a fake.

| `AnkiClient` method | AnkiConnect action | Called from |
|---|---|---|
| `version()` | `version` | `run::preflight` |
| `media_dir()` | `getMediaDirPath` | `run::preflight` |
| `deck_stats()` | `deckNamesAndIds` + `getDeckStats` | `App::start`, `App::return_to_picker` |
| `gui_deck_review(name)` | `guiDeckReview` | `advance_deck_or_finish`, once per queued deck |
| `wait_for_current_card()` | (polls `guiCurrentCard`) | `advance_deck_or_finish`, `grade` |
| `gui_current_card()` | `guiCurrentCard` | the undo branch of `handle_review` |
| `gui_show_answer()` | `guiShowAnswer` | `reveal` |
| `gui_answer_card(ease)` | `guiAnswerCard` | `grade` |
| `suspend(card_ids)` | `suspend` | the suspend branch of `handle_review` |
| `gui_undo()` | `guiUndo` | the undo branch of `handle_review` |
| `gui_play_audio()` | `guiPlayAudio` | the replay branch of `handle_review` |
| `cards_info(card_ids)` | `cardsInfo` | `enter_front`, only for a cloze type-in card |
| `gui_deck_browser()` | `guiDeckBrowser` | `leave_card` |

Thirteen methods, and not one action each: `wait_for_current_card` is
`guiCurrentCard` wrapped in a retry loop, and `deck_stats` is the only
method that spends two calls. Nothing else in the process opens a
socket to Anki.

## Boundary

Inbound: `run::preflight` calls `version` and `media_dir` on a `&C: AnkiClient`
before the terminal is touched, and `App<C: AnkiClient>` calls everything
else. `App` is generic over the client rather than holding a
`HttpAnkiClient`, which is the entire reason the trait exists: the test
suite substitutes a scripted [`FakeClient`](/walkthrough/app/fake) and
runs the review loop with no server, no sockets and no sleeps.

Outbound: `ureq`, `serde_json`, and `crate::error::Error`. That is all.
`anki` knows nothing about `Screen`, ratatui, the terminal, or the
`Config` beyond the one URL string it is constructed with —
`HttpAnkiClient::new(config.anki_url.clone())` in `run::run` is the only
place config and client meet. It holds no card, no deck list and no
session state: `HttpAnkiClient` is `url` plus `agent`, and every method
takes `&self`.

Callers may assume the trait is *only* a transport. It does not retry
(except `wait_for_current_card`, which is retry by construction), does
not cache, does not sequence calls, and never decides what happens next
— a failed `suspend` is the caller's problem to swallow or propagate.

## Types across the boundary

| Type | Direction | Defined in | Note |
|---|---|---|---|
| `trait AnkiClient` | `run`/`app` → `anki` | `src/anki/client.rs` | twelve methods, all `&self`, all returning `Result<_>`; no default bodies |
| `pub struct CurrentCard` | `anki` → `app` | `src/anki/types.rs` | one card side pair plus its reviewer metadata; moved whole into `Screen::Review { card, … }` and borrowed from there; see the field table below |
| `pub struct FieldValue { pub value: String, pub order: u32 }` | `anki` → `app` | `src/anki/types.rs` | one note field; `value` is raw field HTML. `order` is deserialized and never read by anything |
| `pub struct CardInfo { pub ord: u32 }` | `anki` → `app` | `src/anki/types.rs` | the one field of `cardsInfo` tanki wants: the card's zero-based ordinal within its note |
| `pub struct DeckStat { pub deck_id: i64, pub name: String, pub new_count: u32, pub learn_count: u32, pub review_count: u32 }` | `anki` → `app` | `src/anki/types.rs` | plus `DeckStat::total()`, the sum of the three queues; `DeckTree::build` consumes a `&[DeckStat]` |
| `pub type Result<T> = std::result::Result<T, Error>` | both | `src/error.rs` | the process-wide alias; `anki` raises three of the six `Error` variants |
| the request/response envelope | never crosses | `HttpAnkiClient::invoke` | `{"action": …, "version": 6, "params": …}` out, `{"result": …, "error": …}` back — private to `invoke`, no caller ever sees a `serde_json::Value` |

The trait, verbatim:

```rust
fn version(&self) -> Result<u32>;
fn deck_stats(&self) -> Result<Vec<DeckStat>>;
fn gui_deck_review(&self, name: &str) -> Result<bool>;
fn gui_current_card(&self) -> Result<Option<CurrentCard>>;
fn wait_for_current_card(&self) -> Result<Option<CurrentCard>>;
fn gui_show_answer(&self) -> Result<bool>;
fn gui_answer_card(&self, ease: u8) -> Result<bool>;
fn gui_undo(&self) -> Result<bool>;
fn gui_play_audio(&self) -> Result<bool>;
fn cards_info(&self, card_ids: &[i64]) -> Result<Vec<CardInfo>>;
fn gui_deck_browser(&self) -> Result<bool>;
fn suspend(&self, card_ids: &[i64]) -> Result<bool>;
fn media_dir(&self) -> Result<PathBuf>;
```

`Option<CurrentCard>` is the shape that matters most: the two
card-fetching methods encode "the reviewer has no card" as `Ok(None)`,
not as an error, because "no card" is the normal end of a deck. Every
other method returns AnkiConnect's `bool`, which callers ignore — they
care that the call did not fail, not what it answered.

`CurrentCard` arrives once per card and is then read by `app` and `ui`.
`render` never sees the struct — only the HTML strings pulled out of it:

| Field | Read by |
|---|---|
| `question: String` | `build_type_answer` (type-in token parsing) then `render_side` for the front |
| `answer: String` | `reveal`, rendered as the back side without a second fetch |
| `card_id: i64` | `suspend`, `cards_info`, and `Screen`'s `Debug` impl |
| `fields: BTreeMap<String, FieldValue>` | `build_type_answer`, to find the expected answer for a <code v-pre>{{type:Field}}</code> token |
| `model_name: String` | `draw_review` in `ui::review`, lowercased into the card-type chip (uppercased in the card panel's header, as-is in the compact row) |
| `deck_name: String` | `draw_review` in `ui::review`, which hands it to `header_line`/`compact_line` in `ui::review::rows` for the breadcrumb |
| `buttons: Vec<u8>` | `grade` (an out-of-range ease is ignored) and, as `buttons.len()`, `grade_pills`/`grade_row` in `ui::review::rows` for the grade pills or one-row grade list |
| `next_reviews: Vec<String>` | `grade_pills`/`grade_row` in `ui::review::rows`, the per-button interval labels |

## Invariants

- **`deck_stats` returns fully qualified `Parent::Child` names.**
  `getDeckStats` reports each deck's own short name (`"Verbs"`), while
  `guiDeckReview` and the picker's top-level filter both need the path
  (`"Spanish::Verbs"`), so `deck_stats` fetches `deckNamesAndIds` first
  and cross-references it by `deck_id` to overwrite `stat.name`. Without
  the cross-reference `guiDeckReview` cannot resolve the name, fails
  silently, and every subdeck row in the picker becomes a no-op — the
  regression this two-call shape exists to prevent.
- **`gui_current_card` maps "review is not currently active" to
  `Ok(None)`.** AnkiConnect raises an error string rather than returning
  `null` when the reviewer has no card, and that state is routine: right
  after `guiDeckReview` on a deck whose due cards are all suppressed by
  daily limits, or on a finished deck. The match is a substring test
  against `"review is not currently active"` on an
  `Error::AnkiConnect(msg)`, so AnkiConnect's surrounding wording
  (`"Gui review is not currently active."`) can drift without breaking
  it. Propagating it instead would turn a skippable deck into
  `Screen::Error`.
- **A non-empty `error` field must become an `Err` explicitly.**
  AnkiConnect answers with HTTP 200 and puts failures in the envelope,
  so `invoke` checks `resp.get("error").and_then(|e| e.as_str())` before
  looking at `result`: the success case sends `"error": null`, whose
  `as_str()` is `None`, and any string at all is an error. Skip the
  check and a failed action deserializes `"result": null` into whatever
  the caller asked for, or fails with a confusing parse message.
- **`result` must be present, but may be `null`.** A missing key is
  `Error::BadResponse("missing result field")`; `null` is handed to
  `serde_json::from_value`, which is exactly how `"result": null`
  becomes `Ok(None)` for `Option<CurrentCard>` — the second, quieter
  "no card" path alongside the error-string one.
- **`cards_info` is called lazily, never eagerly.** The only consumer is
  a closure `enter_front` passes to `build_type_answer`, evaluated only
  when the front carries a <code v-pre>{{type:cloze:Field}}</code> token
  and the ordinal is needed to pick which <code v-pre>{{cN::…}}</code>
  deletion this card tests — `guiCurrentCard` does not report it. Every
  other card costs zero extra round-trips. See
  [Type answer](/flows/type-answer).
- **The version gate lives in `run::preflight`, not in the client.**
  `invoke` always sends `"version": 6` in the envelope; deciding that an
  older AnkiConnect is unusable is a startup policy, and the client
  would have to hold state to enforce it.
- **Every method takes `&self`, never `&mut self`.** `HttpAnkiClient`
  needs no mutable state — `ureq::Agent` does its own pooling — and the
  signature is what lets `App` call the client from inside a match on
  its own `screen`: `reveal` matches `&self.screen` for the front side
  and calls `self.client.gui_show_answer()` in the arm, and the suspend
  branch reads `card.card_id` out of `&self.screen` and calls
  `self.client.suspend(&[id])` beside it. The same signature is why
  `FakeClient` wraps its scripted queue and its call logs in `RefCell`:
  a `&self` double can still record what it was asked.

## Failure modes

| Failure | Raised as | Handled where | User sees |
|---|---|---|---|
| the POST does not complete — Anki not running, wrong port, timeout | `Error::Unreachable(url)`; `ureq`'s own error is discarded by the `map_err` closure, so a refused connection and a timeout are indistinguishable | `run::preflight` prints to stderr and exits; mid-session the [error funnel](/architecture/overview#error-funnel) draws `Screen::Error` | `could not reach Anki at … (is Anki running with AnkiConnect?)` |
| the body is not JSON | `Error::BadResponse(<serde message>)` | same funnel | `unexpected AnkiConnect response: …` |
| the envelope's `error` is a string | `Error::AnkiConnect(msg)` | same funnel | `AnkiConnect returned an error: <Anki's own message>` |
| the envelope has no `result` key | `Error::BadResponse("missing result field")` | same funnel | `unexpected AnkiConnect response: missing result field` |
| `result` does not match the expected shape | `Error::BadResponse(<serde message>)` | same funnel | as above |
| the reviewer has no active card | **swallowed** — `gui_current_card` turns the matching `Error::AnkiConnect` into `Ok(None)` | the caller treats `None` as "deck done": `advance_deck_or_finish` moves to the next queued deck, or finishes the session | the next deck's first card, or the summary screen |

`Error::Io` is never raised here. Anki is reached over HTTP, not the
filesystem, so `ureq` failures flatten into `Unreachable` and JSON
failures into `BadResponse`; `Io` enters the process from terminal setup
in `run` and from media file reads. `Error::Config` and `Error::Media`
likewise never originate in this module.

Five call sites swallow this module's errors *in the caller* rather
than here, and those swallows belong to `app`: `let _ =
self.client.gui_deck_browser()` in `leave_card`, `let _ =
self.client.gui_play_audio()`, `self.client.suspend(&[id]).is_ok()` and `self.client.gui_undo().is_ok()`
in `handle_review`, and `self.client.cards_info(…).ok()` in
`enter_front`. See [Grade / suspend / undo](/flows/grade-suspend-undo).

## Cost & blocking

`ureq` is synchronous and tanki is single-threaded, so every method on
this trait is a stall in the draw loop — see
[Blocking model](/architecture/overview#blocking-model).

- **One round-trip per method, except two.** `deck_stats` is two POSTs
  (`deckNamesAndIds` then `getDeckStats`), so opening the picker and
  every return to it costs double.
- **`wait_for_current_card` can sleep for half a second.**
  `poll_current_card` is called with a 500 ms budget and a 25 ms step;
  it fetches, returns on a card, gives up as `Ok(None)` once `waited >=
  budget`, and sleeps `step` otherwise. A warm reviewer returns on the
  first fetch with no sleep at all; a genuinely empty or limit-capped
  deck costs 21 fetches and 20 `std::thread::sleep` calls before
  reporting `None`, and the terminal is frozen for all of it.
- **`poll_current_card` is a free function generic over
  `F: FnMut() -> Result<Option<CurrentCard>>`**, deliberately factored
  out of the trait method so its retry behaviour is unit-testable with a
  counter closure and 1 ms steps instead of a real server and real
  waits.
- **One `ureq::Agent` for the process.** Built once in
  `HttpAnkiClient::new` and reused by every `invoke`, so the connection
  to Anki is pooled rather than re-established per action.
- **Allocation is per call, not per process.** Each `invoke` builds a
  `serde_json::Value` request body, parses the response into another
  `Value`, then clones the `result` sub-value before deserializing it.
  `deck_stats` additionally builds two `BTreeMap`s and clones the
  qualified name of every deck. Nothing in this module is cached: the
  same deck stats are refetched on every trip back to the picker,
  because grading has already changed them.

## Where to change it

Adding an AnkiConnect action means four edits, in this order:

1. A method on `trait AnkiClient` in
   [anki/client.rs](/walkthrough/anki/client), with a doc comment if the
   contract is not obvious from the name — the `Option` returns and
   `cards_info`'s cloze purpose are both documented there.
2. Its `HttpAnkiClient` impl, normally one line:
   `self.invoke("actionName", json!({ … }))`.
3. A `FakeClient` impl in [app/fake.rs](/walkthrough/app/fake). The
   trait has no default bodies, so the test build breaks until the fake
   answers too — that is the mechanism keeping the double honest.
4. The caller, usually a branch of `handle_review` in
   [app/state/review.rs](/walkthrough/app/review-actions) or of
   `handle_picker` in `src/app/state/picker.rs`, documented on
   [app/state/mod.rs](/walkthrough/app/state).

A new response shape needs a `Deserialize` struct in
[anki/types.rs](/walkthrough/anki/types), re-exported from
`src/anki/mod.rs`. Only add the fields tanki reads: `CardInfo` declares
`ord` alone, and everything else `cardsInfo` returns is dropped by
`serde` on the way in.

## Files in this module

Per-file detail: [anki/client.rs](/walkthrough/anki/client),
[anki/types.rs](/walkthrough/anki/types).
