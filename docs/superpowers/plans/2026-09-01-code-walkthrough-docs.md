# Code Walkthrough Docs Implementation Plan

> **For agentic workers:** This plan's tasks are documentation-authoring
> tasks over independent files, not code-with-unit-tests tasks — the
> per-task "test cycle" is a build (`pnpm --dir site docs:build`, which
> fails on dead internal links and broken Mermaid) plus a spot-check of
> excerpts against real source. Execute directly (parallel dispatch by
> directory batch, no shared state between batches); the full
> superpowers:subagent-driven-development reviewer-loop ceremony is
> unneeded ceremony for markdown pages with no runtime behavior to
> regress — batches are independently buildable and each page carries
> only content copy-checkable against its own source file.

**Goal:** Add a `walkthrough/` section to the tanki VitePress docs site
(worktree `.worktrees/vitepress-docs`, branch `vitepress-docs`) — one
page per source file (split where a file is too large), detailed
enough that a contributor reads one page and starts patching that file.

**Architecture:** 28 new Markdown pages under `site/walkthrough/`
mirroring `src/`, a new nav entry + manually grouped sidebar in
`site/.vitepress/config.ts`, and a short "Files in this module" backlink
list appended to each of the 6 existing `architecture/*.md` pages.

**Tech Stack:** VitePress, `vitepress-plugin-mermaid`, pnpm — same
stack the docs site already uses; no new dependencies.

**Spec:** `docs/plans/2026-09-01-code-walkthrough-docs-design.md`

## Global Constraints

- Every page follows the 7-section template from the spec verbatim:
  title+role, public surface table, internal walkthrough, key
  excerpt(s), callers/callees, tests, see also.
- Excerpts are copied verbatim from current source (read the file while
  writing), 5-15 lines, only for non-obvious logic — never invented,
  never a full function body.
- Public-surface signatures are copied verbatim from source, not
  paraphrased.
- Internal links use the site's existing absolute, extension-less style
  (`/walkthrough/app/state`, `/architecture/anki-client`), matching
  every existing page.
- No new pages beyond the 28 listed below; no page skipped.
- Work happens in `.worktrees/vitepress-docs` only; never touch `main`.

---

## File map (all paths under `.worktrees/vitepress-docs/site/`)

```
walkthrough/index.md
walkthrough/entry-point.md      (src/main.rs, src/lib.rs)
walkthrough/run.md              (src/run.rs)
walkthrough/config.md           (src/config.rs)
walkthrough/error.md            (src/error.rs)
walkthrough/app/index.md        (src/app/mod.rs)
walkthrough/app/state.md        (src/app/state.rs — Screen/Side/TypeAnswerState,
                                  App fields, new/should_quit/theme/
                                  config_keymap_action/start/handle,
                                  handle_picker, leave_card, return_to_picker,
                                  advance_deck_or_finish, done_screen, elapsed)
walkthrough/app/review-actions.md (src/app/state.rs — enter_front, handle_review,
                                  reveal, grade, grade_advance, is_typing, type_key)
walkthrough/app/deck-tree.md    (src/app/deck_tree.rs)
walkthrough/app/fake.md         (src/app/fake.rs)
walkthrough/anki/index.md       (src/anki/mod.rs)
walkthrough/anki/client.md      (src/anki/client.rs)
walkthrough/anki/types.md       (src/anki/types.rs)
walkthrough/render/index.md     (src/render/mod.rs)
walkthrough/render/html.md      (src/render/html.rs)
walkthrough/render/class-style.md (src/render/class_style.rs)
walkthrough/render/theme.md     (src/render/theme.rs)
walkthrough/render/typeans.md   (src/render/typeans.rs)
walkthrough/render/media-refs.md (src/render/media_refs.rs)
walkthrough/render/code.md      (src/render/code.rs)
walkthrough/media/index.md      (src/media/mod.rs)
walkthrough/media/images.md     (src/media/images.rs)
walkthrough/media/audio.md      (src/media/audio.rs)
walkthrough/ui/index.md         (src/ui/mod.rs — plus draw() dispatcher from draw.rs)
walkthrough/ui/layout-helpers.md (src/ui/draw.rs — framed, clamp_spans, cell_width,
                                  cut_to_cells, breadcrumb, progress_cells,
                                  image_area_and_body, card_block, card_body,
                                  state_label)
walkthrough/ui/picker.md        (src/ui/draw.rs — draw_picker, picker_summary_line,
                                  picker_header_line, picker_row_line, deck_row_line,
                                  count_cols)
walkthrough/ui/review.md        (src/ui/draw.rs — draw_review, status_line,
                                  progress_line, compact_line, hint_line,
                                  recap_line, grade_row, type_strip_lines,
                                  diff_spans, review_constraints, card_block/
                                  card_body cross-ref to layout-helpers)
walkthrough/ui/done-and-error.md (src/ui/draw.rs — draw_done, draw_error,
                                  done_summary_line, grade_bar_line, average_secs)
```

