# Module split — execution status

**Paused 2026-09-02 by user request. Resume from here.**

Plan: `docs/superpowers/plans/2026-09-02-module-split.md`
Spec: `docs/plans/2026-09-02-module-split-design.md`
Method: superpowers:subagent-driven-development (fresh implementer per task, task
review after each, broad review at the end).

Worktree: `/home/ducbach/code/tanki/.worktrees/module-split`, branch `module-split`
Branch point: `f97ca65` on `main`
Branch tip: `b69d65a`
Working tree: clean

Detailed ledger, briefs, reports and review packages:
`.superpowers/sdd/2026-09-02-module-split/` — git-ignored, so it survives normal
work but **`git clean -fdx` would destroy it**. This file plus `git log` are the
durable record; the ledger is the detail.

## Progress

| Task | State | Commits |
|---|---|---|
| 1 — consolidate test support | **complete**, review clean | `1083b6e..0b4cf67` |
| 2 — snapshot harness + reference | **complete**, review clean after 2 fix rounds | `6f24b16..b7969a4` |
| 3 — extract `ui/text.rs` + `ui/chrome.rs` | **complete**, review clean after 1 fix round | `144668b..b73290f` |
| 4 — extract `picker.rs`, `done.rs`, `error.rs` | implemented and gate-verified; review in flight | `b69d65a` |
| 5 — extract `ui/review/` tree | not started | — |
| 6 — split `app/state.rs` into `app/state/` | not started | — |
| 7 — verify buffers, remove harness | not started | — |
| 8 — update the 19 doc files | not started | — |

## Resume here

Task 3's implementation is committed and all four gates pass, verified by the
controller independently of the implementer. Its **task review was dispatched and
then cancelled mid-flight** when work paused, so Task 3 is not complete: it is
mid-loop at the review step. Do not re-dispatch the Task 3 *implementer* — the
work is done. Re-dispatch the Task 3 *reviewer*.

The review package is already built and needs no regeneration:
`.superpowers/sdd/2026-09-02-module-split/review-package-task3-202653.md`
(range `144668b..340060b`, one commit). The reviewer also needs
`task-3-brief.md` and `task-3-report.md` from the same directory.

The review should specifically test one assertion the brief makes and the next
two tasks inherit: that exactly five items are shared across screens
(`cell_width`, `cut_to_cells`, `clamp_spans`, `framed`, `hint_line`) and that
`image_area_and_body`, `review_constraints`, `card_body`, `card_block`,
`COMPACT_ROWS`, `state_label` and `expand_rules` are review-only and were
correctly left in `draw.rs` for Task 5. If any of those seven is in fact called
from `draw_picker`, `draw_done` or `draw_error`, the boundary is wrong and Tasks
4 and 5 inherit the error.

After the review closes, continue with Tasks 4-8 as written.

## Gate commands (run all four after every task)

```bash
cd /home/ducbach/code/tanki/.worktrees/module-split
WS=/home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split

cargo test --lib 2>&1 | tail -2                        # expect 190 passed / 1 ignored
cargo clippy --all-targets --features live -- -D warnings

cargo test --lib -- --list 2>/dev/null | sed -n 's/^\(.*\): test$/\1/p' | sed 's/.*:://' \
  | sort | grep -v '^dump_screens$' > "$WS/names-chk.txt"
diff "$WS/test-names-baseline.txt" "$WS/names-chk.txt" && echo "NAMES IDENTICAL"

TANKI_SNAPSHOT=$WS/chk.txt cargo test --lib -- --ignored dump_screens 2>&1 | tail -1
cmp "$WS/screens-before.txt" "$WS/chk.txt" && echo "BUFFERS IDENTICAL"
```

`$WS/screens-before.txt` is the reference: 1660 lines, md5
`c3f351cd9db1a9f3a3421eb5c2f4c966`, pinning every cell of 10 app states at 4
terminal sizes — glyphs **and** per-cell styles (fg, bg, add-modifier),
run-length encoded. `$WS/test-names-baseline.txt` holds the 190 baseline test
leaf-names.

## Environment facts learned the hard way

These cost real time to discover; do not rediscover them.

