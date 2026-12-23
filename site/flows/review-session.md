# Flow: a review session

`space` on a picker row, through Anki's reviewer, to the first card's
front — then reveal, then either the next card or `Screen::Done`.

## Preconditions

`App::screen` is `Screen::Picker { tree, selected }`, so `deck_stats`
has already run and `DeckTree::build` has already pruned every branch
with nothing due — see [Picker load](/flows/picker-load). Every number
this flow snapshots comes out of that tree's `DeckRow`s; the session
entry costs no extra AnkiConnect call to compute it.

`selected` is an index into the *combined* list: row 0 is the synthetic
`All due` entry and rows 1.. are `tree.visible_rows()`. `row_at` in
`src/app/state/picker.rs` is the one place that subtracts the offset, and its
`None` is what means "All due".

## Sequence

```mermaid
sequenceDiagram
    participant U as User
    participant A as App
    participant AC as AnkiConnect
    participant R as render#58;#58;html

    U->>A: space on a picker row (Action#58;#58;Reveal)
    Note over A: entry snapshot, from DeckRows already in hand#58;<br/>session_total, queue_new, queue_learn, queue_review<br/>deck_queue = [selected path] or root_paths(), reversed
    loop advance_deck_or_finish#58; deck_queue.pop()
        A->>AC: guiDeckReview(path)
        A->>AC: guiCurrentCard, polled by wait_for_current_card
        alt a card came back
            AC-->>A: CurrentCard — stop popping
        else still nothing after 500 ms
            AC-->>A: none — pop the next deck
        end
    end
    alt some deck yielded a card
        A->>R: render_side(question)
        R-->>A: RenderedSide (front)
        Note over A: Screen#58;#58;Review { side#58; Front, back#58; None }
    else every queued deck came up empty
        Note over A: Screen#58;#58;Done { reviewed, elapsed, grades }
    end

    U->>A: space / enter (reveal)
    A->>AC: guiShowAnswer
    A->>R: render_side(card.answer)
    R-->>A: RenderedSide (back)
    Note over A: side = Back, back = Some(...)

    U->>A: 1-4, space, s or u
    Note over A: grading and its bookkeeping —<br/>see Grade / suspend / undo
```

The loop is the correction that matters. `guiDeckReview` is not called
once per session; it is called once per entry in `deck_queue`, and the
queue has as many entries as the chosen row has root decks under it.

## Step by step

| Step | Trigger | AnkiConnect call | App mutation | Drawn |
|---|---|---|---|---|
| Resolve the row | `space` → `Action::Reveal` → `App::handle` → `handle_picker` | — | `saved_picker = Some((tree.expanded_paths(), selected))` | still the picker; nothing is drawn until `handle` returns |
| Snapshot the queue | same call, `row_at(&rows, selected)` | — | `session_total = row.due`, or the sum of `r.due` over `rows` with `depth == 0` for `All due`; `queue_new`/`queue_learn`/`queue_review` from the same row's `new`/`learn`/`review`, or the same root sums | — |
| Build the deck queue | same call | — | `deck_queue = vec![row.path]`, or `tree.root_paths()` for `All due`, then `.reverse()` — `advance_deck_or_finish` pops from the back, so reversing is what makes the roots run in display order | — |
| Reset the counters | same call | — | `started = Instant::now()`, `reviewed = 0`, `grades = [0; 4]`, `last_ease = None` | — |
| Walk the queue | `advance_deck_or_finish` | `guiDeckReview(path)` per popped deck | `deck_queue` shrinks by one per iteration | — |
| Wait for the card | same iteration | `guiCurrentCard`, polled by `wait_for_current_card` | none | — |
| Enter the front | `enter_front(card)` | `cardsInfo` only for a `[[type:cloze:…]]` card, lazily | `scroll = 0`, `image = None`, then `screen = Screen::Review { card, side: Side::Front, front, back: None, type_answer }` | question text, deck breadcrumb, the entry queue split, `reviewed`/`session_total` progress |
| Load the image | inside `enter_front`, when `picker.is_some()` and `front.images.first()` is `Some` | — | `image = Some(picker.new_resize_protocol(img))` | the picture inside the card, right of the text |
| Reveal | `space`/`enter` on `Side::Front` → `reveal` | `guiShowAnswer` | `back = Some(render_side(card.answer))`, `side = Side::Back`, `scroll = 0`; `image` is dropped and rebuilt from the back's first image | answer text, with a dim line of the question above it if the answer does not repeat it |
| Open the hint | `tab` on `Side::Front` → `toggle_hint` | — | `hint_open` flips and `front` is rendered again; `enter_front` shuts it for the next card | what the hint hides, in place of its label. Anki is not told, so the grade is not affected |
| Scroll | `j`/`k`, the arrows, `pageup`/`pagedown` → `scroll_by` | — | `scroll`, by a row or by `half_page`; the draw brings it back to the last line | the card, with `↓ 14 more` on the outline while there is more below |
| Replay | `r` on either side | `guiPlayAudio` | none — Anki plays the side it is on, and its deck options decide whether a side also plays by itself | nothing; audio is out of band |
| Grade, suspend, undo | `1`–`4`, `space` on the back, `s`, `u` | — | see [Grade / suspend / undo](/flows/grade-suspend-undo) | — |

Two details in that table are easy to get backwards.

`reveal` renders the back from `card.answer`, the HTML that arrived
with the card on entry. It does *not* re-query `guiCurrentCard` after
`guiShowAnswer`: Anki's notion of "current card" can already have moved
on, and the answer for the card on screen is the one already in hand.

