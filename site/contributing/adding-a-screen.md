# Walkthrough: adding a screen

`Screen` (`src/app/state/mod.rs`) is a closed enum — every variant is
matched exhaustively in `ui::draw` and in `App`'s own methods, so the
compiler finds every call site a new variant needs. Steps, in order:

1. **Add the variant** to `Screen` in `src/app/state/mod.rs`. Give it
   only the fields the new screen actually draws — `Review`'s payload
   is already the largest variant
   (`#[allow(clippy::large_enum_variant)]` is there deliberately, see
   the comment above the enum); don't make a second one bigger without
   reason.
2. **Handle the transition.** Add the dispatch arm to `App::handle` in
   `src/app/state/mod.rs`, and put the handler itself in a sibling
   child module of `src/app/state/` — a new `state/<screen>.rs`
   declared as `mod <screen>;` in `state/mod.rs`, matching how
   `state/picker.rs`, `state/review.rs` and `state/typing.rs` are
   wired. Follow the existing pattern: an `impl<C: AnkiClient> App<C>`
   block whose methods are `pub(super)`, take `&mut self`, match
   `&self.screen`, and assign a new `Screen` value in place. Because
   the handler files are children of `state`, they can touch `App`'s
   private fields; a module placed under `app/` instead could not.
3. **Add a keymap `Action`** in `src/config.rs`'s `Action` enum only if
   the screen needs a *new* key, not one already handled (`Reveal`,
   `Grade`, `Back`, etc. are already dispatched generically). Wire the
   default binding in `Keymap::default()` and document it in
   `config.example.toml`.
4. **Draw it** in two places. Add the match arm for the new `Screen`
   variant to `draw` in `src/ui/draw.rs` — that file is the dispatcher
   and nothing else, so the arm is one line. Then create
   `src/ui/<screen>.rs` holding `draw_<screen>` as `pub(super)`, and
   declare it as `mod <screen>;` in `src/ui/mod.rs`. Reuse the chrome
   in `src/ui/chrome.rs` — `column`/`centred_block` to place it,
   `outline` for its box and `edge` for the titles on the box's lines,
   `button` for a key or a choice, `split_row` for a two-ended row, and
   `hint_line()` for its keymap row — and the measurement helpers
   (`cell_width`, `cut_to_cells`, `clamp_spans`, `progress_cells`) from
   `src/ui/text.rs` — don't re-derive cell arithmetic. If the screen
   shares review's shape, `review_rows` and
   `text_and_picture` live in `src/ui/review/layout.rs`; a screen
   that needs them is a sign it belongs under `src/ui/review/` rather
   than beside it, so move it there instead of widening their
   visibility.
5. **Test it** in two places too, each next to the code it pins.
   State tests go in a `#[cfg(test)] mod tests` inside your new
   `src/app/state/<screen>.rs`: construct an `App<FakeClient>` with the
   builders in `src/app/fake.rs` (`app_with`, `app_with_decks`,
   `picker_app`, `app_with_config`) and script `FakeClient::queue` /
   `decks` to drive the app into specific states — follow that pattern
   rather than adding a second test harness. What the screen looks
   like goes in `src/ui/look_tests.rs`: write the screen out in the test
   and compare it with `assert_screen`, and add the screen to
   `every_screen` there, which covers it in the sweeps over small sizes
   and tints. A row with a hard constraint (a minimum width, a truncation
   rule) can have its own test in a `#[cfg(test)] mod tests` inside your
   new `src/ui/<screen>.rs`.

Update [App state](/architecture/app-state) and, if the new screen
introduces a new AnkiConnect call, [Anki client](/architecture/anki-client)
to keep the docs in sync — CI's docs build only catches broken links,
not stale diagrams, so this is a manual step.
