# tanki — review UI redesign (design)

**Date:** 2026-08-31
**Status:** Approved design, ready for implementation planning
**Wireframe:** `2026-08-31-review-ui-redesign-wireframe.html` (10 frames, 80 columns, generated so every frame is column-exact)
**Builds on:** `2026-07-21-tanki-review-tui-design.md` (review loop),
`2026-08-31-deck-tree-cloze-typing-card-styles-design.md` (deck tree, class map)

## Summary

The review screen is restyled and re-laid-out, not rebuilt. One rule decides
every choice: **colour is reserved for meaning; chrome is always grey.** Borders,
rules and the progress track never take an accent, so every coloured cell on
screen is a fact about the card, the queue, or your answer.

Five concrete changes:

1. **Status header** — dim breadcrumb with the current deck bright, Anki's three
   queue counts in Anki's three colours, replacing the reverse-video bar.
2. **Progress hairline** — green over grey, reviewed against the deck total at
   entry, with `n/total` and elapsed time.
3. **State is blue vs green, twice** — the card's box title flips
   `question` → `answer` and the rail down its left edge takes the same colour.
4. **One box, not three** — only the card is bordered; the input strip, the diff,
   the grade row and the hint row are bare, separated by a single hairline.
5. **Grades in Anki's four colours on one row** — underlined key, coloured
   label, dim interval, drawn from `buttons.len()`.

The back of a card additionally keeps the question as one dim ellipsized line
above a rule, because today reveal throws it away.

## Observed state (verified)

| Claim | Evidence |
|---|---|
| Header is reverse-video, `::`-joined | `src/ui/draw.rs:187-196` renders `header_line` with `Style::default().reversed()` |
| Card body box has an empty title | `src/ui/draw.rs:225` — `.block(bordered(""))` |
| `type-answer` box is 4 rows for 1–2 lines of content | `src/ui/draw.rs:160-166` — `Constraint::Length(4)`; front draws one line |
| Grade buttons are one unstyled span run | `src/ui/draw.rs:261-265` — `Span::raw(format!(" [{}] {label} {interval} "))`, no `Style` |
| Fixed chrome is 8 rows | `src/ui/draw.rs:160-173` — 1 header + three `Borders::ALL` boxes (2 rows each), plus the always-blank second row of the type strip |
| Done screen is one sentence | `src/ui/draw.rs:93-98` |
| Error screen dumps the raw error string | `src/ui/draw.rs:99-104` — `Paragraph::new(message.clone())` in a box titled `Error`, no retry key |
| Picker shows one total per deck | `src/ui/draw.rs:125-130` — `"{marker} {leaf}  ({due} due)"` |
| Picker selection relies on `▶` + reverse-video | `src/ui/draw.rs:139-140`; the comment there records reverse-video rendering invisibly next to kitty graphics |
| Queue split is already fetched | `src/anki/types.rs:39-45` — `DeckStat { new_count, learn_count, review_count }`; `total()` at `:48-50` |
| Card type is already fetched | `src/anki/types.rs:20-26` — `buttons`, `next_reviews`, `model_name` on `CurrentCard` |
| A live clock and bar are free | `src/run.rs:80-81` — the loop redraws every iteration and `event::poll` already has a 200 ms timeout |
| Image split is reusable as-is | `src/ui/draw.rs:13-19` `image_area_and_body`, called at `:201-206` |

## Key decisions

| Decision | Choice | Rationale |
|---|---|---|
| Colour scope | Content, queue, grades, typing, state. Never chrome. | The first draft coloured chrome (filled state pills, four bordered coloured buttons, reverse header). Chrome never changes, so its colour is constant noise that competes with the card. |
| State cue | Box title word + matching left rail, blue front / green back | Two redundant cues, no filled background. Filled/reverse cells are the one thing known to render badly beside kitty graphics (`draw.rs:132-134`). |
| Grade layout | Single row, one line, coloured | Same information as four bordered buttons in 1 row instead of 3; on 80×24 those two rows belong to the card. Boxed variant is kept in the wireframe as a height-driven option. |
| Progress denominator | Deck total at session entry | Already in hand from `DeckStat`; recounting per card would need a `getDeckStats` round-trip on every grade. Accepted cost: daily limits can end the session before the bar fills. |
| Question recap on the back | One dim line, ellipsized, above a rule | Long cloze answers are unreadable without the prompt. One line keeps it cheap; the full front text stays scrollable. |
| Chrome budget | Only the card is boxed | Reclaims 4 rows; makes the card the single object on screen. |
| Theme changes | Additive, compiled defaults | Existing styles keep their values, so the class map and its tests are untouched. New: `state_front`, `state_back`, `grades[4]`, `queue_new`, `queue_learn`, `queue_review`. `[styles."<class>"]` feeds `ClassMap` (card HTML classes) only, so these are **not** user-overridable — same as today's `type_good`/`dim`. A `[ui]` table is out of scope. |
| Accent for queue/grades | Anki's own blue / red / green and red / orange / green / blue | Transfers directly from desktop muscle memory; inventing a palette would cost recognition for nothing. |