1. **`/usr/bin/grep` is not GNU grep.** It is `pi-uu-grep 0.2.0`, and it differs
   in two ways that combine into a silent-wrong-answer trap:
   - Patterns are treated as **ERE**, so a BRE-style pattern with unescaped `(`
     `)` matches nothing. `grep -n '^#\[cfg(test)\]' src/app/state.rs` returns
     empty; `grep -nF '#[cfg(test)]'` and `grep -nE '^#\[cfg\(test\)\]'` both
     correctly return line 746.
   - It **exits 0 even when nothing matched**, so `grep ... || fallback` never
     fires and a shell loop cannot tell "no matches" from "pattern is wrong".
   Together these produced a completely wrong file-size survey early in this
   session: every file reported zero test lines because the `#[cfg(test)]`
   pattern silently matched nothing while reporting success. Use the built-in
   `grep` tool for any search whose answer you intend to rely on. Shell `grep` is
   fine for `-F` fixed strings in a pipeline (the gate commands use `grep -vF`).
2. **`read`/`grep`/`glob` resolve relative paths against the session directory
   `/home/ducbach/code/tanki`, not the worktree** — and that directory is a
   *different* working tree still holding the pre-refactor code. The same
   relative path `src/ui/draw.rs` is 2493 lines there and 1303 in the worktree.
   A Task 4 search for `progress_cells` silently answered from the parent file
   and looked as though the move had not happened. Always pass absolute worktree
   paths to those tools. Same failure class as fact 1: a wrong answer that
   reports success.
3. **Subagents get an isolated `/tmp`.** A file the controller writes to `/tmp`
   is invisible to an implementer and vice versa. All cross-task artifacts live
   in the workspace directory instead. The plan was corrected for this.
4. **`cargo clippy --all-targets` alone is not enough.** `tests/live.rs:3` is
   `#![cfg(feature = "live")]`, so without `--features live` clippy compiles it
   to an empty crate and never type-checks `use tanki::ui::draw;` (live.rs:10) or
   `tanki::run::preflight` (live.rs:14) — the two public paths the refactor must
   not move. Every gate passes the feature.
5. **Do not commit to `module-split` while an implementer is live.** Doing so
   once caused an implementer's `git commit --amend` to rewrite a controller
   commit into an orphan. It was detected and fully recovered, but the rule now
   is: plan edits happen before a dispatch or after its report, never during.
6. **`cargo fmt --check` is clean as of `427dc8f`** — but it was not for most of this
   project, and no gate runs it. Two offenders existed at the branch point:
   `src/app/state.rs`'s hand-wrapped `use` block, cleared by Task 6's split, and
   `src/ui/snapshot.rs:2`, deleted with the harness in Task 7. Verified: exit 0, zero
   output. Task 7's report and an earlier version of this list both asserted the tree
   was still dirty, citing a stale note rather than re-running a one-second check — a
   reminder that a recorded fact decays and that re-checking beats citing.

## Coverage retired by Task 7

Deleting `src/ui/snapshot.rs` was planned from the start and is not a defect, but it
permanently retires two things nothing else replaces. Both were only ever scaffolding,
and both are worth knowing before the next change to rendering:

- **Per-cell style coverage.** `style_row` was the only code in the repo that read
  `Cell::style()`'s fg/bg/add-modifier. The 190 surviving tests assert exclusively on
  symbols, via `testsupport::buffer_text`/`buffer_row`. So from `427dc8f` onward, a lost
  or swapped `Style` — `theme.dim` where `theme.key` belonged — renders identical glyphs
  and diffs clean everywhere. That is precisely the failure mode the harness was
  strengthened to catch, and it caught a real instance (a truecolour `Rgb(250, 179, 135)`
  on the `hard` grade that no test sees).
- **The non-zero `app.scroll` exercise.** `src/ui/review/mod.rs:160` threads
  `.scroll((app.scroll, 0))`, and the `review-back-scrolled` fixture state was the only
  thing anywhere that rendered a non-zero value. A future change that threads a literal
  `0` there would now leave all 190 tests green.

If rendering changes again, re-adding a style-aware whole-buffer fixture is cheap — the
harness is recoverable from git history at `427dc8f~1:src/ui/snapshot.rs`.

## Rulings made so far

Every decision taken on the user's behalf, in order. Each is recorded in the
ledger with its full rationale.

