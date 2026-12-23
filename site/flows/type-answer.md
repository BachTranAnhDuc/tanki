# Flow: type-in-the-answer

Starts when the review loop enters a card whose question HTML carries
Anki's <code v-pre>{{type:Field}}</code> or
<code v-pre>{{type:cloze:Field}}</code> token; ends with the same card
on `Side::Back` showing whether what was typed was right, and a
character-level diff when it was not — or, on any of the degradation paths below,
with a dim note and an ordinary reveal.

## Preconditions

- The card arrived through `wait_for_current_card`, so its
  `CurrentCard` already carries `question`, `answer` and the note's
  `fields` map. Nothing here re-queries `guiCurrentCard`.
- `parse_type_field` found an `[[type:…]]` token in `card.question`.
  That is the rendered form of the template's
  <code v-pre>{{type:Field}}</code>; the double-bracket spelling is
  what AnkiConnect hands back.
- `Screen::Review` is live with `side: Side::Front` and
  `type_answer: Some(_)`.
- That state's `unsupported` is `None`, which makes `App::is_typing()`
  true. `App::on_key` checks `is_typing()` *before* consulting the
  keymap, so every printable key — including `space`, digits, and
  whatever letters the reviewer bound to grades — routes to `type_key`
  as literal text instead of firing an `Action`. The one exception is
  `Ctrl-C`, tested first. See
  [Event loop](/architecture/event-loop).
- The three render inputs (`Theme`, `ClassMap`, `Highlighter`) were
  built in `App::new` (and are rebuilt together if Omarchy switches theme,
  which also recolours the card on screen and keeps the typed text) — see
  [Rendering pipeline](/architecture/rendering-pipeline).

## Sequence

```mermaid
sequenceDiagram
    participant A as App
    participant TA as render::typeans
    participant AC as AnkiConnect

    Note over A: card front HTML contains [[type:Field]]<br/>or [[type:cloze:Field]]
    A->>TA: parse_type_field(html)
    TA-->>A: (TypeField { name, cloze }, html with a mark in its place)
    alt cloze
        A->>AC: cardsInfo([card_id])  (lazy — only for cloze)
        AC-->>A: ord
        A->>TA: cloze_expected(field_value, ord)
        Note over TA: joins every cN deletion whose<br/>number is ord + 1, with ", "
    else plain type field
        A->>TA: expected_answer(field_value)
        Note over TA: strips [sound:…], strips HTML tags,<br/>decodes entities, trims
    end
    TA-->>A: expected text, or None (unsupported → plain reveal)
    Note over A: TypeAnswerState { expected, input: "", unsupported: None }

    Note over A: reviewer types at the prompt in the card (space types<br/>a literal space, it does not reveal)
    A->>AC: guiShowAnswer  (enter checks the answer)
    A->>TA: typeans::compare(input, expected, CompareOpts)
    TA-->>A: TypeComparison { provided, correct, exact }
    Note over A: back side draws ✓ answer, or ✗ typed → answer on one row<br/>when it fits and on two when not
```

## Step by step

