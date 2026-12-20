# Flow: type-in-the-answer

Starts when the review loop enters a card whose question HTML carries
Anki's <code v-pre>{{type:Field}}</code> or
<code v-pre>{{type:cloze:Field}}</code> token; ends with the same card
on `Side::Back` showing a character-level diff of what was typed
against what was expected — or, on any of the degradation paths below,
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
  true. `run::event_loop` checks `is_typing()` *before* consulting the
  keymap, so every printable key — including `space`, digits, and
  whatever letters the reviewer bound to grades — routes to `type_key`
  as literal text instead of firing an `Action`. The one exception is
  `Ctrl-C`, tested first. See
  [Event loop](/architecture/event-loop).
- The three render inputs (`Theme`, `ClassMap`, `Highlighter`) were
  built in `App::new` (and are rebuilt together if Omarchy switches theme,
  which does not touch a card already on screen) — see
  [Rendering pipeline](/architecture/rendering-pipeline).

## Sequence

```mermaid
sequenceDiagram
    participant A as App
    participant TA as render::typeans
    participant AC as AnkiConnect

    Note over A: card front HTML contains [[type:Field]]<br/>or [[type:cloze:Field]]
    A->>TA: parse_type_field(html)
    TA-->>A: (TypeField { name, cloze }, html with token stripped)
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

    Note over A: reviewer types into the input row (space types<br/>a literal space, it does not reveal)
    A->>AC: guiShowAnswer  (enter checks the answer)
    A->>TA: typeans::compare(input, expected, CompareOpts)
    TA-->>A: TypeComparison { provided, correct, exact }
    Note over A: back side draws the two span runs — one row when<br/>both fit, "you"/"ans" stacked on two when not
```

## Step by step

| Step | Trigger | AnkiConnect call | App mutation | Drawn |
|---|---|---|---|---|
| 1. detect the token | `enter_front` calls `build_type_answer(&card, ord_closure)` | — | none yet; `parse_type_field` returns `TypeField { name, cloze }` plus the question HTML with the *first* matching token cut out | — |
| 2. resolve the ordinal (cloze only) | the `ord` closure `build_type_answer` was handed, evaluated only when `tf.cloze` | `cardsInfo` with `{ "cards": [card_id] }`, reading `CardInfo::ord` off the first result | none | — |
| 3. build the expected text | `cloze_expected(&fv.value, ord)` for a cloze token, `expected_answer(&fv.value)` otherwise, against `card.fields[&tf.name]` | — | `TypeAnswerState { field, expected, input: String::new(), comparison: None, unsupported: None }` moves into `Screen::Review::type_answer` | — |
| 4. render the front | `render_side` on the *stripped* HTML from step 1 | — | `Screen::Review { side: Side::Front, front, back: None, type_answer }`; `scroll` reset to 0, `image`/`image_label` refreshed from `front.images` | question body with no raw token; the card's type chip gains `· type-in` (shown uppercased in the panel header); input strip is a raised tinted field with an accent `❯ ` prompt and an accent `▌` cursor; the reveal pill reads `ENTER  CHECK ANSWER` rather than `SPACE  SHOW ANSWER`, and without pills the hint row leads with `enter check` rather than `space reveal` |
| 5. a printable key | `type_key`, `KeyCode::Char(c)` | — | `ta.input.push(c)` — including `' '`, which is why space does not reveal here | the strip's input run grows |
| 6. backspace | `type_key`, `KeyCode::Backspace` | — | `ta.input.pop()` | one character shorter |
| 7. scroll while typing | `type_key`, `KeyCode::Up` / `Down` | — | `self.scroll` saturating ∓1 | the card body scrolls; the strip does not move |
| 8. `enter` | `type_key`, `KeyCode::Enter` → `reveal()` | `guiShowAnswer` | `ta.comparison = Some(typeans::compare(&ta.input, &ta.expected, opts))` with `opts` read from `config.type_cfg`; then `side = Side::Back`, `back = Some(render_side(answer_html, …))`, `image`/`image_label` recomputed from `back.images`, `scroll` back to 0, and any audio the back adds over the front autoplayed | dim recap of the question, a rule, the answer body, and the diff strip |
| 9. strip the token from the answer | still inside `reveal`, `parse_type_field(&answer_html)` run purely for its stripped output | — | none — the second `TypeField` is discarded | the back never shows a raw `[[type:…]]` either |
| 10. lay out the diff | `type_strip_lines(ta, Side::Back, theme, width)` during the draw, then `clamp_spans` per row | — | none; `ui` reads `App` and does not mutate it | `you` and `ans` runs — `Good` green, `Bad` red, `Missed` amber underlined |

Step 2 is the reason `build_type_answer` takes
`ord: impl FnOnce() -> Option<u32>` instead of a `u32`: the closure
wraps a blocking `cardsInfo` round-trip, and a non-cloze type card
must not pay for a value it will never read.
`guiCurrentCard` reports no ordinal, so for cloze there is no cheaper
source.

Step 10 is where the one-row/two-row decision is made, and it is made
from measured cell widths, not a guess. `diff_spans` prefixes each run
with its label plus two spaces (`"you  "`, `"ans  "`), so a row costs
3 cells of indent plus the label-and-content run. If
`3 + width(you) + 5 + width(ans)` fits the pane width, both runs share
one row separated by five spaces; otherwise each gets its own row
behind the same 3-cell indent, and `review_rows` is told the
strip is two rows tall. A sentence-length cloze answer is exactly the
text the reviewer came for, so stacking beats truncating.

Truncation is still the last resort. `draw_review` passes every strip
row through `clamp_spans`, which fills a cell budget span by span and
cuts the span that crosses the boundary with `cut_to_cells` — no
ellipsis, and it stops rather than splicing the next span into a spare
cell left by a dropped wide character. So expected text longer than the
pane width less its 3-cell indent and 5-cell label loses its tail.