1. **`picker_app` dropped from Task 1's `state.rs` test import block** — no state
   test used it; it was `draw.rs`'s helper. Cost if wrong: none, a missing import
   is a compile error.
2. **Task 5's `review/mod.rs` test module imports `some_long_type_card` and
   `LONG_ANSWER`** — the plan lists that file's tests but omits its import block.
   Cost if wrong: none, a compile error.
3. **Task 7's smoke-test expectation corrected.** The plan said a run without Anki
   lands on the error screen. It does not: `run.rs:78` is `app.start()?` inside
   `event_loop`, propagated by `run()`, so the process exits with the message after
   restoring the terminal and never draws `Screen::Error`. The corrected
   expectation still rejects a panic, a hang, and a garbled terminal.
4. **All cross-task artifacts moved from `/tmp` into the workspace** — see
   environment fact 3. Cost if wrong: none, it is scratch.
5. **Every clippy gate gained `--features live`** — see environment fact 4. It is
   the only check that enforces the frozen public surface. Cost if wrong: none, it
   only adds coverage.
6. **The snapshot harness dumps per-cell styles, not just glyphs.** Raised by Task
   2's own implementer. `buffer_row` maps cells through `c.symbol()`, so a
   glyph-only reference diffs clean through a lost or swapped `Style` — and in
   tanki the colours *are* the rendering. Validated immediately: the strengthened
   reference pinned a truecolour `Rgb(250, 179, 135)` on the `hard` grade that none
   of the 47 render tests can see. Cost if wrong: a larger reference file.
7. **Task 2's three Minor findings deliberately excluded from its fix round** —
   the file is deleted in Task 7, so hardening throwaway scaffolding buys nothing.
   Cost if wrong: an ad-hoc harness run on another machine panics unhelpfully.
8. **Three plan-text defects fixed in the plan rather than left to implementers:**
   the harness's own comment named the wrong deletion task (and the wrong number
   had already propagated into the code); Task 7's final name-list gate filtered
   out `dump_screens`, so a harness surviving deletion would have passed the check
   meant to catch it; Task 3's target `mod.rs` listing disagreed with Task 2's
   committed order. Cost if wrong: none, internal consistency only.
9. **The controller stops committing to the branch while an implementer is live**
   — see environment fact 5. Cost if wrong: none.
10. **Plan staleness from Task 2's two fix rounds closed.** The load-bearing part:
    the prose fix for the deletion-task error had not reached the fenced code
    block, so a future verbatim re-derivation would have reintroduced the finding
    the fix round just closed. Also closed the "a clock diff is just a flake,
    re-run it" loophole in Tasks 5 and 7, which no longer holds now that
    `Screen::Done`'s baked elapsed string is pinned at its call site. Cost if
    wrong: documentation only.
11. **The whole-buffer diff runs after Tasks 3 and 4 too**, not only at Task 5 and
    Task 7 as the plan had it. The reference exists from Task 2 onward, so a diff
    after Task 3 names Task 3 instead of leaving three extractions to bisect.
    Cost if wrong: none, one command per task.

## Deferred minor findings (for the final whole-branch review to triage)

- `src/app/fake.rs:198-215` — `app_with_decks` and `app_with_config` each carry
  their own copy of the `FakeClient::new`/`App::new`/`expect`/`start` body; a
  `(decks, queue, config)` core would collapse both. Plan-prescribed shape.
- `src/app/fake.rs:4` — `FieldValue` now imported bare while the pre-existing
  sites at `:67` and `:91` still spell `crate::anki::FieldValue`.
- `src/ui/snapshot.rs:43-48` — style runs joined with a single space while the
  keys themselves contain spaces (`mod=BOLD | UNDERLINED`, `fg=Some(Rgb(0, 0, 0))`).
  Dies with the file at Task 7.
- `src/ui/snapshot.rs:96` — the image pane pins one title-arbitration outcome and
  one encoded cell. Dies with the file at Task 7.
- `src/ui/snapshot.rs:127-131` — fallback write path is a machine-specific
  absolute path with a bare `unwrap()`. Dies with the file at Task 7.
- `src/ui/snapshot.rs:134` — the `Screen::Done` pin is an `if let`, so it would
  degrade to a silent no-op if the fixture stopped ending in `Screen::Done`.
  Correct today. Dies with the file at Task 7.
