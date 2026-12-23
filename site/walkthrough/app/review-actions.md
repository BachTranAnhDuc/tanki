# `src/app/state/review.rs`

The review-in-progress half of `App<C>`: loading a card's front,
revealing its back, grading, and driving type-in-the-answer input.
A child module of `src/app/state/`, alongside
[`state/mod.rs`](/walkthrough/app/state), which covers `App`'s data
model, dispatch, and the picker/navigation methods. The two pages exist
because these are two files: `state/mod.rs` declares the types and the
dispatcher, `state/review.rs` adds the `impl App<C>` block for
`Screen::Review`.

The type-in-the-answer methods described further down —
`App::is_typing`, `App::type_key` and the free function
`build_type_answer` — are one module over, in
`src/app/state/typing.rs`. They are documented here because they are
the same flow: `enter_front` builds the state, `type_key` fills it in,
and `reveal` compares it.

## Public surface

Only two of the methods this page covers leave the `app` module.
`is_typing` and `type_key` are `pub fn` on `App<C>` because
[`src/ui/`](/walkthrough/ui/index) needs `is_typing` to decide how to
draw the front and [`run.rs`](/walkthrough/run) needs `type_key` to
route raw keys while typing. Everything else is `pub(super)`, i.e.
visible inside `app::state` and nowhere else — which is exactly what
lets `state/mod.rs`'s `handle` dispatch into `handle_review` while
`App`'s fields stay private to the `state` module.

| Item | Purpose |
|---|---|
| `pub fn App::is_typing(&self) -> bool` | true while the reviewer should be typing an answer (front side, supported type-answer card) |
| `pub fn App::type_key(&mut self, key: crossterm::event::KeyEvent) -> Result<()>` | routes a raw key while typing: literal chars, backspace, enter reveals, arrows and page keys scroll, tab opens the hint, ctrl-r replays, ctrl-s suspends, esc leaves |

In `src/app/state/review.rs`, all `pub(super)`:
`fn App::enter_front(&mut self, card: CurrentCard)`,
`fn App::handle_review(&mut self, action: Action) -> Result<()>`,
`fn App::reveal(&mut self) -> Result<()>`,
`fn App::grade(&mut self, ease: u8) -> Result<()>`,
`fn App::grade_advance(&mut self) -> Result<()>` — plus
`fn App::leave_card(&mut self)`, which lives here but is described
with the navigation methods on
[App state](/walkthrough/app/state).
In `src/app/state/typing.rs`, alongside the two `pub` methods above:
the `pub(super)` free function `fn build_type_answer(card:
&CurrentCard, ord: impl FnOnce() -> Option<u32>) ->
Option<TypeAnswerState>`.

## Internal walkthrough

`enter_front` is called every time a new card needs to be shown — from
`advance_deck_or_finish`, `grade_advance`, and the undo path in
`handle_review`. It calls `build_type_answer` to detect a `[[type:Field]]` token,
renders the front with the private `render` (which puts a mark in place of that token and calls
`render_side`), and — if a `Picker` (the image
protocol picker, not the deck picker) and a front image both exist —
loads and resizes the image into `self.image`.

`recolour_card` renders the sides of the card on screen again with the same
`render`, from the HTML the card already holds. `App::refresh_theme` calls it
after a theme switch; everything but the text's colours stays as it was.

`toggle_hint` opens the hint on the front or shuts it again: it flips
`hint_open` and renders the front once more. It does nothing on the back or on a
front whose `RenderedSide::hints` is empty, and Anki is not told, so a hint
cannot change a grade. `scroll_by` moves the card for the arrows and the page keys
and clears `follow_input`; it stops at the top, and the drawing stops it at the end.

`handle_review` is `handle_picker`'s counterpart for `Screen::Review`,
dispatching on `Action`. A few branches carry real history:

- `Action::Replay` (`r`) calls `gui_play_audio`, so Anki replays the
  side it is on, which is always tanki's side too. A failure is ignored:
  a silent card must not end the session. `Action::Reveal` (space/enter) is the one
  with the most commentary: a leading comment marks it "Fix A" — the
  spec's keybinding table says space/enter reveals the front, then
  grades Good once already on the back, but without the extra branch
  `reveal()` would silently no-op on `Side::Back`. On the back, it
  computes which button number is "Good" from `card.buttons.len()`,
  because Anki's ease numbering shifts with button count (second-to-last
  on a 3+ button card, since there's no "Hard" slot to skip on a
  2-button card, and button 1 on a degenerate 1-button card).