## Error branches

| Step | Failure | Lands |
|---|---|---|
| 2 | `cards_info` fails — Anki closed mid-session, an AnkiConnect error, a transport error | **swallowed** by the closure's `.ok()` in `enter_front`, which yields `None`; `build_type_answer` turns that into `unsupported: Some("cloze ordinal unavailable")` and review continues |
| 2 | `cards_info` succeeds but returns an empty array | same `None` via `.and_then(|v| v.first()…)`, same `"cloze ordinal unavailable"` note; review continues |
| 3 | the token names a field the note does not carry (`card.fields.get(&tf.name)` is `None`) | `unsupported: Some("type field 'X' not found")`, on the already-stripped HTML; review continues |
| 3 | no cloze deletion in the field carries this card's ordinal, or every matching deletion reduces to empty text | `cloze_expected` returns `None` → `unsupported: Some("no cN deletion in 'X'")`; review continues |
| 4–8 | any `unsupported` state | `is_typing()` is false, so `run::event_loop` routes keys through the normal keymap and the card reveals with `space` like any other; `type_strip_lines` draws the note dim in place of the input field (no raised tint), and the reveal pill and hint row keep `space` |
| 8 | `gui_show_answer` fails | the `?` in `reveal` propagates an `Err` out of `App::handle`, and `run::event_loop` converts it to `Screen::Error` — see [Error funnel](/architecture/overview#error-funnel). The comparison is computed *after* this call, so a failure here leaves `comparison: None` and the front intact |

Every branch in the first four rows degrades one card, never the
session: `unsupported` is a per-`TypeAnswerState` field, and the next
card runs `build_type_answer` from scratch. That is the whole point of
returning a note string rather than an `Error`.

## Edge cases

- **Empty input, then `enter`.** `compare("", expected)` produces a
  `provided` run that is only the `you` label and a `correct` run that
  is entirely `Missed`, with `exact: false`. The expected answer is
  shown in full, underlined — which is the useful outcome, so there is
  no special case for it.
- **`ignore_case` / `ignore_whitespace` on.** `compare` normalizes
  *both* strings before diffing — `split_whitespace().join(" ")` then
  `to_lowercase()`, in that order — and the `DiffSpan`s carry the
  normalized text. So with `ignore_case` on, the `ans` row renders
  lowercased even though the note field is not. Both default to false;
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
- **Expected text wider than the terminal.** Two rows first, then the
  tail-cut described under Step 10. Nothing wraps: the strip is a
  fixed-height `Paragraph` with no `Wrap`.
- **A field value carrying media or markup.** `expected_answer` runs
  the raw field through `SOUND_REF_RE`, then `Html::parse_fragment` and
  `.text()`, then `trim` — so `[sound:…]`, tags and HTML entities never
  reach the comparison. `cloze_expected` funnels its joined string
  through the same function.
- **Terminal under 22 rows.** `review_rows` switches to the compact
  layout — the header, progress and card title merge into one row, the
  card loses its panel, the gap rows and the pills go — but the strip
  keeps its row, or its two. The type strip is card business, not
  chrome.
- **`esc` while typing.** `type_key` maps it to `return_to_picker`,
  because with every printable key captured as text there is no key
  left to bind. That stops audio, drops `image`/`image_label`, clears
  `deck_queue`, best-effort calls `guiDeckBrowser`, then refetches
  `deckNamesAndIds` + `getDeckStats` and rebuilds the tree with the
  saved expansion and selection restored. Whatever was typed is
  discarded with the `Screen::Review` that held it.
- **`Ctrl-C` while typing.** `run::event_loop`'s `is_ctrl_c` test runs
  before `is_typing()`, so it still dispatches `Action::Quit` and tanki
  exits. Without that ordering, `c` would be swallowed as input and the
  universal exit would not work on a type card.
- **Cards that are not type cards.** `parse_type_field` returns `None`,
  `build_type_answer` hands back `card.question` unchanged with
  `type_answer: None`, `review_rows` is told the strip is zero
  rows, and none of the above runs — see
  [Review session](/flows/review-session).

## Source anchors

In call order:

- `is_ctrl_c`, `event_loop` in `src/run.rs` — the key routing that puts
  the reviewer in typing mode
- `enter_front` in `src/app/state/review.rs` — the caller, including the
  lazy `ord` closure around `cards_info`
- `build_type_answer` in `src/app/state/typing.rs` — the whole
  supported/unsupported decision
- `parse_type_field`, `expected_answer`, `cloze_expected` in
  `src/render/typeans.rs`
- `App::is_typing`, `App::type_key` in `src/app/state/typing.rs`
- `App::reveal` in `src/app/state/review.rs` — `gui_show_answer`, the
  comparison, the second token strip, the back render
- `compare`, `push_span`, `CompareOpts`, `TypeComparison`, `DiffSpan`,
  `DiffKind` in `src/render/typeans.rs`
- `draw_review` in `src/ui/review/mod.rs`; `type_strip_lines` and
  `diff_spans` in `src/ui/review/typing.rs`; `review_rows` in
  `src/ui/review/layout.rs`; `clamp_spans` and `cut_to_cells` in
  `src/ui/text.rs`
- `TypeConfig` in `src/config.rs` — the `[type]` table behind
  `CompareOpts`

Per-file detail: [render/typeans.rs](/walkthrough/render/typeans),
[app/state/mod.rs](/walkthrough/app/state),
[app/state/review.rs](/walkthrough/app/review-actions),
[ui/review](/walkthrough/ui/review), [run.rs](/walkthrough/run).
