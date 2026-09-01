# `src/anki/types.rs`

The `serde::Deserialize` shapes that `HttpAnkiClient` parses
AnkiConnect's JSON responses into — this file owns the mapping from
AnkiConnect's on-the-wire field names (often `camelCase` or partial)
to the `snake_case` structs the rest of the crate works with.

## Public surface

| Signature | Purpose |
|---|---|
| `pub struct FieldValue { pub value: String, pub order: u32 }` | One note field's text and its position in the note editor, from `guiCurrentCard`'s `fields` map. |
| `pub struct CurrentCard { pub card_id: i64, pub question: String, pub answer: String, pub deck_name: String, pub buttons: Vec<u8>, pub next_reviews: Vec<String>, pub fields: BTreeMap<String, FieldValue>, pub model_name: String }` | The reviewer's current card, from `guiCurrentCard`. |
| `pub struct CardInfo { pub ord: u32 }` | A card's zero-based ordinal within its note, from `cardsInfo`. |
| `pub struct DeckStat { pub deck_id: i64, pub name: String, pub new_count: u32, pub learn_count: u32, pub review_count: u32 }` | One deck's due-card counts, from `getDeckStats` (with `name` rewritten by `deck_stats`). |
| `pub fn DeckStat::total(&self) -> u32` | Sum of `new_count + learn_count + review_count`. |

## Internal walkthrough

The file is four `#[derive(Deserialize)]` structs in the order
AnkiConnect calls that produce them appear in `client.rs`, plus one
small `impl` block. Every field-name mismatch between AnkiConnect's
JSON and Rust's naming convention is handled with `#[serde(rename)]`
rather than a manual deserializer, keeping the mapping declarative
and visible in one place.

`FieldValue` is deliberately minimal — AnkiConnect's `fields` map
entries carry more than `value`/`order`, but tanki only ever reads
those two, so the rest is left off the struct and silently dropped
by serde. `#[derive(Default)]` lets callers construct a placeholder
`FieldValue` (e.g. `.unwrap_or_default()` on a missing field lookup)
without hand-rolling one.

`CurrentCard` mirrors `guiCurrentCard`'s result object field-for-field.
Four fields use `#[serde(rename = "...")]` because AnkiConnect's JSON
keys are `camelCase` (`cardId`, `deckName`, `nextReviews`,
`modelName`) while the Rust struct is `snake_case`. `buttons`,
`next_reviews`, `fields`, and `model_name` all carry
`#[serde(default)]` — not every AnkiConnect response variant
populates every one of these (a card with no cloze fields never
returns `fields`, for instance), and requiring them would turn an
absent-but-harmless key into a hard parse failure. `fields` is a
`BTreeMap<String, FieldValue>` keyed by field name (e.g. `"Answer"`),
which is how [review actions](/walkthrough/app/review-actions) look
up the expected answer for type-in-the-answer cards.

`CardInfo` holds only `ord`, with a doc comment explaining why it
exists at all: on a cloze card, `ord` is the card's zero-based
ordinal within its note, and identifies which <code v-pre>{{cN::…}}</code> deletion
this specific card tests (`N == ord + 1`) — information
`guiCurrentCard` never reports, since AnkiConnect only exposes it via
`cardsInfo`. This is why `client.rs`'s `cards_info` method exists as
a second, on-demand call rather than being folded into
`gui_current_card`.

`DeckStat` maps `getDeckStats`'s per-deck object directly — `deck_id`
here is unusual in this file for *not* using `#[serde(rename)]`,
because AnkiConnect's `getDeckStats` result objects already use
`deck_id`/`new_count`/`learn_count`/`review_count` as their literal
JSON keys (unlike `guiCurrentCard`'s camelCase). `name` is populated
by that same call but is a deck's short name only; `client.rs`'s
`deck_stats` overwrites it post-deserialization with the qualified
`Parent::Child` path recovered from a second `deckNamesAndIds` call —
this file has no way to express that cross-reference, since it only
describes one response's shape at a time. `total()` is the one piece
of derived, non-wire behavior in the file: the picker sums a deck row
by adding these three counts rather than duplicating the addition at
every call site.

## Key excerpt(s)

The rename/default pattern that carries `CurrentCard` across the
camelCase/snake_case and optional-field gaps:

```rust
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

## Callers / callees

[`client.rs`](/walkthrough/anki/client) deserializes AnkiConnect's
JSON directly into these types inside `invoke`, and its `deck_stats`
method mutates `DeckStat::name` after the fact. Consumers read the
parsed structs rather than raw JSON: [`App::enter_front` and review
actions](/walkthrough/app/review-actions) read `CurrentCard`'s
`question`/`answer`/`fields` and `CardInfo::ord` for cloze cards, and
[the picker's deck tree](/walkthrough/app/deck-tree) reads `DeckStat`
(including `total()`) to build its rows.

## Tests

This file has no `#[cfg(test)]` module of its own — its structs are
exercised indirectly through `client.rs`'s tests (e.g.
`gui_current_card_parses_card` and `gui_current_card_parses_fields_map`
for `CurrentCard`/`FieldValue`, `deck_stats_maps_two_calls` and
`deck_stats_uses_qualified_name_for_nested_decks` for `DeckStat`),
which deserialize mocked AnkiConnect JSON through these exact types.

## See also

- [Anki client](/architecture/anki-client)
- [Review session](/flows/review-session)
