# tanki: splitting `ui/draw.rs` and `app/state.rs` — design

Date: 2026-09-02

## Goal

Two source files carry a disproportionate share of the crate and mix
concerns the rest of the tree keeps separate. Measured in code lines
(total, less the inline `#[cfg(test)]` module):

| file | total | code | tests |
|---|---|---|---|
| `src/ui/draw.rs` | 2493 | 1321 | 1171 |
| `src/app/state.rs` | 1688 | 744 | 943 |
| `src/render/html.rs` | 484 | 309 | 174 |
| `src/render/class_style.rs` | 445 | 298 | 146 |
| `src/app/deck_tree.rs` | 443 | 220 | 222 |
| `src/anki/client.rs` | 442 | 179 | 262 |
| `src/render/typeans.rs` | 435 | 172 | 262 |
| `src/config.rs` | 290 | 209 | 80 |
| every other file | ≤194 | ≤194 | — |

The distribution is bimodal: `draw.rs` is 4× the next-largest file by
code, `state.rs` 2.4×. The mid-tier files were inspected and are
cohesive — `html.rs` is one HTML walk around a single `Ctx`,
`class_style.rs` is one class table (80 lines of which are data),
`deck_tree.rs` is one data structure plus its recursion, `client.rs` is
a trait plus one HTTP impl. Splitting any of them would be churn, so
this design leaves them alone.

What the two outliers actually hold:

- **`draw.rs`** is four screens (`draw_picker`, `draw_review`,
  `draw_done`, `draw_error`), two layers of shared primitives (width
  measurement / clamping; frame and hint-row building), and the
  review screen's own geometry — one file, one flat namespace.
- **`state.rs`** is a 558-line `impl<C: AnkiClient> App<C>` holding the
  picker handler, the review handler, the typing handler, and the
  data model they mutate.

The boundaries are already written down elsewhere: the docs site has
separate pages for `walkthrough/ui/{layout-helpers,picker,review,
done-and-error}` — all four describing one `draw.rs` — and
`walkthrough/app/{state,review-actions}`, both describing one
`state.rs`. `walkthrough/app/review-actions.md:6` says so outright:
"split across two pages because `state.rs` is one of the two largest
source files in the crate." This design makes the file layout match the
documented structure.

## Non-goals

- **No behaviour change of any kind.** This is a move-and-annotate
  refactor. Rendered output must be byte-identical; see Verification.
- **No change to the crate's public surface.** `tanki::ui::draw` and
  `tanki::app::{App, Screen, Side, TypeAnswerState}` must resolve
  exactly as they do now.
- **No touching the mid-tier files.** `html.rs`, `class_style.rs`,
  `deck_tree.rs`, `client.rs`, `typeans.rs`, `config.rs` are cohesive
  at their size.
- **No `Session` substruct.** Grouping `reviewed`/`session_total`/
  `queue_*`/`started`/`grades`/`last_ease` out of `App` would shrink it
  from 22 fields to ~16 but rewrites every `app.reviewed` /
  `app.session_total` / `app.queue_*` read in `ui/`. Separate decision.
- **No test renames.** Test leaf-names are the migration's checksum.
- **No rewriting `docs/plans/` or `docs/superpowers/`.** Those are
  historical records of decisions, not current-state documentation.

## Finding that shapes the split

Every callsite of `draw.rs`'s helpers was checked. The *geometry*
helpers are review-only, not shared:

| helper | callers |
|---|---|
| `image_area_and_body` | `draw_review` (1195) |
| `review_constraints` | `draw_review` (1140) |
| `card_body` | `draw_review` (1201, 1217) |
| `card_block` | `draw_review` (1203) |
| `COMPACT_ROWS` | `draw_review` (1137) |
| `expand_rules` | `draw_review` (1229) |
| `state_label` | `compact_line`, `card_block` — both review |
| `framed` | picker (1019), review (1242), done (727), error (777) |
| `hint_line` | picker (1081), review (1308), done (760), error (810) |
| `cell_width`, `cut_to_cells`, `clamp_spans` | every row builder |

