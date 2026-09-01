# tanki docs: per-file Code Walkthrough — design

Date: 2026-09-01

## Goal

The VitePress docs site's `architecture/*.md` pages (designed
2026-08-31) are conceptual and module-level — one diagram plus a few
paragraphs per module, several files collapsed into one page (e.g.
`rendering-pipeline.md` covers all seven files under `render/` in one
paragraph each). That's the right altitude for "how does tanki work,"
but too high for "I need to change `typeans.rs`, what's actually in
it." This design adds a ground-level layer: one documentation page per
source file (split further where a file is too large), detailed enough
that a contributor can read a single page and start patching that file
without first reading the source cold.

## Non-goals

- Not replacing or restructuring the existing `architecture/*.md` /
  `flows/*.md` pages — they stay as the conceptual map.
- Not auto-generating from `cargo doc` — same tradeoff already accepted
  in the original design (hand-authored explains *why*, not just
  *what*; Rust→docs generation tooling is fragile/nonexistent).
- Not reproducing full function bodies — excerpts only for non-obvious
  logic (see template rule 4).

## 1. Page structure — mirrors `src/`, one page per file

New top-level nav section **"Code Walkthrough"**
(`Guide | Architecture | Flows | Contributing | Code Walkthrough`),
rooted at `site/walkthrough/`:

```
walkthrough/
  index.md                    — full src/ tree w/ one-liners, links to every page below
  entry-point.md              — main.rs + lib.rs (trivial glue, combined)
  run.md                      — run.rs
  config.md                   — config.rs   (currently undocumented anywhere)
  error.md                    — error.rs    (currently undocumented anywhere)
  app/
    index.md                  — app/mod.rs, directory role
    state.md                  — Screen/Side/TypeAnswerState, App fields,
                                 handle() dispatch, picker actions, navigation
                                 (leave_card, return_to_picker,
                                 advance_deck_or_finish, done_screen, elapsed)
    review-actions.md         — enter_front, handle_review, reveal, grade,
                                 grade_advance, is_typing, type_key — the
                                 review-specific half of state.rs (diff
                                 computation, cloze-ordinal resolution,
                                 grade tallying)
    deck-tree.md              — app/deck_tree.rs
    fake.md                   — app/fake.rs (test AnkiClient)
  anki/
    index.md                  — anki/mod.rs, directory role
    client.md                 — anki/client.rs (AnkiClient trait + HttpAnkiClient)
    types.md                  — anki/types.rs
  render/
    index.md                  — render/mod.rs, directory role
    html.md                   — render/html.rs
    class-style.md            — render/class_style.rs
    theme.md                  — render/theme.rs
    typeans.md                — render/typeans.rs
    media-refs.md             — render/media_refs.rs
    code.md                   — render/code.rs
  media/
    index.md                  — media/mod.rs, directory role
    images.md                 — media/images.rs
    audio.md                  — media/audio.rs
  ui/
    index.md                  — ui/mod.rs, draw() dispatcher
    layout-helpers.md         — shared primitives used across screens:
                                 framed, clamp_spans, cell_width, cut_to_cells,
                                 breadcrumb, progress_cells, image_area_and_body,
                                 card_block, card_body, state_label
    picker.md                 — draw_picker + picker_summary_line,
                                 picker_header_line, picker_row_line, deck_row_line
    review.md                 — draw_review + status_line, progress_line,
                                 compact_line, hint_line, recap_line, grade_row,
                                 type_strip_lines, diff_spans, review_constraints
    done-and-error.md         — draw_done + draw_error, done_summary_line,
                                 grade_bar_line, average_secs
```

28 pages. `draw.rs` (93KB, ~35 free functions dispatched by screen) and
`app/state.rs` (65KB, `App` impl + ~1000 lines of tests) are each too
large for one page and split along their natural seams — by `Screen`
variant for `draw.rs`, by picker/navigation vs. review-specific
behavior for `state.rs`. `config.rs` and `error.rs` get pages despite
being root-level singletons because neither has any documentation
today.

Sidebar for `/walkthrough/` is manually grouped by directory (root
files, then `app/`, `anki/`, `render/`, `media/`, `ui/`), not flat
auto-generated, so it reads as the `src/` tree. `walkthrough/index.md`
opens with that same tree, annotated one line per file, linking to
every page below — the "structure map" entry point.

## 2. Per-page template

Every page follows the same shape:

1. **Title + one-line role** — what the file owns, why it's split out
   on its own.
2. **Public surface** — table of every `pub` struct/enum/fn: real
   signature + one-line purpose, pulled from source while writing.
3. **Internal walkthrough** — prose following the file top-to-bottom
   in real reading order, naming real functions/types, explaining why
   the logic is shaped that way.
4. **Key excerpt(s)** — 1–3 short (5–15 line) real code blocks, copied
   verbatim, only for non-obvious logic (e.g. the diff algorithm in
   `typeans.rs`, the width-guard math in `draw.rs`, the cloze-ordinal
   fallback in `state.rs`). No excerpt for boilerplate.
5. **Callers / callees** — a sentence or two naming what calls into
   this file and what it calls out to, each linking to that file's own
   walkthrough page. Mermaid `graph LR` only if the fan-out is wide
   enough to need one.
6. **Tests** — pointer to the file's own `#[cfg(test)]` module: what
   behaviors it pins, so a contributor knows where a new test for a
   change belongs. Not a reproduction of test code.
7. **See also** — link up to the relevant `architecture/*.md` page and
   any `flows/*.md` sequence the file participates in.

## 3. Cross-linking with the existing pages

- `architecture/*.md` stays conceptual/cross-file (data flow, why
  modules are separated); `walkthrough/*.md` is the file-level ground
  truth (exact API, internal logic). Neither repeats the other.
- Each of the 6 existing `architecture/*.md` pages gains a short
  "Files in this module" list at the bottom, linking down to its
  walkthrough pages (e.g. `rendering-pipeline.md` → `render/html.md`,
  `render/class-style.md`, `render/theme.md`, `render/typeans.md`,
  `render/media-refs.md`, `render/code.md`). One addition per page, no
  rewrite.
- Each walkthrough page's "See also" links back up (template rule 7).
- `config.md` / `error.md` have no dedicated architecture page; they
  link sideways to `overview.md`'s module list, which already names
  both modules, rather than inventing a new architecture page for two
  small files.

## 4. Accuracy & maintenance

Same drift mitigation already accepted for the rest of the site:
anchor prose to function/type names, not line numbers. Excerpts will
go stale as source changes; mitigated by keeping them short and
behavior-focused (template rule 4), and by a note on
`walkthrough/index.md` that source is ground truth if an excerpt and
code disagree. No auto-generation from `cargo doc`.

## 5. Implementation plan

28 pages, each self-contained — a clean parallel-dispatch job:

1. Write `walkthrough/index.md` and the sidebar/nav config first
   (defines the link targets every page below depends on).
2. Fan out the 27 file pages to parallel subagents in batches grouped
   by directory (`app/`×5, `anki/`×3, `render/`×7, `media/`×3, `ui/`×5,
   root×4), each given: the template, its source file(s), its
   architecture-page backlink target, and the sibling walkthrough-page
   paths to link for callers/callees.
3. Add the "Files in this module" backlink lines to the 6 existing
   `architecture/*.md` pages serially (small, avoids concurrent edits
   to the same files).
4. Build (`pnpm --dir site docs:build`) to catch dead links
   (`ignoreDeadLinks: false` already fails the build on these) and
   broken Mermaid syntax before merging.
