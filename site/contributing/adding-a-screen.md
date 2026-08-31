# Walkthrough: adding a screen

`Screen` (`src/app/state.rs`) is a closed enum — every variant is
matched exhaustively in `ui::draw` and in `App`'s own methods, so the
compiler finds every call site a new variant needs. Steps, in order:

1. **Add the variant** to `Screen` in `src/app/state.rs`. Give it only
   the fields the new screen actually draws — `Review`'s payload is
   already the largest variant (`#[allow(clippy::large_enum_variant)]`
   is there deliberately, see the comment above the enum); don't make a
   second one bigger without reason.
2. **Handle the transition** in `App<C: AnkiClient>`'s methods (same
   file) — whatever user action or AnkiConnect response should produce
   the new screen. Follow the existing pattern: a method takes
   `&mut self`, matches `&self.screen`, and assigns a new `Screen` value
   in place.
3. **Add a keymap `Action`** in `src/config.rs`'s `Action` enum only if
   the screen needs a *new* key, not one already handled (`Reveal`,
   `Grade`, `Back`, etc. are already dispatched generically). Wire the
   default binding in `Keymap::default()` and document it in
   `config.example.toml`.
4. **Draw it** in `src/ui/draw.rs`: add a match arm for the new
   `Screen` variant in `draw`'s top-level dispatch. Reuse `framed()`
   for a bordered card-shaped panel, or the layout helpers
   (`review_constraints`, `image_area_and_body`) if the screen shares
   review's shape — don't hand-roll a third layout system for a screen
   that's structurally similar to an existing one.
5. **Test it**: `App`'s existing tests (`src/app/state.rs`'s
   `#[cfg(test)] mod tests`) construct an `App<FakeClient>` and script
   `FakeClient::queue`/`decks` to drive the app into specific states —
   follow that pattern rather than adding a second test harness.
   `ui/draw.rs` has its own tests asserting rendered buffer content for
   layout-sensitive claims (e.g. `e4324e7`'s image-frame width guard) —
   add one there if the new screen has a similar hard constraint (a
   minimum width, a truncation rule) worth pinning against regression.

Update [App state](/architecture/app-state) and, if the new screen
introduces a new AnkiConnect call, [Anki client](/architecture/anki-client)
to keep the docs in sync — CI's docs build only catches broken links,
not stale diagrams, so this is a manual step.