So the genuinely shared layer is ~125 lines in two files, and the
geometry belongs *inside* the review module rather than in a
grab-bag of "helpers".

## Target layout: `src/ui/`

| file | contents | code | +tests | #[test] |
|---|---|---|---|---|
| `mod.rs` | wiring, as today | 3 | — | — |
| `draw.rs` | `draw()` dispatcher | ~15 | 0 | 0 |
| `text.rs` | `cell_width`, `cut_to_cells`, `clamp_spans` | ~65 | 0 | 0 |
| `chrome.rs` | `framed`, `hint_line` | ~60 | ~55 | 6 |
| `picker.rs` | `TICK_W`, `RAIL_W`, `COUNTS_W`, `count_cols`, `picker_summary_line`, `picker_header_line`, `picker_row_line`, `deck_row_line`, `draw_picker` | ~275 | ~260 | 7 |
| `review/mod.rs` | `draw_review` | ~230 | ~200 | 8 |
| `review/layout.rs` | `COMPACT_ROWS`, `image_area_and_body`, `review_constraints`, `card_block`, `card_body`, `state_label`, `expand_rules` | ~110 | ~90 | 5 |
| `review/rows.rs` | `status_line`, `progress_line`, `compact_line`, `recap_line`, `breadcrumb`, `progress_cells`, `grade_row` | ~275 | ~250 | 12 |
| `review/typing.rs` | `type_strip_lines`, `diff_spans` | ~65 | ~130 | 6 |
| `done.rs` | `average_secs`, `done_summary_line`, `grade_bar_line`, `GRADE_BAR`, `GRADE_LABEL_W`, `draw_done` | ~130 | ~70 | 2 |
| `error.rs` | `draw_error` | ~50 | ~15 | 1 |
| `testsupport.rs` | `#[cfg(test)]`: `buffer_text`, `buffer_row`, `wide_pane_config`, `app_with_image`, `app_with_image_config` | — | ~70 | — |

Largest resulting file: ~535 lines (`picker.rs`), down from 2493.