## Cross-link targets (fixed — every task uses these verbatim)

Architecture backlinks (append "Files in this module" to each):
- `/architecture/event-loop` ← `/walkthrough/run`
- `/architecture/app-state` ← `/walkthrough/app/state`, `/walkthrough/app/review-actions`, `/walkthrough/app/deck-tree`, `/walkthrough/app/fake`
- `/architecture/anki-client` ← `/walkthrough/anki/client`, `/walkthrough/anki/types`
- `/architecture/rendering-pipeline` ← `/walkthrough/render/html`, `/walkthrough/render/class-style`, `/walkthrough/render/theme`, `/walkthrough/render/typeans`, `/walkthrough/render/media-refs`, `/walkthrough/render/code`
- `/architecture/media` ← `/walkthrough/media/images`, `/walkthrough/media/audio`
- `/architecture/overview` ← `/walkthrough/entry-point`, `/walkthrough/config`, `/walkthrough/error`, `/walkthrough/app/index`, `/walkthrough/anki/index`, `/walkthrough/render/index`, `/walkthrough/media/index`, `/walkthrough/ui/index`

Flows a walkthrough page's "See also" may cite (only where the file
actually participates):
- `/flows/review-session` — app/state.md, app/review-actions.md, anki/client.md, ui/picker.md, ui/review.md, ui/done-and-error.md
- `/flows/type-answer` — app/review-actions.md, render/typeans.md, ui/review.md
- `/flows/error-retry` — app/state.md, error.md, run.md, ui/done-and-error.md, main entry (entry-point.md)

Every walkthrough page also names its sibling pages by real path when
describing callers/callees (e.g. `render/html.md` names
`/walkthrough/render/media-refs`, `/walkthrough/ui/index` for
`ui::draw`, etc.) — use the file map above for exact paths, never guess
a path that isn't in it.

---

### Task 0: `walkthrough/index.md` + nav/sidebar config

**Files:**
- Create: `site/walkthrough/index.md`
- Modify: `site/.vitepress/config.ts`

**Interfaces:**
- Produces: every `/walkthrough/...` path other tasks link to (the
  File map above is the full, final set — this task does not invent
  new paths, only wires the ones already listed).

