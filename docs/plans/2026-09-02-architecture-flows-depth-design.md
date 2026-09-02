# tanki docs: architecture & flows depth — design

Date: 2026-09-02

## Goal

The docs site has two tiers of depth. `walkthrough/` (25 pages,
57–254 lines) follows a fixed spine per source file and is detailed
enough to patch that file. `architecture/` (6 pages, 40–67 lines) and
`flows/` (3 pages, 37–48 lines) are one Mermaid diagram plus a bullet
list plus a link farm — an index of the code, not an explanation of it.
This design raises those 9 pages to the walkthrough tier's rigour and
adds the 4 flows that have no page at all.

The problem is not word count. Whole *categories* of architecture-level
fact are absent, and no per-file page can own them:

- **Cross-module contracts.** `RULE_SENTINEL` is a wire protocol
  between `render` and `ui`; it is mentioned fifth in a bullet list on
  `rendering-pipeline.md` and re-explained at both ends in
  `walkthrough/`. "`ui` reads `App`, never mutates it" survives only as
  a clause. Nothing states that `render` and `media` take no `App` and
  do no HTTP as an enforced boundary.
- **Blocking behaviour.** tanki is single-threaded and synchronous.
  `ureq` blocks the draw loop; `wait_for_current_card` sleeps up to
  500 ms in 25 ms `std::thread::sleep` steps *inside* that loop;
  `event_loop` redraws unconditionally every iteration behind a
  200 ms `event::poll`, so an idle tanki repaints ~5×/s; `mpv` is the
  only concurrency in the process. No page says any of this.
- **Ownership and lifetime.** `App` holds `Screen`, `AudioPlayer`,
  `Picker`, `image: Option<StatefulProtocol>`, `image_label`,
  `deck_queue`. Dropping `AudioPlayer` stops playback;
  `media::images::shared_fontdb` is a process-lifetime `OnceLock`; the
  image protocol caches encoded output until the pane area changes.
  Scattered across three pages, never assembled.
- **Failure taxonomy.** Three swallow sites — `gui_current_card` →
  `Ok(None)`, `AudioPlayer::play_all` best-effort, `let _ =
  gui_deck_browser()` — plus `TypeAnswerState::unsupported` degrading
  one card, versus everything else reaching `Screen::Error`.
  `error-retry.md` lists the `Error` variants without saying which
  boundary raises or eats which.
- **Flow coverage holes.** Startup/preflight, picker load + deck-tree
  construction, grade/suspend/undo bookkeeping, and image decode →
  protocol → pane have no flow page; they survive as paragraphs
  elsewhere.

Two known inaccuracies to fix while there:

1. `flows/review-session.md` shows a single `guiDeckReview(name)`.
   Reality: `App::deck_queue` is a reversed `Vec<String>` popped from
   the back by `advance_deck_or_finish`, which calls `gui_deck_review`
   once per deck until one yields a card. The diagram is wrong for the
   `All due` path.
2. `architecture/app-state.md` and `flows/error-retry.md` imply `app`
   moves itself to `Screen::Error`. Reality: `App::handle` returns
   `Result` and `run::event_loop` is the funnel that converts an `Err`
   into `Screen::Error`. `app.start()?` on the line above propagates
   instead, so a startup failure exits the process without ever
   drawing the error screen.

## Non-goals

- Not touching `guide/` or `contributing/`. Different audience,
  separate decision.
- No screenshots or terminal casts. Considered and deferred — needs a
  capture story that survives CI.
- Not deepening `walkthrough/` further; it is the reference tier
  already.
- No auto-generation from `cargo doc`. Same tradeoff accepted in the
  two prior docs designs: hand-authored prose explains *why*.

This supersedes the 2026-09-01 design's non-goal "not replacing or
restructuring the existing `architecture/*.md` / `flows/*.md` pages".

## 1. Layering contract

Each tier gets one stated rule, written into its section index so a
future page has an obvious home:

| Tier | Owns | Must not |
|---|---|---|
| `architecture/` | Module boundaries: what crosses them, what each side may assume, what it costs | Restate a function's internals — link down to `walkthrough/` |
| `flows/` | One user-visible sequence end to end across modules, including its failure branches | Introduce a fact no architecture page establishes — link up |
| `walkthrough/` | One source file, deep enough to patch it | Explain cross-module contracts — link up |

Consequence: a contract like `RULE_SENTINEL` is described **once**, on
`rendering-pipeline.md`. `walkthrough/render/html.md` says it emits one
and links; `walkthrough/ui/layout-helpers.md` says it expands one and
links.

The architecture pages lose their per-file link farms in favour of the
single "Files in this module" line already at the bottom of each.

## 2. Architecture page spine

Every `architecture/*.md` page, in this order. A section with nothing
true to say is deleted, not padded — but its absence is then visible.

1. **Title + responsibility** — one paragraph: what this module owns
   and why it is a module.
2. **Boundary** — what the module may assume about its callers and what
   callers may assume about it. Names its inbound and outbound
   dependencies explicitly, including the negative ones (`render` takes
   no `App`, does no I/O).
3. **Types across the boundary** — table: type, direction, defined in,
   note. Real signatures copied from source, not paraphrases.