`grade_row` lives in `review/rows.rs` — it is the back's key row.
`grade_bar_line` is a different thing (the summary's horizontal bars)
and stays in `done.rs`.

**Visibility.** Every moved helper becomes `pub(super)`. Rust
visibility extends to descendants, so `pub(super)` on an item in
`ui::text` reaches `ui::review::rows` as well — one annotation per
item, roughly 20 in total, and nothing leaks outside `ui`.

`ui/mod.rs` keeps `pub mod draw; pub use draw::draw;`. Every new module
is declared as a private `mod`, so the crate's public surface does not
move.

## Target layout: `src/app/state/`

`state.rs` becomes a directory. Child modules rather than siblings
under `app/`, for a mechanical reason: visibility extends to
descendants, so `App`'s 12 private fields — declared in
`state/mod.rs` — stay reachable from `state::picker`, `state::review`
and `state::typing` with **zero widening**. Sibling modules would have
forced `pub(super)` onto the fields, exposing them to `deck_tree` and
`fake` too, and invariants such as "`image_label` is kept in lockstep
with `image`" would stop being enforceable in one module.

| file | contents | code | +tests | #[test] |
|---|---|---|---|---|
| `state/mod.rs` | `Side`, `TypeAnswerState`, `Screen` + its `Debug` impl, `App` struct, `new`, `should_quit`, `theme`, `image_width_percent`, `config_keymap_action`, `start`, `handle` dispatcher, `elapsed`, `done_screen`, `format_elapsed` | ~250 | ~120 | 4 |
| `state/picker.rs` | `row_at`, `handle_picker`, `return_to_picker`, `advance_deck_or_finish` | ~155 | ~330 | 11 |
| `state/review.rs` | `handle_review`, `enter_front`, `leave_card`, `reveal`, `grade`, `grade_advance`, `image_pane_label` | ~300 | ~380 | 16 |
| `state/typing.rs` | `is_typing`, `type_key`, `build_type_answer` | ~120 | ~230 | 11 |

**Visibility is asymmetric, and the direction matters.** Methods moved
*out* need `pub(super)`, because `mod.rs`'s `handle` and the sibling
handlers call across a module boundary: `handle_picker`,
`handle_review`, `leave_card`, `return_to_picker`,
`advance_deck_or_finish`. Note that `return_to_picker` is reached from
the review path (`esc`) and `leave_card` from the picker path, so it is
not only the two obvious dispatch targets. Methods that stay in
`mod.rs` (`done_screen`, `elapsed`) need no annotation — private-in-
`state` is already visible to all three children. `is_typing` and
`type_key` stay `pub`, since `run.rs` and `ui/` call them.

`app/mod.rs`'s `pub use state::{App, Screen, Side, TypeAnswerState}`
keeps working unchanged: those types remain in `state`, now
`state/mod.rs`.

## Tests

Baseline: **190 tests pass in 0.95 s.** `draw.rs` holds 47 of them,
`state.rs` 42.

A test goes to the file owning the item it *asserts about*, not the
function it happens to call. Six of `draw.rs`'s tests drive the full
`draw()` but exist to pin `framed`'s two-title arbitration
(`a_narrow_card_keeps_the_state_word_whole_and_drops_the_chip`,
`a_narrow_deck_box_keeps_its_title_and_drops_the_count`,
`narrow_image_pane_drops_the_label_but_keeps_the_title`,
`image_pane_is_framed_and_labelled`,
`image_label_is_empty_without_a_picker`,
`an_image_card_drops_a_long_chip_rather_than_cutting_the_state_word`) —
those belong to `chrome.rs`. Per-destination counts are in the two
tables above and sum to 47 and 42.

**Shared test support, and a dedup the split forces.** The two files
currently maintain two parallel `App`-builder sets: `draw.rs` has
`app` / `app_with_config` / `picker_app`, `state.rs` has `app_with` /
`app_with_decks` / `picker_rows`, and `app(queue)` is equivalent to
`app_with(queue)`. They collapse into one set:

- **`app/fake.rs`** — already `#[cfg(test)] pub(crate)` and already the
  home of `FakeClient` plus the card fixtures — absorbs everything that
  builds or drives an `App`: `deck`, `app_with_decks`,
  `app_with_config`, `app_with`, `picker_app`, `picker_rows`, `press`,
  `enter_type_front`, `some_long_type_card`, `LONG_ANSWER`. No
  visibility change; `draw.rs`'s tests already import from it.
- **`ui/testsupport.rs`** — new, declared `#[cfg(test)] mod
  testsupport;` in `ui/mod.rs` with no `pub` at all, since every
  consumer is a descendant of `ui`. Holds only the render-side
  helpers: `buffer_text`, `buffer_row`, `wide_pane_config`,
  `app_with_image`, `app_with_image_config`.

## Migration order

Each step compiles and passes 190 on its own.

1. **Test support only**, no production moves: add
   `ui/testsupport.rs`, consolidate the builders into `app/fake.rs`.
2. **`ui` shared layer**: extract `text.rs`, `chrome.rs`.
3. **`ui` small screens**: extract `picker.rs`, `done.rs`, `error.rs`.
4. **`ui/review/`**: extract `mod.rs`, `layout.rs`, `rows.rs`,
   `typing.rs`; `draw.rs` reduces to the dispatcher. Gate also on
   `cargo clippy -- -D warnings`.
5. **`app/state/`**: `git mv src/app/state.rs src/app/state/mod.rs`
   first, so blame follows the bulk of the file, then extract the three
   children. Gate also on clippy.
6. **Docs**: the 19 files below plus the sidebar. Gate on
   `pnpm -C site build` completing with no dead links.

## Verification

The 47 render tests assert on *fragments* of the terminal buffer. For a
refactor whose whole claim is "nothing changed", the stronger check is
the entire buffer:

- Before step 2, render all four screens at 80×24, 80×19 (compact),
  40×24 and 17×12 into a text dump; save it.
- After step 5, re-render and `diff`. Byte-identical output proves
  rendering is untouched, including the regions no test asserts.
- The harness is scaffolding and is deleted at the end. The 47 tests
  remain the permanent guard.

Plus, at every gate: `cargo test` reports **190 passed**, and the
sorted list of test leaf-names from `cargo test -- --list` is identical
to the baseline. Module paths change; names and counts must not.

`tests/live.rs` needs a running Anki and is out of scope for the gates.

## Docs impact

58 hard-coded occurrences of the two paths across 19 files, plus
`.vitepress/config.ts:78-79`, whose sidebar labels read `state.rs` and
`state.rs — review actions`.

Most references name a symbol *and* its file ("`draw_error` in
`src/ui/draw.rs`"), so the remap is deterministic — every symbol has
exactly one destination:

| symbol(s) | new file |
|---|---|
| `draw` | `ui/draw.rs` |
| `framed`, `hint_line` | `ui/chrome.rs` |
| `clamp_spans`, `cut_to_cells`, `cell_width` | `ui/text.rs` |
| `draw_picker`, `picker_summary_line`, `picker_header_line`, `picker_row_line`, `deck_row_line`, `count_cols` | `ui/picker.rs` |
| `draw_review` | `ui/review/mod.rs` |
| `image_area_and_body`, `review_constraints`, `COMPACT_ROWS`, `card_block`, `card_body` | `ui/review/layout.rs` |
| `status_line`, `progress_line`, `compact_line`, `grade_row` | `ui/review/rows.rs` |
| `type_strip_lines`, `diff_spans` | `ui/review/typing.rs` |
| `draw_done`, `grade_bar_line` | `ui/done.rs` |
| `draw_error` | `ui/error.rs` |
| `Screen`, `Side`, `TypeAnswerState`, `App::new`, `App::start`, `done_screen` | `app/state/mod.rs` |
| `row_at`, `handle_picker`, `return_to_picker`, `advance_deck_or_finish` | `app/state/picker.rs` |
| `enter_front`, `reveal`, `grade`, `grade_advance`, `leave_card`, `image_pane_label` | `app/state/review.rs` |
| `build_type_answer`, `is_typing`, `type_key` | `app/state/typing.rs` |

Files to update: `architecture/{app-state,event-loop,media,rendering-pipeline}.md`,
`contributing/adding-a-screen.md`,
`flows/{error-retry,grade-suspend-undo,image-render,picker-load,review-session,startup,type-answer}.md`,
`walkthrough/app/{state,review-actions,fake,index}.md`,
`walkthrough/ui/{index,layout-helpers,picker,review,done-and-error}.md`,
`.vitepress/config.ts`.

Three statements become factually false and need rewriting rather than
remapping:

1. `walkthrough/ui/index.md:18` — "Everything else `draw.rs` defines …
   is private (`fn`, not `pub fn`)". After the split they are
   `pub(super)` items in sibling modules.
2. `walkthrough/app/review-actions.md:6` — "split across two pages
   because `state.rs` is one of the two largest source files in the
   crate". It is now split across two pages because it is two files.
3. `walkthrough/app/fake.md:120` — "consumed by the test modules in
   `state.rs`". Now four modules in `app/state/` plus `ui/`.

`contributing/adding-a-screen.md` needs real attention rather than a
path swap: steps 4 and 5 tell a contributor where to add a match arm
and where to put tests, and both locations move.

The page *set* does not change — no pages are added or removed, so the
sidebar edit is two label strings. `walkthrough/ui/layout-helpers.md`
now documents three files (`text.rs`, `chrome.rs`,
`review/layout.rs`), and `walkthrough/ui/done-and-error.md` two
(`done.rs`, `error.rs`); both already covered multiple concerns under
one page, so their scope is unchanged in substance.
