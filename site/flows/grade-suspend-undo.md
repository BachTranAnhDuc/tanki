# Flow: grade / suspend / undo

The three keypresses that move a review session forward or back: `1`-`4`
(and space/enter on the answer side) grade, `s` suspends, `u` undoes.
Each starts in `Screen::Review` and ends either on the front of another
card or on `Screen::Done` — and each touches a different subset of the
session counters, which is the part the diagram cannot show.

## Preconditions

- `App::screen` is `Screen::Review { card, side, front, back, type_answer }`
  — reached from the picker or from a previous card, see
  [Review session](/flows/review-session).
- `side` may be `Front` or `Back` for `s` and `u`: their guards are
  `if let Screen::Review { card, .. }` and match either side. `grade`
  is different — it reads `card.buttons.len()` out of a
  `Screen::Review { side: Side::Back, .. }` match and returns without
  doing anything on the front, so a `3` typed at the question is a
  no-op and the reveal has to happen first.
- `card: CurrentCard` is in hand, carrying `card_id` (what `suspend`
  needs) and `buttons` (what bounds a valid ease). See
  [Types across the boundary](/architecture/app-state#types-across-the-boundary).
- `App::deck_queue` holds the decks not yet reviewed, reversed at
  session entry so it can be popped from the back. For a single
  selected deck that is one qualified path — `guiDeckReview` recurses
  into subdecks itself; for the synthetic `All due` row it is every
  visible root.
- `is_typing()` is false, otherwise `run::event_loop` routes the key to
  `type_key` instead and every printable character is literal text —
  see [Type answer](/flows/type-answer).

## Sequence

```mermaid
sequenceDiagram
    participant U as User
    participant A as App
    participant AC as AnkiConnect
    participant R as render + media

    alt grade — 1-4, or space/enter on the Back
        U->>A: Action#58;#58;Grade(ease)
        Note over A: guarded on Side#58;#58;Back and on<br/>ease fitting card.buttons.len()
        A->>AC: guiAnswerCard(ease)
        A->>A: grades[ease-1] += 1, last_ease = Some(ease)
    else suspend — s, either side
        U->>A: Action#58;#58;Suspend
        A->>AC: suspend([card.card_id])
        A->>A: last_ease = None<br/>(no guiAnswerCard, no grades change)
    else undo — u, either side
        U->>A: Action#58;#58;Undo
        A->>AC: guiUndo
        A->>A: if last_ease.take() is Some#58;<br/>grades[ease-1] -= 1, reviewed -= 1
        A->>AC: guiCurrentCard (single call, not polled)
        AC-->>A: the card Anki put back, or none
    end

    opt grade and suspend only
        A->>A: reviewed += 1 (grade_advance)
        A->>AC: guiCurrentCard (polled by wait_for_current_card)
        alt Anki has another card
            AC-->>A: CurrentCard
        else this deck is done
            loop until a deck yields a card
                A->>AC: guiDeckReview(deck_queue.pop())
                A->>AC: guiCurrentCard (polled)
            end
        end
    end

    alt a card came back
        A->>R: render_side(card.question), load_image(first image)
        R-->>A: RenderedSide + StatefulProtocol
        Note over A: enter_front#58; scroll = 0, audio restarted,<br/>Screen#58;#58;Review { side#58; Front, back#58; None }
    else deck_queue exhausted
        Note over A: audio.stop(), Screen#58;#58;Done { reviewed, elapsed, grades }
    end
```

## Step by step

Every mutation below is a write in `src/app/state/`, in the order the
code performs it. `—` means "none".

| Step | Trigger | AnkiConnect call | App mutation | Drawn |
|---|---|---|---|---|
| G1. resolve the ease | `1`/`2`/`3`/`4` → `Action::Grade(ease)`; space/enter on `Side::Back` → `handle_review` computes Good from the card's button count (`n - 1` when `n >= 3`, else `n.max(1)`) and calls `grade` with it | — | — | unchanged |
| G2. validate | `grade` matches `Screen::Review { side: Side::Back, card, .. }` for `buttons_len`, then compares `ease as usize > buttons_len` | — | — | unchanged. A front-side grade or an out-of-range ease returns `Ok(())` here: no call, no tally, no advance |
| G3. answer | `grade` | `guiAnswerCard(ease)` — propagates on failure | — (nothing is tallied before the call returns) | unchanged |
| G4. tally | `grade`, inside one `self.grades.get_mut(ease - 1)` guard | — | `grades[ease - 1] += 1`, then `last_ease = Some(ease)` — remembered inside the same guard that booked the count, so `u` can only take back a grade that was actually tallied | unchanged |
| S1. suspend | `s` → `Action::Suspend`, guarded on `Screen::Review { card, .. }` (either side) | `suspend([card.card_id])` — **swallowed**: the arm is `if self.client.suspend(&[id]).is_ok()` | — | unchanged if the call failed: same card, same side |
| S2. clear the undo anchor | `Action::Suspend`, on success | — | `last_ease = None`. No `guiAnswerCard`, and `grades` is not touched — a suspend books no grade | unchanged |
| A1. count the card | `grade_advance`, reached from both G4 and S2 | — | `reviewed += 1` — **including after a suspend**. `reviewed` counts cards left behind, not answers given, which is why `Done`'s four grade shares (each `grades[i]` over `reviewed`) can total under 100% | unchanged |
| A2. next card in this deck | `grade_advance` | `guiCurrentCard`, polled by `wait_for_current_card` — Anki fetches the next card asynchronously after an answer, so the load window must not be mistaken for a finished deck | — | unchanged during the poll; the loop keeps repainting the old side |
| A3a. another card | `wait_for_current_card` returned `Some(card)` | possibly `cardsInfo([card_id])` — only for a `[[type:cloze:Field]]` question, and its failure degrades that one card | `enter_front`: `audio.stop()`, `scroll = 0`, `type_answer` from `build_type_answer`, `image = None` and `image_label = None`, then both set together if `load_image` succeeded, then `screen = Screen::Review { card, side: Front, front, back: None, type_answer }`. `autoplay` restarts audio from the new front | the front of the next card, unscrolled, with a fresh image pane or none — see [Image render](/flows/image-render) |
| A3b. this deck is done | `wait_for_current_card` returned `Ok(None)` → `advance_deck_or_finish` | `guiDeckReview(deck)` then a polled `guiCurrentCard`, **once per deck**, in a `while let Some(deck) = self.deck_queue.pop()` loop until one yields a card | `deck_queue` shrinks by one per iteration; the first deck that yields hands its card to `enter_front` exactly as A3a | the front of the first card of the next non-empty deck |
| A3c. nothing left | the `while let` drained `deck_queue` | — | `audio.stop()`, then `screen = self.done_screen()` — `Screen::Done { reviewed, elapsed: elapsed(), grades }`, a copy taken here and never recomputed | the session summary: card count, `m:ss`, four grade bars |
| U1. undo | `u` → `Action::Undo` (either side) | `guiUndo` — **swallowed**: the arm is `if self.client.gui_undo().is_ok()`, because AnkiConnect errors when there is nothing to undo | — | unchanged if the call failed: the same card, same side, no counter moved |
| U2. roll back the tally | `Action::Undo`, on success, inside `if let Some(ease) = self.last_ease.take()` | — | `grades[ease - 1] = saturating_sub(1)`, then `reviewed = saturating_sub(1)`, and `take()` has already left `last_ease` as `None`. When `last_ease` was already `None` the whole block is skipped and **neither counter moves** | unchanged |
| U3. refetch | `Action::Undo`, still on success | `guiCurrentCard` — a single call, not `wait_for_current_card`, and it **propagates** on failure | if `Some(card)`: `enter_front(card)`, i.e. the same reset as A3a — `scroll = 0`, audio and image rebuilt, `side` back to `Front`, `back` back to `None`. If `Ok(None)`: nothing at all, `screen` is left as it was | the front of the card Anki put back, unscrolled and unrevealed — even if the reviewer was looking at an answer a moment ago |

## Error branches

| Step | Failure | Lands |
|---|---|---|
| G3 `guiAnswerCard` | HTTP failure, or Anki not in review | `Err` out of `App::handle` → `Screen::Error` via the [error funnel](/architecture/overview#error-funnel). The tally is untouched, because G4 is after the call |
| A2 / A3b `wait_for_current_card` | HTTP failure (a genuinely empty deck is `Ok(None)`, not an error) | same funnel → `Screen::Error`, with `reviewed` already incremented and `deck_queue` half-walked |
| A3b `guiDeckReview` | HTTP failure, or the deck no longer exists | same funnel → `Screen::Error` |
| A3a `cardsInfo` (cloze type-in only) | any failure | **swallowed** — `.ok().and_then(…)` yields `None`, `TypeAnswerState::unsupported` becomes `Some("cloze ordinal unavailable")`, and this one card degrades to a plain reveal. Review continues |
| A3a `load_image` | missing or undecodable file | **swallowed** — `if let Ok(img)` skips the assignment, `image` and `image_label` both stay `None`, and the card text takes the full width. Review continues |
| A3a audio playback | anything | **swallowed** by `AudioPlayer::play_all`, which is best-effort. Review continues silently — see [Media](/architecture/media) |
| S1 `suspend` | any failure | **swallowed, review continues** — `.is_ok()` is false, so `last_ease` is not cleared and `grade_advance` is never reached. The card stays on screen exactly as it was |
| U1 `guiUndo` | AnkiConnect's "nothing to undo", or HTTP failure | **swallowed, review continues** — the whole success block is skipped. Pinned by `undo_error_stays_in_review` |
| U3 `guiCurrentCard` | HTTP failure (the client already maps "Gui review is not currently active." to `Ok(None)`) | `Err` out of `App::handle` → `Screen::Error`. Note U2 has already run, so the counters were rolled back for a card that never came back |

From either error screen, `esc` returns to the picker restoring the
saved tree shape while leaving the counters running, and `r` ends the
session — counters, clock and saved shape all reset. See
[esc and r](/architecture/app-state#invariants).

## Edge cases

- **`deck_queue` exhausted.** `advance_deck_or_finish` stops the audio
  before building `done_screen()`, so a clip from the last card cannot
  play on over the summary.
- **A deck in the queue that yields no card.** A daily-limit-capped
  deck (or one whose due cards are all suspended) makes
  `wait_for_current_card` return `Ok(None)` after its full poll budget.
  `advance_deck_or_finish` treats that as "this deck is finished", not
  "the session is finished", and pops the next deck — an `All due`
  session across five capped decks pays five `guiDeckReview` calls and
  five poll budgets before it reaches `Screen::Done`.
- **Single deck versus `All due`.** With one selected deck the loop
  runs at most once, because `guiDeckReview` already recursed into that
  deck's subtree. `All due` queues every visible root, and the reversal
  at session entry means they are reviewed in the picker's display
  order.
- **A second `u` in a row.** The first `u` consumed `last_ease` with
  `take()`, so the second finds `None` and moves neither counter — but
  `guiUndo` itself may still succeed against Anki's own history and put
  another card in front of the reviewer. Same for a `u` pressed on the
  very first card of a session: the undo may land in Anki, and tanki
  correctly declines to decrement a tally it never incremented.
- **Undo after a suspend.** The suspend set `last_ease = None`, so the
  `u` that takes it back in Anki leaves `grades` alone — the previous
  card's answer stays on the tally, because Anki never un-answered it.
  The `reviewed` decrement lives inside the same guard, so it is
  skipped too: an undone suspend leaves the card counted. Pinned by
  `undo_after_a_suspend_leaves_the_earlier_grade_on_the_tally`.
- **Grading on the front.** Ignored. `grade`'s match requires
  `side: Side::Back`, so no `guiAnswerCard` is sent and nothing is
  tallied. Space/enter on the front reveals instead of grading — the
  same `Action::Reveal` grades Good only once the answer is showing.
- **An ease the card does not have.** `grade` compares `ease` against
  `card.buttons.len()` and returns early if it is larger, so pressing
  `4` on a three-button card answers nothing rather than answering with
  a button that does not exist. Pinned by
  `grade_beyond_button_count_is_ignored`.
- **Suspending an unrevealed card.** Allowed: the guard matches either
  side, and the advance is identical to a grade's. `reviewed` still
  goes up.
- **`reviewed` overtaking `session_total`.** The queue snapshot is
  taken once at session entry and never ticks down, so a long session
  (or an `All due` row whose total reads `0`, meaning unknown) can show
  more cards reviewed than the entry total promised. The progress
  gauge clamps rather than overflowing; see
  [Invariants](/architecture/app-state#invariants).

## Source anchors

In call order, all in `src/app/state/` unless noted:

1. `App::handle` (`state/mod.rs`) — intercepts `Action::Quit`, then
   dispatches on the current `Screen`.
2. `App::handle_review` (`state/review.rs`) — the `Action::Grade`,
   `Action::Reveal` (Good-on-back), `Action::Suspend` and
   `Action::Undo` arms.
3. `App::grade` (`state/review.rs`) — the `Side::Back` and
   `buttons_len` guards, `gui_answer_card`, `grades`, `last_ease`.
4. `App::grade_advance` (`state/review.rs`) — `reviewed`, then
   `wait_for_current_card`.
5. `App::advance_deck_or_finish` (`state/picker.rs`) — the
   `deck_queue` pop loop over `gui_deck_review` +
   `wait_for_current_card`.
6. `App::enter_front` (`state/review.rs`) — `audio.stop`, `scroll`,
   `build_type_answer` (`state/typing.rs`), `render_side`,
   `load_image`, the new `Screen::Review`.
7. `App::done_screen` and `App::elapsed` / `format_elapsed`
   (`state/mod.rs`) — the terminal screen's frozen summary.
8. `AnkiClient::gui_answer_card`, `suspend`, `gui_undo`,
   `gui_current_card`, `wait_for_current_card`, `gui_deck_review` in
   `src/anki/client.rs` — see [Anki client](/architecture/anki-client).
9. `run::event_loop` in `src/run.rs` — the `Err` → `Screen::Error`
   funnel these handlers rely on.

Behaviour pinned by tests in the `#[cfg(test)]` module of
`src/app/state/review.rs`: `reveal_then_grade_advances_and_counts`,
`grading_tallies_by_ease_and_counts_reviewed`,
`grading_last_card_goes_to_done`, `space_on_back_grades_good`,
`space_on_back_grades_good_three_button`,
`grade_beyond_button_count_is_ignored`, `undo_error_stays_in_review`,
`undo_rolls_back_the_grade_it_took_back`,
`undo_without_a_grade_of_ours_changes_no_counter`,
`undo_after_a_suspend_leaves_the_earlier_grade_on_the_tally`.