| Step | Trigger | AnkiConnect call | App mutation | Drawn |
|---|---|---|---|---|
| 1. detect the token | `enter_front` calls `build_type_answer(&card, ord_closure)` | — | none yet; `parse_type_field` returns `TypeField { name, cloze }` | — |
| 2. resolve the ordinal (cloze only) | the `ord` closure `build_type_answer` was handed, evaluated only when `tf.cloze` | `cardsInfo` with `{ "cards": [card_id] }`, reading `CardInfo::ord` off the first result | none | — |
| 3. build the expected text | `cloze_expected(&fv.value, ord)` for a cloze token, `expected_answer(&fv.value)` otherwise, against `card.fields[&tf.name]` | — | `TypeAnswerState { field, expected, input: String::new(), comparison: None, unsupported: None }` moves into `Screen::Review::type_answer` | — |
| 4. render the front | `App::render`: `render_side` on the question HTML with `TYPE_SENTINEL` in place of the *first* matching token | — | `Screen::Review { side: Side::Front, front, back: None, type_answer }`; `scroll` reset to 0, `image` refreshed from `front.images` | the question, with an accent `❯ ` prompt and an accent `▌` cursor on the line where the template asks for the answer; the button reads `enter check answer` rather than `space show answer` |
| 5. a printable key | `type_key`, `KeyCode::Char(c)` | — | `ta.input.push(c)` — including `' '`, which is why space does not reveal here; `follow_input = true` | the input grows, scrolled into view if the card is longer than the screen |
| 6. backspace | `type_key`, `KeyCode::Backspace` | — | `ta.input.pop()`; `follow_input = true` | one character shorter |
| 7. scroll while typing | `type_key`, `KeyCode::Up` / `Down` / `PageUp` / `PageDown` | — | `scroll_by` a row or half a page; `follow_input = false` | the card scrolls, the input with it |
| 7a. `tab` | `type_key` → `toggle_hint` | — | `hint_open` flips and `front` is rendered again; nothing if the front has no hint | `▸ Definition` becomes `▾` and what it hides, or the other way round |
| 7b. `ctrl-r`, `ctrl-s` | `type_key` → `handle_review` with `Action::Replay` / `Action::Suspend` | `guiPlayAudio` / `suspend` | as in [Review session](/flows/review-session); any other chord is ignored rather than typed as its letter | the keys row names these two and `ctrl+c`, not `r`, `s` and `q`, which would only be typed |
| 8. `enter` | `type_key`, `KeyCode::Enter` → `reveal()` | `guiShowAnswer` | `ta.comparison = Some(typeans::compare(&ta.input, &ta.expected, opts))` with `opts` read from `config.type_cfg`; then `side = Side::Back`, `back = Some(render_side(answer_html, …))`, `image` recomputed from `back.images`, and `scroll` back to 0 | the answer, with the result on the line the template gives it, and the outline green or red |
| 9. mark the token in the answer | still inside `reveal`, `App::render` runs `parse_type_field` on the answer's HTML for its marked output | — | none — the second `TypeField` is discarded | the back never shows a raw `[[type:…]]` either |
| 10. draw the result | `typed_lines(ta, Side::Back, theme, width)` during the draw, spliced in at the mark | — | none | `✓ answer`, or `✗ typed  →  answer` with `Good` green, `Bad` red and struck through, `Missed` underlined |

Step 2 is the reason `build_type_answer` takes
`ord: impl FnOnce() -> Option<u32>` instead of a `u32`: the closure
wraps a blocking `cardsInfo` round-trip, and a non-cloze type card
must not pay for a value it will never read.
`guiCurrentCard` reports no ordinal, so for cloze there is no cheaper
source.

Step 10 decides three things. `TypeAnswerState::matched` says whether
there is anything to show: `None` when nothing was typed, so the back has
no result line and the outline stays in the accent. A match is one line,
`✓ answer`. A miss is `✗ typed  →  answer`, on one row when its measured
width fits the card and on two when it does not. When less than half of
the longer of the two lines matches (`mostly_wrong`), the letters they
share are chance, so the typed answer is struck through whole and the
right one drawn plain green.

The result is a line of the card like any other, so a long one wraps and
scrolls with the card. Nothing is cut.

A template can leave the token out of the back, or put it inside a `<pre>`
or a table, where no line can be spliced in. The result, like the input
on the front, then goes after everything else on the card.

## Error branches