## Layout

`draw_review` splits vertically. Rows, top to bottom:

| Row | Height | Front (type-in) | Front (basic) | Back |
|---|---|---|---|---|
| status | 1 | breadcrumb · queue counts | same | same |
| progress | 1 | hairline · `n/total` · clock | same | same |
| gap | 1 | — | — | — |
| card | `Min(3)` | `question` + blue rail | same | `answer` + green rail, recap + rule |
| gap | 1 | — | — | — |
| strip | 1 | input `❯` + cursor | *absent* | `you` / `ans` diff |
| rule | 1 | hairline | hairline | hairline |
| keys | 1 | global keymap | global keymap | four grades |

Fixed chrome: **7 rows** on a type-in card, 6 on a basic front, against 8 today.

**Compact mode.** Below 26 rows the card box dissolves; the state word, deck,
chip, progress and grades survive inline on 7 rows total. Selected from
`area.height` in `draw_review`, the same way the footer already decides how many
grade buttons to draw.

**Image pane.** `image_area_and_body` is unchanged. The image gains a grey frame
titled with protocol and pixel size, so a half-block fallback is legibly a
fallback.

## Other screens

**Deck picker.** Three right-aligned count columns (`new` / `lrn` / `due`) in
Anki's colours replace the single `(N due)`; zero columns go dim and a finished
subtree is marked `✓`. Selection becomes a green rail plus a bright row,
replacing both the `▶` marker and the reverse-video. The keymap moves from the
border title to a hint row below the box.

**Session complete.** Per-grade bars in the grade colours with counts and
percentages, plus elapsed and average per card. Counters are tallied locally as
grades are pressed — no extra calls.

**Not connected.** Red title, one sentence naming the URL, the fix underneath,
and `r` to retry rather than only `q` to quit.

## New state

`App` gains, all plain fields:

- `session_total: u32` — the selected deck's `DeckStat::total()`, captured on entry.
- `started: Instant` — session clock; `elapsed` formatted `m:ss`.
- `grades: [u32; 4]` — tallies for the done screen.

No new AnkiConnect calls, no new struct fields on `CurrentCard` or `CardInfo`.

## Testing

Existing `draw.rs` tests cover pure layout helpers (`image_area_and_body`,
`header_line`, `expand_rules`); the new work extends that pattern rather than
snapshotting frames:

- `status_line` — breadcrumb truncates from the left, keeps the deepest segment,
  never exceeds width (replaces `header_line`'s test, same property).
- `progress_cells` — filled cells for `0/n`, `n/n`, and a rounding case; never
  exceeds the track.
- `grade_row` — renders exactly `buttons.len()` entries, fits 80 columns with
  four buttons and the longest realistic intervals.
- `layout_rows` — the constraint list for each of the three shapes, and that the
  compact list is chosen below the height threshold.
- `elapsed` — `m:ss` formatting across the minute boundary.
- `session_total` is captured on entry and survives `esc` back to the picker.

No test asserts a colour value; colours are config-overridable defaults.

## Non-goals

- No card telemetry sidebar (interval / ease / reps). It needs a `cardsInfo`
  round-trip per card, which today only cloze type-in cards pay.
- No animation, transitions, or grade sparkline.
- No change to the HTML renderer, the class map, or `media/`.
- No auto-grading from the typing diff.

## Open decisions

1. **Progress denominator** — deck total at entry (chosen above) can stall short
   of full under daily limits. Alternative: recount the remaining queue each
   card, at one round-trip per grade.
2. **Grade row vs grade buttons** — single row is the default; make the boxed
   3-row variant appear on tall windows, or drop it entirely?
