# Anki client

`src/anki/client.rs` defines `AnkiClient`, the trait every AnkiConnect
call goes through, plus `HttpAnkiClient`, its `ureq`-backed
implementation. Tests use a scripted `FakeClient`
(`src/app/fake.rs`, `#[cfg(test)]` only) instead of a real
AnkiConnect server.

| `AnkiClient` method | AnkiConnect action | Called from |
|---|---|---|
| `version()` | `version` | `run::preflight` |
| `media_dir()` | `getMediaDirPath` | `run::preflight` |
| `deck_stats()` | `deckNamesAndIds` + `getDeckStats` | picker load |
| `gui_deck_review(name)` | `guiDeckReview` | starting a session |
| `gui_current_card()` | `guiCurrentCard` | fetching the card in view |
| `wait_for_current_card()` | (polls `gui_current_card`) | starting a session / advancing |
| `gui_show_answer()` | `guiShowAnswer` | reveal |
| `gui_answer_card(ease)` | `guiAnswerCard` | grading |
| `gui_undo()` | `guiUndo` | undo |
| `cards_info(card_ids)` | `cardsInfo` | resolving a cloze card's ordinal |
| `gui_deck_browser()` | `guiDeckBrowser` | returning to the picker |
| `suspend(card_ids)` | `suspend` | suspend |

## Notable behaviour

- **`deck_stats`** double round-trips: `getDeckStats` reports each
  deck's own short name, but `guiDeckReview` and the picker's tree
  need the fully qualified `Parent::Child` path, so `deck_stats` cross-
  references `deckNamesAndIds` by deck id to recover it.
- **`gui_current_card`** maps AnkiConnect's `"Gui review is not
  currently active."` error to `Ok(None)` rather than propagating it —
  that message means the reviewer has no active card (e.g. right after
  `guiDeckReview` on a deck whose due cards are all daily-limit-capped),
  not a failure.
- **`wait_for_current_card`** polls `gui_current_card` — 25ms steps, a
  500ms budget — because Anki fetches the first card asynchronously
  after `guiDeckReview` returns `true`; a warm reviewer returns on the
  first poll with no sleep. The retry loop (`poll_current_card`) is
  factored out so it's unit-testable without real HTTP or long sleeps.
- **`cards_info`** is called only for <code v-pre>{{type:cloze:Field}}</code> cards,
  never eagerly — see [Type answer](/flows/type-answer).

## Files in this module

Per-file detail: [anki/client.rs](/walkthrough/anki/client),
[anki/types.rs](/walkthrough/anki/types).