| Step | Failure | Lands |
|---|---|---|
| 2 | `cards_info` fails — Anki closed mid-session, an AnkiConnect error, a transport error | **swallowed** by the closure's `.ok()` in `enter_front`, which yields `None`; `build_type_answer` turns that into `unsupported: Some("cloze ordinal unavailable")` and review continues |
| 2 | `cards_info` succeeds but returns an empty array | same `None` via `.and_then(|v| v.first()…)`, same `"cloze ordinal unavailable"` note; review continues |
| 3 | the token names a field the note does not carry (`card.fields.get(&tf.name)` is `None`) | `unsupported: Some("type field 'X' not found")`, on the already-marked HTML; review continues |
| 3 | no cloze deletion in the field carries this card's ordinal, or every matching deletion reduces to empty text | `cloze_expected` returns `None` → `unsupported: Some("no cN deletion in 'X'")`; review continues |
| 4–8 | any `unsupported` state | `is_typing()` is false, so `run::event_loop` routes keys through the normal keymap and the card reveals with `space` like any other; `typed_lines` puts the note, dim, where the input would be, and the button keeps `space show answer` |
| 8 | `gui_show_answer` fails | the `?` in `reveal` propagates an `Err` out of `App::handle`, and `run::event_loop` converts it to `Screen::Error` — see [Error funnel](/architecture/overview#error-funnel). The comparison is computed *after* this call, so a failure here leaves `comparison: None` and the front intact |

Every branch in the first four rows degrades one card, never the
session: `unsupported` is a per-`TypeAnswerState` field, and the next
card runs `build_type_answer` from scratch. That is the whole point of
returning a note string rather than an `Error`.

## Edge cases

- **Empty input, then `enter`.** There is nothing to judge, so `matched`
  is `None` and `typed_lines` returns no lines: the answer is already in
  the card.
- **`ignore_case` / `ignore_whitespace` on.** `compare` normalizes
  *both* strings before diffing — `split_whitespace().join(" ")` then
  `to_lowercase()`, in that order — and the `DiffSpan`s carry the
  normalized text. So with `ignore_case` on, a near miss shows the answer
  lowercased even though the note field is not; `✓` shows the field's own
  text. Both default to false;
  they come from `[type]` in `config.toml`, read once per reveal into a
  `CompareOpts` — see [Configuration](/guide/configuration).
- **A cloze card with several deletions at the same ordinal.**
  `cloze_expected` collects every match whose number equals `ord + 1`
  and joins them with `", "`, in document order. The reviewer is
  expected to type them in that order, separated the same way, because
  the diff is character-level over the joined string.
- **A cloze deletion with a hint.** Only the text before the first
  `::` inside the deletion is expected; the remainder is Anki's hint
  and is dropped. A cloze number too large for a `u32` is skipped
  rather than abandoning the deletions already collected.
- **An input longer than the card is wide.** It wraps. `draw_review`
  keeps its end in view, because that is where the cursor is.
- **A field value carrying media or markup.** `expected_answer` runs
  the raw field through `SOUND_REF_RE`, then `Html::parse_fragment` and
  `.text()`, then `trim` — so `[sound:…]`, tags and HTML entities never
  reach the comparison. `cloze_expected` funnels its joined string
  through the same function.
- **Terminal under 16 rows.** `review_rows` switches to the compact
  layout, which has no outline to colour, so the word `Answer` turns
  green or red instead. The input and the result are part of the card and
  stay where they are.
- **`esc` while typing.** `type_key` maps it to `return_to_picker`,
  because with every printable key captured as text there is no key
  left to bind. That drops `image`, clears
  `deck_queue`, best-effort calls `guiDeckBrowser`, then refetches
  `deckNamesAndIds` + `getDeckStats` and rebuilds the tree with the
  saved expansion and selection restored. Whatever was typed is
  discarded with the `Screen::Review` that held it.
- **`Ctrl-C` while typing.** `App::on_key` tests for it before
  `is_typing()`, so it still dispatches `Action::Quit` and tanki exits.
  Without that ordering `type_key` would ignore it like any other chord
  and the universal exit would not work on a type card.
- **Cards that are not type cards.** `parse_type_field` returns `None`,
  so does `build_type_answer`, and none of the above runs — see
  [Review session](/flows/review-session).

## Source anchors

In call order:

- `App::on_key` in `src/app/state/mod.rs` — the key routing that puts
  the reviewer in typing mode
- `enter_front` in `src/app/state/review.rs` — the caller, including the
  lazy `ord` closure around `cards_info`
- `build_type_answer` in `src/app/state/typing.rs` — the whole
  supported/unsupported decision
- `parse_type_field`, `expected_answer`, `cloze_expected` in
  `src/render/typeans.rs`
- `App::is_typing`, `App::type_key` in `src/app/state/typing.rs`
- `App::reveal` in `src/app/state/review.rs` — `gui_show_answer`, the
  comparison, the back render
- `compare`, `push_span`, `CompareOpts`, `TypeComparison`, `DiffSpan`,
  `DiffKind` in `src/render/typeans.rs`
- `TypeAnswerState::matched` in `src/app/state/mod.rs`
- `draw_review` in `src/ui/review/mod.rs`; `typed_lines`,
  `mostly_wrong` and `diff_spans` in `src/ui/review/typing.rs`
- `TypeConfig` in `src/config.rs` — the `[type]` table behind
  `CompareOpts`

Per-file detail: [render/typeans.rs](/walkthrough/render/typeans),
[app/state/mod.rs](/walkthrough/app/state),
[app/state/review.rs](/walkthrough/app/review-actions),
[ui/review](/walkthrough/ui/review), [run.rs](/walkthrough/run).