`session_total` is a snapshot, not a countdown. It is written once, in
`handle_picker`, and nothing in `grade` or `grade_advance` touches it.
`progress_edge` in `src/ui/review/rows.rs` draws `reviewed`/`session_total`
on the outline's bottom edge, which is also the progress bar. It drops the
`/total` when `session_total` is `0`, because `12/0` claims a total that was
never known, and leaves the bar empty.

## Error branches

`App::handle` returns `Result`; every `?` below unwinds to
`run::event_loop`, which is the single place that turns an `Err` into
`Screen::Error` — see the
[error funnel](/architecture/overview#error-funnel).

| Step | Failure | Lands |
|---|---|---|
| `guiDeckReview` | Anki unreachable, or it rejects the deck name | `Err` out of `advance_deck_or_finish` → `handle_picker` → `handle` → `Screen::Error`, message verbatim |
| `wait_for_current_card` | transport or decode error | same funnel, `Screen::Error` |
| `wait_for_current_card` | `"Gui review is not currently active."` | **swallowed** in `gui_current_card`, mapped to `Ok(None)`; the queue pops the next deck, or the session ends on `Done` |
| `cards_info` for a cloze type-in card | any error | **swallowed** by the `.ok()` in `enter_front`'s closure; `build_type_answer` marks the card `unsupported` and it degrades to a plain reveal — see [Type-in-the-answer](/flows/type-answer) |
| `media::load_image` | missing or undecodable file | **swallowed** by the `if let Ok(img)`; the card draws with no picture — see [Image render](/flows/image-render) |
| `guiPlayAudio` | any error | **swallowed** by the `let _ =` in `handle_review`; the card is silent |
| `guiShowAnswer` | any error | `Err` out of `reveal` → `handle_review` → `handle` → `Screen::Error`; the front stays rendered until the redraw replaces it |
| `gui_deck_browser` on the way out | any error | **swallowed** by the `let _ =` in `leave_card`; Anki's own window stays on the card, tanki does not care |

## Edge cases

- **`All due` versus one deck.** `All due` queues `tree.root_paths()` —
  every *retained* top-level deck, so a root pruned for having nothing
  due is never visited. A deck row queues exactly one path.
- **A parent deck.** `guiDeckReview` recurses into subdecks itself, so
  one qualified path covers the whole subtree and the queue stays one
  entry long. The consequence shows up on screen: the entry snapshot
  belongs to the *subtree*, while `header_line`'s breadcrumb is
  `card.deck_name` — the card's own deck, usually a leaf below the one
  that was picked. Counts and breadcrumb disagreeing is correct here.
- **A queued deck that yields no card.** A deck whose due cards are all
  suppressed by Anki's daily limits enters review fine and then reports
  no current card. `wait_for_current_card` spends its whole 500 ms
  budget in 25 ms `std::thread::sleep` steps before giving up, and the
  draw loop is blocked for all of it — see the
  [blocking model](/architecture/overview#blocking-model). Skipping
  four capped roots on an `All due` costs two seconds of frozen UI.
- **Every queued deck empty.** The `while let` drains and
  `done_screen()` reports `reviewed: 0` — `space` on the
  picker can land straight on `Screen::Done` without ever drawing a
  card.
- **`esc` mid-session.** `Action::Back` → `return_to_picker` →
  `leave_card`, which drops `image`, resets `scroll`, **clears `deck_queue`** and best-effort returns Anki's own
  window to the deck browser. Counts are refetched, so the tree is
  rebuilt, and `saved_picker` is then consumed to re-expand the same
  paths and re-select the same index, clamped to the new
  `visible_rows().len()`. `reviewed`, `grades` and `started` are *not*
  reset — the next `space` resets them.
- **The entry snapshot does not tick down.** `queue_new`,
  `queue_learn` and `queue_review` are written once and read on every
  redraw. Ten cards into a session the header's `new`/`lrn`/`due` counts
  still show the split the session started from; only the progress on the
  outline moves.
- **A terminal under 16 rows.** `draw_review` switches to the compact
  layout below `COMPACT_ROWS`, dropping the outline, the gaps and
  the row of buttons and merging the header, the progress, the state
  word and the card type into one `compact_line`. The queue split is what
  that row cannot also hold, so `queue_new`/`queue_learn`/`queue_review`
  stop being drawn while `reviewed`/`session_total` survives — see
  [Review screen](/walkthrough/ui/review).

## Source anchors

In call order, all in `src/app/state/` unless noted:

1. `App::handle` (`state/mod.rs`) — global `Action::Quit`, then
   dispatch on `screen`
2. `handle_picker` (`state/picker.rs`) — the `Action::Reveal` arm:
   `saved_picker`, `row_at`, the `roots()` sums, `session_total` /
   `queue_*`, and the `queue.reverse()` that follows the borrow
3. `DeckTree::root_paths` in `src/app/deck_tree.rs`
4. `advance_deck_or_finish` (`state/picker.rs`) — the
   `while let Some(deck) = self.deck_queue.pop()` walk
5. `AnkiClient::gui_deck_review`, `wait_for_current_card` and
   `gui_current_card` in `src/anki/client.rs`; `poll_current_card` is
   the extracted, testable retry loop
6. `enter_front` (`state/review.rs`) — `build_type_answer`
   (`state/typing.rs`), `render_side`, image protocol
7. `reveal` (`state/review.rs`) — `gui_show_answer`, the back render,
   `Side::Back`
8. `grade_advance` (`state/review.rs`) and `done_screen`
   (`state/mod.rs`)
9. `leave_card` (`state/review.rs`) and `return_to_picker`
   (`state/picker.rs`) — the two ways out
10. `draw_review` in `src/ui/review/mod.rs`; `header_line`,
    `progress_edge` and `compact_line` in
    `src/ui/review/rows.rs`