4. **Invariants** — bullets, each one an enforceable rule with the
   reason it exists and what breaks without it.
5. **Failure modes** — table: failure, raised as, handled where,
   user-visible result. Every swallow site named as a swallow site.
6. **Cost & blocking** — what blocks the event loop, what allocates per
   card versus once per process, what is cached and keyed on what.
7. **Where to change it** — "to add X, touch these symbols", pointing
   at `walkthrough/` pages and `contributing/adding-a-screen`.
8. **Files in this module** — the existing one-line link list.

`overview.md` is the exception: it keeps the module map diagram and
`lib.rs` list, then carries the cross-cutting material the per-module
pages would each half-own — the single-threaded/blocking model, the
`App`-owns-everything ownership table, and the error funnel — with each
module page linking up to it rather than restating it.

## 3. Flow page spine

Every `flows/*.md` page, in this order:

1. **Title + scope** — one sentence: which user action starts it, which
   state it ends in.
2. **Preconditions** — the `Screen` variant it starts from and any call
   that must already have happened.
3. **Sequence** — the Mermaid diagram (existing ones are good; keep
   them, correct them).
4. **Step by step** — table: step, trigger, AnkiConnect call, `App`
   mutation, what is drawn. This is the section that carries the depth;
   the diagram alone never says which field moved.
5. **Error branches** — table: step, failure, where it lands. Explicitly
   including "nothing, this one is swallowed".
6. **Edge cases** — bullets: empty queue, daily limit capped, single
   deck versus `All due`, terminal too short, undo with nothing of ours
   left.
7. **Source anchors** — the symbols to read, in call order.

## 4. New flow pages

Four, matching the coverage holes:

| Page | Covers | Currently buried in |
|---|---|---|
| `flows/startup.md` | `Config::load` → `preflight` (version ≥ 6, `media_dir`) → `Picker::from_query_stdio` before raw mode → panic hook → `App::new` (fails on a bad `[styles]` colour) → `app.start()` | `architecture/event-loop.md` prose |
| `flows/picker-load.md` | `deck_stats` double round-trip (`deckNamesAndIds` + `getDeckStats`, cross-referenced by id for the qualified path) → `DeckTree::build` → row/queue-column rendering → the empty-tree short circuit to `Done` | `architecture/anki-client.md` bullet |
| `flows/grade-suspend-undo.md` | `guiAnswerCard` → `grades[ease-1]`/`last_ease`/`reviewed` → `advance_deck_or_finish` walking `deck_queue`; suspend skipping the tally; undo decrementing only when `last_ease` is `Some` | `flows/review-session.md` closing paragraph |
| `flows/image-render.md` | `extract_images` → `load_image` (SVG rasterize to `SVG_TARGET_LONG_SIDE`, else decode) → `Picker` → `StatefulProtocol` on `App::image` + `image_label` in lockstep → `image_area_and_body` split → `Resize::Fit` with `FilterType::Lanczos3` | `architecture/media.md` prose |

Sidebar order under `/flows/`: Startup, Picker load, Review session,
Grade / suspend / undo, Type answer, Image render, Error & retry —
roughly the order a session executes them.

## 5. Anchors and accuracy

Symbol name plus file path, never line numbers: `` `advance_deck_or_finish`
in `src/app/state.rs` ``. Survives every edit above the symbol. The
walkthrough tier's existing `(line 181)` style is converted wherever a
page is touched by this work.

The "if a page disagrees with `src/`, the source is correct" disclaimer
becomes `themeConfig.footer` in `site/.vitepress/config.ts`, so it
renders under every page in every section. Stated once rather than
repeated per section index — `flows/` has no index page to carry one,
and `architecture/overview.md` doubles as both index and content.
`walkthrough/index.md` keeps its longer wording, which is specifically
about copied code excerpts.

## 6. Implementation plan

13 pages. Ownership is sliced by source module so no two writers touch
the same page, and each writer reads the source rather than trusting
the current page:

1. Serially first: add the 4 new flow pages to the `/flows/` sidebar in
   `site/.vitepress/config.ts`, so every page below has live link
   targets. Single shared file, one owner.
2. Fan out in parallel, grouped by the source each page describes:
   - `architecture/overview.md` + `architecture/event-loop.md` (`run.rs`,
     cross-cutting model)
   - `architecture/app-state.md` + `flows/grade-suspend-undo.md`
     (`app/state.rs`)
   - `architecture/anki-client.md` + `flows/startup.md` (`anki/`,
     `run::preflight`)
   - `architecture/rendering-pipeline.md` + `flows/type-answer.md`
     (`render/`)
   - `architecture/media.md` + `flows/image-render.md` (`media/`)
   - `flows/review-session.md` + `flows/picker-load.md` (`app/state.rs`
     navigation, `deck_tree.rs`)
   - `flows/error-retry.md` (`error.rs`, the `event_loop` funnel)
3. Verify with `pnpm --dir site docs:build`. `ignoreDeadLinks` is
   unset, so the build fails on a dead internal link, and the Mermaid
   plugin fails on unparseable diagrams — both are the checks that
   matter for this change.