- [ ] Write `site/walkthrough/index.md`: the real `src/` tree (from
      `src/lib.rs`'s module list plus a directory listing), one line
      per file naming its role, each file name linking to its
      walkthrough page per the File map. Close with one sentence: "If
      an excerpt on these pages disagrees with `src/`, the source is
      correct."
- [ ] Add `{ text: 'Code Walkthrough', link: '/walkthrough/' }` to
      `nav` in `site/.vitepress/config.ts`, after the `Flows` entry.
- [ ] Add a `/walkthrough/` sidebar entry to `themeConfig.sidebar`,
      grouped by directory to mirror `src/`: one top group "Entry &
      Core" (index, entry-point, run, config, error), then one group
      per subdirectory (`app/`, `anki/`, `render/`, `media/`, `ui/`)
      each listing its pages from the File map, in file-map order.
- [ ] Run `pnpm --dir site docs:build` from the worktree root — expect
      failure only on missing pages (not yet written by later tasks)
      referenced from the sidebar/index; if VitePress errors on those,
      that's expected until Tasks 1-6 land — confirm the error is
      exactly "missing pages," not a config syntax error.
- [ ] Commit: `git add site/walkthrough/index.md site/.vitepress/config.ts && git commit -m "docs: scaffold code walkthrough nav and index"`

### Tasks 1-6: directory batches (dispatch in parallel — disjoint files)

Each batch task reads its listed source file(s) in the worktree and
writes its listed pages, each following the 7-section template and the
Global Constraints, using the Cross-link targets above verbatim. No
task in this group edits `config.ts`, another batch's pages, or runs
git/build commands — a single coordinating commit follows each batch.

- [ ] **Task 1 — root**: `walkthrough/entry-point.md` (`src/main.rs` +
      `src/lib.rs`), `walkthrough/run.md` (`src/run.rs`),
      `walkthrough/config.md` (`src/config.rs`), `walkthrough/error.md`
      (`src/error.rs`). See also: `run.md` → `/architecture/event-loop`,
      `/flows/error-retry`; `error.md` → `/architecture/overview`,
      `/flows/error-retry`; `config.md`/`entry-point.md` →
      `/architecture/overview`.
- [ ] **Task 2 — app/**: `walkthrough/app/index.md` (`src/app/mod.rs`),
      `walkthrough/app/state.md` and `walkthrough/app/review-actions.md`
      (both from `src/app/state.rs`, split per the File map's function
      lists — state.md is the data model + dispatch + picker/navigation
      half, review-actions.md is the review/type-answer half),
      `walkthrough/app/deck-tree.md` (`src/app/deck_tree.rs`),
      `walkthrough/app/fake.md` (`src/app/fake.rs`). See also per
      Cross-link targets above.
- [ ] **Task 3 — anki/**: `walkthrough/anki/index.md`
      (`src/anki/mod.rs`), `walkthrough/anki/client.md`
      (`src/anki/client.rs`), `walkthrough/anki/types.md`
      (`src/anki/types.rs`). See also: `/architecture/anki-client`.
- [ ] **Task 4 — render/**: `walkthrough/render/index.md`
      (`src/render/mod.rs`), `walkthrough/render/html.md`
      (`src/render/html.rs`), `walkthrough/render/class-style.md`
      (`src/render/class_style.rs`), `walkthrough/render/theme.md`
      (`src/render/theme.rs`), `walkthrough/render/typeans.md`
      (`src/render/typeans.rs`), `walkthrough/render/media-refs.md`
      (`src/render/media_refs.rs`), `walkthrough/render/code.md`
      (`src/render/code.rs`). See also: `/architecture/rendering-pipeline`;
      `typeans.md` also → `/flows/type-answer`.
- [ ] **Task 5 — media/**: `walkthrough/media/index.md`
      (`src/media/mod.rs`), `walkthrough/media/images.md`
      (`src/media/images.rs`), `walkthrough/media/audio.md`
      (`src/media/audio.rs`). See also: `/architecture/media`.
- [ ] **Task 6 — ui/**: `walkthrough/ui/index.md` (`src/ui/mod.rs` +
      the `draw()` dispatcher function in `src/ui/draw.rs`),
      `walkthrough/ui/layout-helpers.md`, `walkthrough/ui/picker.md`,
      `walkthrough/ui/review.md`, `walkthrough/ui/done-and-error.md`
      (all from `src/ui/draw.rs`, split per the File map's function
      lists). See also per Cross-link targets above; `review.md` also
      → `/flows/type-answer`.

- [ ] After all 6 batches report done, from the repo root:
      `git add site/walkthrough && git commit -m "docs: write per-file code walkthrough pages"`

### Task 7: architecture backlinks

**Files:**
- Modify: `site/architecture/overview.md`, `event-loop.md`,
  `app-state.md`, `rendering-pipeline.md`, `anki-client.md`, `media.md`

- [ ] Append a "## Files in this module" section to each of the 6
      pages, listing the walkthrough links from the Cross-link targets
      table above (exact link sets per page — copy verbatim).
- [ ] Commit: `git add site/architecture && git commit -m "docs: backlink architecture pages to the code walkthrough"`

### Task 8: build verification

- [ ] From the worktree: `pnpm --dir site docs:build`
- [ ] Expected: build succeeds, 0 dead-link errors, 0 Mermaid parse
      errors (there is no Mermaid in walkthrough pages by default —
      only add one where fan-out genuinely needs it, per the template).
- [ ] If it fails: read the exact VitePress error (it names the
      offending file and broken link/anchor) and fix that file only —
      do not touch unrelated pages.
- [ ] No commit needed unless a fix was required, in which case:
      `git add -A && git commit -m "docs: fix dead links in code walkthrough"`