- `Action::Suspend` ("Fix E") tolerates a failed `suspend()` call the
  same way undo does — an error there must not become a terminal
  `Screen::Error` — but still advances on success, and clears
  `last_ease` since a suspend books no grade for `u` to take back.
- `Action::Undo` ("Fix E" again) similarly swallows a `guiUndo` failure
  (AnkiConnect errors when there's nothing to undo) rather than
  propagating it; only on success does it roll `last_ease` back out of
  the `grades` tally and re-fetch the current card via `enter_front`.
- `Action::Quit` is `unreachable!()` here on purpose — `handle()`
  already intercepts it globally before any screen-specific dispatch —
  and the comment says as much, so the match stays exhaustive against
  future `Action` variants without silently doing the wrong thing if
  quit handling is ever refactored.

`reveal()` only acts when the current side is `Front`. It calls
`gui_show_answer()` on the real client, then renders the back from the
`answer` HTML the card already carried on entry — the comment is
explicit about *why* it doesn't re-query `gui_current_card()` here:
that call would hand back the *next* queued card once one exists, not
the one currently on screen. For a type-answer card, this is also
where the diff against what the reviewer typed gets computed (see
excerpt below), and `render` puts a mark in place of the `[[type:…]]` token
in the answer's HTML so it never renders raw. It also handles back-side images
and resets `scroll` to 0 so a scrolled
front never carries its offset onto the answer ("Fix H").

`grade(ease)` first re-derives `buttons_len` from the card in scope —
"Fix D" — because `card.buttons` reflects how many grade buttons *this
specific* card actually has (not always 4), and an out-of-range ease is
silently ignored rather than sent to a button that doesn't exist. On a
valid ease it calls `gui_answer_card`, increments the matching
`grades` slot, records `last_ease` (inside the same guard that booked
the count, so undo can only ever roll back a grade that was actually
tallied), and calls `grade_advance`.

`grade_advance` increments `reviewed`, then waits for the next card
rather than immediately treating an empty response as "deck finished"
— Anki fetches the next card asynchronously after grading too, so a
missing card here still needs `wait_for_current_card`'s poll before
falling through to `advance_deck_or_finish`.

`is_typing` is a `matches!` one-liner: true only on `Side::Front` with
a `Some(ta)` type-answer state whose `unsupported` is `None`. `type_key`
is the input router used while `is_typing()` is true: printable
characters append to `ta.input`, backspace pops, `Enter` calls
`reveal()`, up/down and the page keys scroll, `Tab` opens the hint, and `Esc`
returns to the picker. A key held with ctrl or alt is never text: ctrl-r and
ctrl-s replay and suspend, the rest are ignored. Typing and
backspace set `follow_input`, which has `draw_review` keep the input in
view on a long card; scrolling clears it. The reason
space is a literal keystroke instead of triggering reveal (as it does
outside typing mode) is structural, not a special case: `type_key` only
recognizes keys that are not characters as control keys —
every plain `KeyCode::Char`, space included, falls into the same
`Char(c) => ta.input.push(c)` arm, because a reviewer typing an answer
that happens to contain a space must be able to type it.

`build_type_answer` is the free function `enter_front` calls to detect
and construct type-answer state. It looks for a `[[type:Field]]` token
in the card's `question` HTML via `typeans::parse_type_field`; if none
is found, the card is a normal reveal card and it returns `None`. If found, it looks up the named field on the card;
missing it degrades straight to `unsupported`. The interesting branch is
cloze: **the ordinal is resolved lazily**, via the `ord: impl FnOnce()
-> Option<u32>` closure parameter, and only when the field is actually
a <code v-pre>{{type:cloze:Field}}</code> token — a non-cloze type field never touches
`ord` at all. `enter_front`'s call site plugs in a closure that calls
`self.client.cards_info(&[card.card_id])`, which is a real AnkiConnect
round-trip; deferring it behind a closure means every non-cloze card —
the common case — pays nothing for it. `ord() == None` (the round-trip
failed, e.g. `fail_cards_info` in tests) degrades just *that one card*
to `unsupported` rather than failing the whole session; `Some(ord)`
with no matching <code v-pre>{{cN::…}}</code> deletion in the field does the same.

## Key excerpts

The lazy-ordinal cloze branch inside `build_type_answer` is the crux of
"why does resolving a cloze card cost more than a literal-field one":

```rust
let state = if tf.cloze {
    match ord() {
        None => unsupported("cloze ordinal unavailable".into()),
        Some(ord) => match typeans::cloze_expected(&fv.value, ord) {
            Some(expected) => supported(expected),
            None => unsupported(format!("no c{} deletion in '{}'", ord + 1, tf.name)),
        },
    }
} else {
    supported(typeans::expected_answer(&fv.value))
};
```

`reveal()`'s diff computation only fires for a *supported* type-answer
card, guarded by `ta.unsupported.is_none()` so an unsupported card's
comparison stays `None` and the UI shows the fallback note instead of a
diff:

```rust
if let Screen::Review {
    type_answer: Some(ta),
    ..
} = &mut self.screen
{
    if ta.unsupported.is_none() {
        ta.comparison = Some(typeans::compare(&ta.input, &ta.expected, opts));
    }
}
```

`grade`'s button-count guard rejects an ease that doesn't exist on this
card's actual button set before it ever reaches AnkiConnect:

```rust
if (ease as usize) > buttons_len {
    return Ok(());
}
self.client.gui_answer_card(ease)?;
```

## Callers / callees

`enter_front` is called from `advance_deck_or_finish` in
`src/app/state/picker.rs` (see
[App state](/walkthrough/app/state)), from `grade_advance` on this
page, and from the undo branch of `handle_review`. `handle_review` is
dispatched from `handle()` in `src/app/state/mod.rs`, also on the
[App state](/walkthrough/app/state) page. These methods call into
[`render::typeans`](/walkthrough/render/typeans) for
`parse_type_field`/`compare`/`cloze_expected`/`expected_answer`, into
[`render::render_side`](/walkthrough/render/html) for both card faces,
and into [`media::load_image`](/walkthrough/media/images) for the
picture.

## Tests

`src/app/state/review.rs` and `src/app/state/typing.rs` each carry
their own `#[cfg(test)]` module, and both draw their fixtures from
[app/fake.rs](/walkthrough/app/fake). Between them they pin:
revealing resets scroll and advances/tallies grades on
grade (`reveal_resets_scroll`, `reveal_then_grade_advances_and_counts`,
`grading_last_card_goes_to_done`); space on the back grades Good on
both a 4-button and a 3-button card, and an ease beyond the card's own
button count is ignored (`space_on_back_grades_good`,
`space_on_back_grades_good_three_button`,
`grade_beyond_button_count_is_ignored`); undo tolerates AnkiConnect's
"nothing to undo" error and stays in review, correctly rolls the
booked grade back out of the tally, is a no-op when there's nothing of
ours to undo, and leaves an earlier grade alone after undoing a suspend
(`undo_error_stays_in_review`, `undo_rolls_back_the_grade_it_took_back`,
`undo_without_a_grade_of_ours_changes_no_counter`,
`undo_after_a_suspend_leaves_the_earlier_grade_on_the_tally`); a
type-answer card enables typing and a regular card doesn't
(`entering_a_type_card_enables_typing`,
`entering_a_regular_card_does_not_enable_typing`); typed input appends
and backspaces, space is literal rather than revealing, and enter
reveals and computes an exact or diffed comparison
(`type_key_appends_and_backspaces`, `space_is_literal_while_typing`,
`enter_reveals_and_computes_exact_match`,
`enter_computes_diff_for_wrong_answer`); the cloze ordinal resolves the
expected deletion, a wrong/unavailable ordinal falls back to reveal,
and a `cards_info` failure degrades only that one card, not the whole
session (`cloze_type_card_resolves_expected_from_ordinal`,
`cloze_type_card_with_wrong_ordinal_falls_back_to_reveal`,
`cards_info_failure_degrades_one_card_not_the_session`,
`missing_type_field_is_unsupported`); and `esc` still works to leave
the picker while typing, since every other printable key is captured
as literal text (`esc_while_typing_returns_to_the_picker`).

## See also

[App state](/architecture/app-state), [Review session](/flows/review-session), [Type answer](/flows/type-answer)
