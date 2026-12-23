# `src/anki/client.rs`

Defines `AnkiClient`, the trait every AnkiConnect call goes through,
and `HttpAnkiClient`, the `ureq`-backed implementation that actually
talks to a running Anki instance over HTTP — this file owns the whole
JSON-RPC-over-HTTP boundary so the rest of the crate never sees a raw
AnkiConnect request or response.

## Public surface

| Signature | Purpose |
|---|---|
| `fn version(&self) -> Result<u32>` | AnkiConnect API version, used only to gate on `< 6` during preflight. |
| `fn deck_stats(&self) -> Result<Vec<DeckStat>>` | Due-card counts per deck, with fully qualified `Parent::Child` names. |
| `fn gui_deck_review(&self, name: &str) -> Result<bool>` | Opens Anki's reviewer on the named deck. |
| `fn gui_current_card(&self) -> Result<Option<CurrentCard>>` | The card currently in Anki's reviewer, or `None` if the reviewer has no active card. |
| `fn wait_for_current_card(&self) -> Result<Option<CurrentCard>>` | Like `gui_current_card`, but polls through Anki's async first-card fetch after `gui_deck_review`. |
| `fn gui_show_answer(&self) -> Result<bool>` | Flips the reviewer to the answer side. |
| `fn gui_answer_card(&self, ease: u8) -> Result<bool>` | Grades the current card. |
| `fn gui_undo(&self) -> Result<bool>` | Undoes the last answer in Anki. |
| `fn gui_play_audio(&self) -> Result<bool>` | Has Anki replay the audio of the side it is showing. |
| `fn cards_info(&self, card_ids: &[i64]) -> Result<Vec<CardInfo>>` | Card ordinals, needed only for <code v-pre>{{type:cloze:Field}}</code> cards. |
| `fn gui_deck_browser(&self) -> Result<bool>` | Returns Anki's own window to the deck browser. |
| `fn suspend(&self, card_ids: &[i64]) -> Result<bool>` | Suspends cards. |
| `fn media_dir(&self) -> Result<PathBuf>` | Anki's media directory, for resolving image filenames. |
| `pub struct HttpAnkiClient { url: String, agent: ureq::Agent }` | The real `AnkiClient` implementation; fields are private. |
| `impl HttpAnkiClient { fn new(url: impl Into<String>) -> Self }` | Constructs a client bound to an AnkiConnect URL (`config.anki_url`). |

`invoke` (`fn invoke<T: DeserializeOwned>(&self, action: &str, params: Value) -> Result<T>`)
and `poll_current_card` are private — the file's real internal
machinery, not part of the trait.

## Internal walkthrough

The trait declaration at the top is the whole contract: one method
per AnkiConnect action tanki needs, each returning the crate's own
`Result`. Three methods carry doc comments explaining *why* they exist
rather than just what they do — `wait_for_current_card` (the
async-fetch race after `guiDeckReview`), `cards_info` (why a
cloze card's tested deletion isn't in `guiCurrentCard`'s output) and
`gui_play_audio` (why Anki plays the clip rather than tanki) —
because each would look redundant without that context.

Below the trait, `poll_current_card` is a free function, not a trait
method or a method on `HttpAnkiClient`. It's generic over
`F: FnMut() -> Result<Option<CurrentCard>>` specifically so the retry
loop itself — sleep-until-budget-exhausted-or-hit — can be unit
tested by passing a closure that counts calls and fakes results,
with no real HTTP and no real sleeping (the tests use 1ms steps).
`wait_for_current_card` on `HttpAnkiClient` then becomes a two-line
wrapper: pass `|| self.gui_current_card()` as `fetch`, with the real
500ms/25ms budget/step.

`HttpAnkiClient` itself holds a `ureq::Agent` and the configured URL.
Every trait method funnels through the single private `invoke`
helper, which builds the AnkiConnect envelope
(`{"action", "version": 6, "params"}`), POSTs it, and unpacks the
response: a network failure becomes `Error::Unreachable`, a JSON
decode failure becomes `Error::BadResponse`, a non-null `"error"`
field becomes `Error::AnkiConnect`, and a missing `"result"` field is
also `Error::BadResponse`. Every other trait method is a one-line
call into `invoke` with the right action name and params — except
`deck_stats` and `gui_current_card`, which need extra shaping around
that raw call.

`deck_stats` is the one method that makes two AnkiConnect calls.
`getDeckStats` reports each deck's own short name (e.g. `"Verbs"`),
but `gui_deck_review` and the picker's tree need the fully qualified
`Parent::Child` path to address a nested deck — so `deck_stats` also
calls `deckNamesAndIds`, builds a `deck_id -> qualified_name` map
from it, and rewrites `stat.name` on every `DeckStat` before
returning. Skipping this cross-reference doesn't just cosmetically
mislabel nested decks: it silently makes `guiDeckReview("Verbs")`
fail to resolve, which is why the test
`deck_stats_uses_qualified_name_for_nested_decks` exists as a
regression pin, not just a shape check.

`gui_current_card` maps one specific AnkiConnect error string —
`"Gui review is not currently active."` — to `Ok(None)` instead of
letting it propagate as `Error::AnkiConnect`. AnkiConnect raises that
error (rather than returning `null`) whenever the reviewer has no
card to show: right after `guiDeckReview` on a deck whose due cards
are all daily-limit-capped, or once a deck is finished. Without this
mapping, that ordinary "nothing left to review" case would crash the
app to `Screen::Error` instead of letting the review loop skip the
deck or finish normally.

## Key excerpt(s)

The poll loop `wait_for_current_card` delegates to — the whole reason
it's pulled out as a free function is that its exit conditions (card
found vs. budget exhausted) need to be exercised without a live
AnkiConnect server or a real 500ms sleep:

