# Flow: a review session

From picking a deck to a card being graded — every AnkiConnect call
in order.

```mermaid
sequenceDiagram
    participant U as User
    participant A as App
    participant AC as AnkiConnect
    participant R as render::html

    U->>A: space on a deck row (Picker)
    A->>AC: deckNamesAndIds + getDeckStats
    Note over A: session_total / queue_new / queue_learn /<br/>queue_review snapshot taken here
    A->>AC: guiDeckReview(name)
    A->>AC: guiCurrentCard (polled via wait_for_current_card)
    AC-->>A: CurrentCard
    A->>R: render_side(card.question)
    R-->>A: RenderedSide (front)
    Note over A: Screen::Review { side: Front, front, back: None, … }

    U->>A: reveal (space/enter)
    A->>AC: guiShowAnswer
    A->>R: render_side(card.answer)
    R-->>A: RenderedSide (back)
    Note over A: side: Back

    U->>A: grade (1-4)
    A->>AC: guiAnswerCard(ease)
    A->>A: grades[ease-1] += 1, last_ease = Some(ease), reviewed += 1
    A->>AC: guiCurrentCard (next card, or none)
    alt another card
        A->>R: render_side(next card)
        Note over A: back to Front, next card
    else queue exhausted
        Note over A: Screen::Done { reviewed, elapsed, grades }
    end
```

`s` (suspend) takes the same "advance to next card" branch as grading,
via `AnkiClient::suspend`, but skips `guiAnswerCard` and the
`grades`/`last_ease` bookkeeping entirely — a suspended card is not
counted as answered, which is why the summary's grade percentages can
add up to less than 100% after one. `u` (undo) calls `guiUndo` and, if
`last_ease` is `Some`, decrements that ease's tally and clears
`last_ease` — a second `u` in a row has nothing left of ours to roll
back.