```rust
fn poll_current_card<F>(
    mut fetch: F,
    budget: Duration,
    step: Duration,
) -> Result<Option<CurrentCard>>
where
    F: FnMut() -> Result<Option<CurrentCard>>,
{
    let mut waited = Duration::ZERO;
    loop {
        if let Some(card) = fetch()? {
            return Ok(Some(card));
        }
        if waited >= budget {
            return Ok(None);
        }
        std::thread::sleep(step);
        waited += step;
    }
}
```

The `deck_stats` cross-reference, the file's other non-obvious piece:

```rust
let names: BTreeMap<String, i64> = self.invoke("deckNamesAndIds", json!({}))?;
let qualified_by_id: BTreeMap<i64, &String> =
    names.iter().map(|(name, id)| (*id, name)).collect();
let deck_names: Vec<&String> = names.keys().collect();
let stats: BTreeMap<String, DeckStat> =
    self.invoke("getDeckStats", json!({ "decks": deck_names }))?;
```

## Callers / callees

[`App::start`, `return_to_picker`, `advance_deck_or_finish`, and
`enter_front`](/walkthrough/app/state), plus [review actions like
`handle_review`, `reveal`, and `grade_advance`](/walkthrough/app/review-actions),
call through a generic `C: AnkiClient` field; [`run::preflight`](/walkthrough/run)
calls `version` and `media_dir` directly. `HttpAnkiClient` depends on
[`crate::error::Error`/`Result`](/walkthrough/error) for every
failure mode and on [`crate::anki::types`](/walkthrough/anki/types)
for the shapes it deserializes into. In tests, `AnkiClient` is
implemented instead by the scripted `FakeClient` in
[`app/fake.rs`](/walkthrough/app/fake).

## Tests

The `#[cfg(test)]` module mocks AnkiConnect's HTTP surface with
`httpmock` rather than exercising a real Anki instance. It pins:
response parsing (`version_parses_result`), a non-null `"error"`
field becoming `Err(Error::AnkiConnect)` (`nonnull_error_becomes_err`),
both ways `gui_current_card` can report "no card" collapsing to
`None` — a literal `null` result (`gui_current_card_null_is_none`)
and the `"Gui review is not currently active."` error text
(`gui_current_card_review_inactive_is_none`) — full field parsing
including the `fields` map (`gui_current_card_parses_card`,
`gui_current_card_parses_fields_map`), the `deck_stats` two-call
cross-reference in the flat case (`deck_stats_maps_two_calls`) and
the nested-deck regression (`deck_stats_uses_qualified_name_for_nested_decks`),
request-body shape for a grading call (`gui_answer_card_sends_ease`),
and `poll_current_card`'s three exit paths in isolation — a card
appearing after empty reads (`poll_returns_card_that_appears_after_empty_reads`),
giving up as `None` after the budget elapses
(`poll_gives_up_as_none_after_budget`), and propagating a fetch error
without retrying (`poll_propagates_fetch_error`).

## See also

- [Anki client](/architecture/anki-client)
- [Review session](/flows/review-session)
