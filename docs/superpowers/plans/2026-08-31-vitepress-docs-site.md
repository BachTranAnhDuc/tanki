# tanki VitePress Docs Site Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stand up a VitePress + Mermaid documentation site under `site/`, populated with architecture and code-flow docs for tanki, and publish it to GitHub Pages via CI.

**Architecture:** A standalone VitePress project rooted at `site/` (separate from the existing `docs/` skill-system directory), one Markdown page per subsystem/flow, Mermaid diagrams rendered client-side via `vitepress-plugin-mermaid`. Content is hand-authored from the real source (`src/`), not generated.

**Tech Stack:** VitePress 1.6.4, vitepress-plugin-mermaid 2.0.17, mermaid 11.17.2, pnpm 10, Node 20 (CI) / whatever is on `PATH` locally (verified: v24.13.1), GitHub Actions (`actions/deploy-pages`).

**Spec:** `docs/plans/2026-08-31-vitepress-docs-design.md`

## Global Constraints

- Package manager: **pnpm** only (no npm/yarn lockfiles).
- VitePress site root: `site/` (top-level, sibling to `docs/` — never inside `docs/`, which holds unrelated skill-system content).
- Deploy target: **GitHub Pages**, `base: '/tanki/'` (repo slug: `BachTranAnhDuc/tanki`).
- Every content page's prose and diagrams must be grounded in source actually read (file/line citations in this plan) — no invented APIs, no guessed behavior.
- `pnpm --dir site docs:build` must succeed (VitePress's default `ignoreDeadLinks: false` fails the build on any dead internal link) after every task that touches `site/`.
- Work happens in the worktree at `.worktrees/vitepress-docs` (branch `vitepress-docs`), already created with a clean `cargo build`/`cargo test` baseline.
- Commit after every task; use the repo's existing Conventional Commits style (`feat(...)`, `docs: ...`).

---

### Task 1: Scaffold the VitePress site, Mermaid plugin, and full page skeleton

**Files:**
- Create: `site/package.json`
- Create: `site/.vitepress/config.ts`
- Create: `site/index.md`
- Create: `site/guide/getting-started.md` (stub)
- Create: `site/guide/configuration.md` (stub)
- Create: `site/architecture/overview.md` (stub, carries the Mermaid smoke test)
- Create: `site/architecture/event-loop.md` (stub)
- Create: `site/architecture/app-state.md` (stub)
- Create: `site/architecture/rendering-pipeline.md` (stub)
- Create: `site/architecture/anki-client.md` (stub)
- Create: `site/architecture/media.md` (stub)
- Create: `site/flows/review-session.md` (stub)
- Create: `site/flows/type-answer.md` (stub)
- Create: `site/flows/error-retry.md` (stub)
- Create: `site/contributing/dev-setup.md` (stub)
- Create: `site/contributing/adding-a-screen.md` (stub)
- Modify: `.gitignore`

**Interfaces:**
- Produces: the full VitePress nav/sidebar in `site/.vitepress/config.ts`, referencing every path above by its final route (`/guide/getting-started`, `/architecture/overview`, etc.) — every later task replaces one stub's *content* in place; **no task adds, removes, or renames a route**.
- Produces: `pnpm --dir site docs:build` and `pnpm --dir site docs:dev` as the two commands every later task's verification step uses.

- [ ] **Step 1: Add build artifacts to `.gitignore`**

Append to `.gitignore` (currently `/target` and `.worktrees/`):

```
site/node_modules
site/.vitepress/cache
site/.vitepress/dist
```

- [ ] **Step 2: Create `site/package.json`**

```json
{
  "name": "tanki-docs",
  "private": true,
  "type": "module",
  "packageManager": "pnpm@10.29.3",
  "scripts": {
    "docs:dev": "vitepress dev .",
    "docs:build": "vitepress build .",
    "docs:preview": "vitepress preview ."
  },
  "devDependencies": {
    "mermaid": "^11.17.2",
    "vitepress": "^1.6.4",
    "vitepress-plugin-mermaid": "^2.0.17"
  }
}
```

- [ ] **Step 3: Install dependencies**

Run: `pnpm --dir site install`
Expected: succeeds, creates `site/node_modules/` and `site/pnpm-lock.yaml`. Commit `site/pnpm-lock.yaml`.

- [ ] **Step 4: Create `site/.vitepress/config.ts`**

```ts
import { defineConfig } from 'vitepress'
import { withMermaid } from 'vitepress-plugin-mermaid'

export default withMermaid(
  defineConfig({
    title: 'tanki',
    description: 'Architecture and contributor docs for the tanki terminal Anki reviewer',
    base: '/tanki/',
    themeConfig: {
      nav: [
        { text: 'Guide', link: '/guide/getting-started' },
        { text: 'Architecture', link: '/architecture/overview' },
        { text: 'Flows', link: '/flows/review-session' },
        { text: 'Contributing', link: '/contributing/dev-setup' },
      ],
      sidebar: {
        '/guide/': [
          {
            text: 'Guide',
            items: [
              { text: 'Getting started', link: '/guide/getting-started' },
              { text: 'Configuration', link: '/guide/configuration' },
            ],
          },
        ],
        '/architecture/': [
          {
            text: 'Architecture',
            items: [
              { text: 'Overview', link: '/architecture/overview' },
              { text: 'Event loop', link: '/architecture/event-loop' },
              { text: 'App state', link: '/architecture/app-state' },
              { text: 'Rendering pipeline', link: '/architecture/rendering-pipeline' },
              { text: 'Anki client', link: '/architecture/anki-client' },
              { text: 'Media', link: '/architecture/media' },
            ],
          },
        ],
        '/flows/': [
          {
            text: 'Flows',
            items: [
              { text: 'Review session', link: '/flows/review-session' },
              { text: 'Type answer', link: '/flows/type-answer' },
              { text: 'Error & retry', link: '/flows/error-retry' },
            ],
          },
        ],
        '/contributing/': [
          {
            text: 'Contributing',
            items: [
              { text: 'Dev setup', link: '/contributing/dev-setup' },
              { text: 'Adding a screen', link: '/contributing/adding-a-screen' },
            ],
          },
        ],
      },
      socialLinks: [
        { icon: 'github', link: 'https://github.com/BachTranAnhDuc/tanki' },
      ],
    },
  }),
)
```

- [ ] **Step 5: Create `site/index.md` (final content — home page, no dependency on other pages' content)**

```md
---
layout: home
hero:
  name: tanki
  text: Terminal reviewer for Anki
  tagline: Architecture and contributor docs — how the app is built and how a review session flows end to end.
  actions:
    - theme: brand
      text: Get started
      link: /guide/getting-started
    - theme: alt
      text: How it works
      link: /architecture/overview
    - theme: alt
      text: Contribute
      link: /contributing/dev-setup
features:
  - title: Driven by AnkiConnect
    details: tanki never touches Anki's database directly — every read and grade goes through the AnkiConnect HTTP API, so scheduling stays exactly what desktop Anki would do.
  - title: One state machine
    details: The whole UI is four Screen variants — Picker, Review, Done, Error — walked by a single event loop in run.rs.
  - title: Terminal-native rendering
    details: Card HTML renders through a CSS-class-to-terminal-style table; images use the kitty graphics protocol where available.
---
```

- [ ] **Step 6: Create the 13 stub pages**

Each stub is one heading plus one placeholder line, so the build succeeds and every nav/sidebar link resolves. `site/architecture/overview.md` additionally carries a throwaway Mermaid block as the plugin smoke test (replaced with the real diagram in Task 4).

`site/guide/getting-started.md`:
```md
# Getting started

Content pending.
```

`site/guide/configuration.md`:
```md
# Configuration

Content pending.
```

`site/architecture/overview.md`:
```md
# Architecture overview

Content pending.

```mermaid
graph TD
    A[placeholder] --> B[mermaid smoke test]
```
```

`site/architecture/event-loop.md`:
```md
# Event loop

Content pending.
```

`site/architecture/app-state.md`:
```md
# App state

Content pending.
```

`site/architecture/rendering-pipeline.md`:
```md
# Rendering pipeline

Content pending.
```

`site/architecture/anki-client.md`:
```md
# Anki client

Content pending.
```

`site/architecture/media.md`:
```md
# Media

Content pending.
```

`site/flows/review-session.md`:
```md
# Flow: a review session

Content pending.
```

`site/flows/type-answer.md`:
```md
# Flow: type-in-the-answer

Content pending.
```

`site/flows/error-retry.md`:
```md
# Flow: error and retry

Content pending.
```

`site/contributing/dev-setup.md`:
```md
# Dev setup

Content pending.
```

`site/contributing/adding-a-screen.md`:
```md
# Walkthrough: adding a screen

Content pending.
```

- [ ] **Step 7: Verify the build and the Mermaid smoke test**

Run: `pnpm --dir site docs:build`
Expected: exits 0, `site/.vitepress/dist/` produced, no dead-link errors (every nav/sidebar route above resolves to a real file).

Run: `pnpm --dir site docs:dev` (start), open the printed local URL, confirm `/architecture/overview` renders the placeholder Mermaid diagram as an actual SVG graph (two boxes, one arrow) — not a raw code block. Stop the dev server after confirming.

- [ ] **Step 8: Commit**

```bash
git add .gitignore site/
git commit -m "feat(docs): scaffold vitepress site with mermaid and full nav skeleton"
```

---

### Task 2: Write `guide/getting-started.md`

**Files:**
- Modify: `site/guide/getting-started.md`

**Interfaces:**
- Consumes: nothing from other pages (may link forward to `/architecture/overview` and `/guide/configuration`, both already routable per Task 1).

- [ ] **Step 1: Replace the stub with final content**, sourced from `README.md:1-27`:

```md
# Getting started

tanki is a terminal reviewer for Anki. It drives Anki's own scheduler
through the [AnkiConnect](https://ankiweb.net/shared/info/2055492159)
add-on, so every grade syncs exactly as it would from the desktop app.

## Requirements

- Anki running with the AnkiConnect add-on listening on `:8765`.
- [`mpv`](https://mpv.io/) on `PATH` for audio playback.
- A terminal supporting the kitty graphics protocol (kitty, ghostty) for
  full-resolution inline images. Other terminals fall back to a
  built-in half-block protocol, at lower resolution.

## Install

```sh
cargo install --path .
```

## Run

```sh
tanki
```

The picker lists your decks as a tree with three right-aligned count
columns — `new`, `lrn`, `due` — and a `✓` on any deck with nothing left
due. See [Architecture overview](/architecture/overview) for how the
picker, review screen, and summary fit together, or
[Configuration](/guide/configuration) to customize keybindings and
card styling.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/guide/getting-started.md
git commit -m "docs: write getting-started guide page"
```

---

### Task 3: Write `guide/configuration.md`

**Files:**
- Modify: `site/guide/configuration.md`

**Interfaces:**
- Consumes: nothing. Links forward to `/architecture/rendering-pipeline` (routable from Task 1).

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/config.rs:7-44,110-127` and `config.example.toml`:

```md
# Configuration

tanki reads `~/.config/tanki/config.toml`; copy
[`config.example.toml`](https://github.com/BachTranAnhDuc/tanki/blob/main/config.example.toml)
as a starting point. Every field is optional — anything you omit keeps
its default from `Config::default()` (`src/config.rs`).

## Top-level fields

| Field | Type | Default | Meaning |
|---|---|---|---|
| `anki_url` | string | `http://127.0.0.1:8765` | AnkiConnect endpoint |
| `autoplay` | bool | `true` | Play a card's audio automatically |
| `default_code_language` | string | `"JavaScript"` | Fallback syntax-highlighting language for `<code>` blocks with no language hint |

## `[keys]`

Each entry is a list of key strings (`"space"`, `"1"`, `"u"`,
`"ctrl-z"`) bound to one `Action` (`src/config.rs`'s `Action` enum):
`Reveal`, `Grade(1..=4)` (`again`/`hard`/`good`/`easy`), `Replay`,
`Undo`, `Suspend`, `Quit`, `ScrollUp`, `ScrollDown`, `Expand` /
`Collapse` (picker only), `Back`. Defaults live in `Keymap::default()`
and match `config.example.toml`.

## `[type]`

Controls type-in-the-answer comparison (`{{type:Field}}` /
`{{type:cloze:Field}}` cards):

- `ignore_case` (bool, default `false`)
- `ignore_whitespace` (bool, default `false`)

## `[styles."<class>"]`

Retunes the CSS-class-to-terminal-style table card HTML renders
through — see [Rendering pipeline](/architecture/rendering-pipeline).
Per class: `fg` (colour name or `#rrggbb`), `bold`/`italic`/`dim`/
`underline`, `uppercase`, `prefix`/`suffix` (literal text around the
content), `hidden` (drop the element and its contents). This table
covers card HTML only — the interface's own colours (`question`/
`answer` states, queue counts, grades) are compiled defaults.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/guide/configuration.md
git commit -m "docs: write configuration guide page"
```

---

### Task 4: Write `architecture/overview.md` (replaces the Mermaid smoke test)

**Files:**
- Modify: `site/architecture/overview.md`

**Interfaces:**
- Consumes: nothing. Links forward to every other `/architecture/*` page (all routable from Task 1).

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/lib.rs:1-8` and each module's top-of-file doc comment (`src/app/mod.rs:1`, `src/anki/mod.rs`, `src/render/mod.rs:1`, `src/ui/mod.rs:1`, `src/media/mod.rs:1`):

```md
# Architecture overview

tanki is organized as one state-owning module (`app`) plus three
service modules it calls out to, driven by a thin entry point and
rendered by a fourth, read-only module:

```mermaid
graph TD
    main[main.rs] --> run[run::run]
    run -->|owns terminal + event loop| app[app::App]
    app -->|AnkiConnect HTTP| anki[anki::AnkiClient]
    app -->|card HTML → styled text| render[render::*]
    app -->|images / audio| media[media::*]
    run -->|every frame| ui[ui::draw]
    ui -->|reads| app
```

`src/lib.rs` declares the module list this diagram follows:

```rust
pub mod anki;
pub mod app;
pub mod config;
pub mod error;
pub mod media;
pub mod render;
pub mod run;
pub mod ui;
```

- **`run`** (`src/run.rs`) — process entry: AnkiConnect preflight,
  terminal setup/teardown, the event loop. See
  [Event loop](/architecture/event-loop).
- **`app`** (`src/app/`) — the `App<C: AnkiClient>` struct and the
  `Screen` state machine (`Picker`/`Review`/`Done`/`Error`). See
  [App state](/architecture/app-state).
- **`anki`** (`src/anki/`) — the `AnkiClient` trait and its HTTP
  implementation. See [Anki client](/architecture/anki-client).
- **`render`** (`src/render/`) — turns a card's HTML into styled
  `ratatui` text. See
  [Rendering pipeline](/architecture/rendering-pipeline).
- **`media`** (`src/media/`) — resolves image and audio files
  referenced from card HTML. See [Media](/architecture/media).
- **`ui`** (`src/ui/`) — the single `draw(frame, app)` function; reads
  `App` state, never mutates it.
- **`config`** (`src/config.rs`) — `Config`, `Keymap`, `Action`: loads
  `~/.config/tanki/config.toml` and maps key events to actions.
- **`error`** (`src/error.rs`) — the crate-wide `Error` enum
  (`thiserror`) and `Result<T>` alias.

`app` is the only module that depends on all three services
(`anki`, `render`, `media`); `render` and `media` do not depend on
`app`, `anki`, or each other, which keeps card HTML → styled text
and file resolution testable in isolation (see e.g.
`render::html::render_side`'s and `media::images::load_image`'s own
`#[cfg(test)]` modules).
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

Run: `pnpm --dir site docs:dev`, open `/architecture/overview`, confirm the module-map diagram renders as a graph (6 boxes, labelled arrows), not a raw code block. Stop the dev server after confirming.

- [ ] **Step 3: Commit**

```bash
git add site/architecture/overview.md
git commit -m "docs: write architecture overview page"
```

---

### Task 5: Write `architecture/event-loop.md`

**Files:**
- Modify: `site/architecture/event-loop.md`

**Interfaces:**
- Consumes: nothing. Links forward to `/architecture/media`.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/run.rs:1-106` (read in full this session):

```md
# Event loop

`src/run.rs` owns the process from start to terminal teardown.

```mermaid
sequenceDiagram
    participant M as main.rs
    participant R as run::run
    participant AC as AnkiClient
    participant P as ratatui_image::Picker
    participant A as App
    participant T as Terminal (crossterm)

    M->>R: run()
    R->>AC: version()
    R->>AC: media_dir()
    Note over R,AC: preflight() — fails fast if AnkiConnect<br/>is unreachable or too old (< v6)
    R->>P: from_query_stdio()
    Note over R,P: detects the terminal graphics protocol<br/>before entering the alt screen
    R->>T: enable_raw_mode / EnterAlternateScreen
    R->>A: App::new(client, config, media_dir)
    loop event_loop
        T-->>R: crossterm::event::read()
        R->>R: Config::keys lookup → Action
        R->>A: handle the Action (e.g. reveal, grade, back)
        R->>A: draw(frame, app)  (ui::draw)
    end
    R->>T: disable_raw_mode / LeaveAlternateScreen
```

`preflight` (`run.rs`) rejects an AnkiConnect version below 6 before
any terminal state changes, so a misconfigured Anki never leaves the
terminal in raw mode. A panic hook installed in `run()` restores the
terminal (`disable_raw_mode`, `LeaveAlternateScreen`) even on panic —
without it, a crash mid-review would leave the user's shell in the
alternate screen buffer with echo off.

`is_ctrl_c` is checked ahead of the normal keymap lookup in
`event_loop`: Ctrl-C must quit even while typing an answer, where
every other printable key is captured as literal input text rather
than looked up as a binding.

`Picker::from_query_stdio()` (from `ratatui-image`) runs once, before
`enable_raw_mode`, because protocol detection needs to write an escape
sequence to stdout and read a reply — something the alternate screen
setup would otherwise have to coordinate with. Its result is `app.picker`,
consumed later by [Media](/architecture/media) for image rendering.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/architecture/event-loop.md
git commit -m "docs: write event loop architecture page"
```

---

### Task 6: Write `architecture/app-state.md`

**Files:**
- Modify: `site/architecture/app-state.md`

**Interfaces:**
- Consumes: nothing. Links forward to `/flows/review-session`.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/app/state.rs:1-121` (Screen enum, App struct, and their doc comments, read in full this session):

```md
# App state

`src/app/state.rs` defines `Screen`, the enum the whole UI is drawn
from, and `App<C: AnkiClient>`, which owns it plus session bookkeeping
(`reviewed`, `grades`, `started`, `last_ease`, …).

```mermaid
stateDiagram-v2
    [*] --> Picker
    Picker --> Review: space (start review)
    Review --> Review: reveal (space/enter) — Side::Front → Back
    Review --> Review: grade (1-4) — next card
    Review --> Review: suspend (s) — next card, no grade recorded
    Review --> Review: undo (u) — rolls back last grade's tally
    Review --> Done: grade/suspend exhausts the queue
    Review --> Picker: back (esc) — saved_picker restored
    Picker --> Picker: expand/collapse (l/h) — tree shape only
    Done --> Picker: back (esc)
    Picker --> [*]: quit (q)
    Picker --> Error: AnkiConnect call fails
    Review --> Error: AnkiConnect call fails
    Error --> Picker: back (esc) or retry (r)
    Error --> [*]: quit (q)
```

`Screen` (from `src/app/state.rs`):

```rust
pub enum Screen {
    Picker { tree: DeckTree, selected: usize },
    Review {
        card: CurrentCard,
        side: Side,
        front: RenderedSide,
        back: Option<RenderedSide>,
        type_answer: Option<TypeAnswerState>,
    },
    Done { reviewed: u32, elapsed: String, grades: [u32; 4] },
    Error { message: String },
}
```

Notes, from the struct's own doc comments:

- `App::last_ease: Option<u8>` remembers only the ease *this session*
  recorded last, so `u` (undo) can decrement `App::grades` without
  double-counting. `guiUndo` reaches Anki's whole history, so a stray
  undo with nothing of ours left to roll back is a no-op on the tally.
- `App::saved_picker: Option<(Vec<String>, usize)>` is the picker's
  expanded-path list and selected row, restored on `esc` from Review —
  the picker's shape survives a review session, it isn't rebuilt from
  scratch.
- `App::session_total` / `queue_new` / `queue_learn` / `queue_review`
  are a snapshot from the `DeckStat` rows fetched when the session
  started (see [Anki client](/architecture/anki-client)) — they do not
  tick down as cards are graded.
- Retry from the `Error` screen tears down state the same way `Back`
  does (current card and the session's counts/clock are dropped),
  landing on the picker rather than resuming — an error raised
  mid-review is not resumable.

See [Review session](/flows/review-session) for the AnkiConnect calls
behind each transition.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

Run: `pnpm --dir site docs:dev`, open `/architecture/app-state`, confirm the state diagram renders (four main states, labelled transitions). Stop the dev server after confirming.

- [ ] **Step 3: Commit**

```bash
git add site/architecture/app-state.md
git commit -m "docs: write app state architecture page"
```

---

### Task 7: Write `architecture/rendering-pipeline.md`

**Files:**
- Modify: `site/architecture/rendering-pipeline.md`

**Interfaces:**
- Consumes: nothing. Links forward to `/guide/configuration` and `/architecture/media`.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/render/mod.rs`, `src/render/html.rs:1-79`, `src/render/media_refs.rs:1-25`, `src/render/typeans.rs:1-25` (all read this session):

```md
# Rendering pipeline

Card HTML becomes terminal output through one pipeline, independent of
the `app`/`anki` state machine — `render::html::render_side` and
`media::images::load_image` are both directly unit-tested against raw
HTML strings, with no `App` or AnkiConnect involved.

```mermaid
flowchart LR
    html[Card HTML<br/>from CurrentCard] --> rs[render::html::render_side]
    cm[render::class_style::ClassMap] --> rs
    hl[render::code::Highlighter] --> rs
    th[render::theme::Theme] --> rs
    rs --> out["RenderedSide { text, images, audio }"]
    out --> draw[ui::draw::draw]
    draw --> term[ratatui Terminal]

    html --> mr[render::media_refs::extract_images / extract_audio]
    mr --> li[media::images::load_image]
    mr --> ap[media::audio::AudioPlayer]
    li --> img[ratatui-image StatefulProtocol]
    img --> draw
```

- **`render::html::render_side`** (`src/render/html.rs`) walks the
  card's HTML DOM (via `scraper`) and builds a `ratatui::text::Text`
  through a small `Ctx` accumulator (`lines`, `current`, `upper`
  depth for nested `uppercase` classes). Whitespace collapses across
  inline element boundaries, not just within one text node — a chip's
  trailing space followed by a line break must not double up.
- **`ClassMap`** (`src/render/class_style.rs`) is the CSS-class → style
  table `[styles."<class>"]` in `config.toml` extends (see
  [Configuration](/guide/configuration)): `fg`, `bold`/`italic`/`dim`/
  `underline`, `uppercase`, `prefix`/`suffix`, `hidden`, `block`.
- **`Highlighter`** (`src/render/code.rs`) syntax-highlights `<code>`
  blocks, falling back to `Config::default_code_language` when no
  language hint is present.
- **`media_refs::extract_images`/`extract_audio`** (`src/render/media_refs.rs`)
  run a second, regex-based pass over the same raw HTML — `<img src=…>`,
  `[sound:…]` tokens, and replay-button `data-file`/`src` attributes
  (deduped when both mechanisms name the same file) — independent of
  the DOM walk, since neither needs element nesting.
- **`RULE_SENTINEL`** is a placeholder `Line` `render_side` emits for
  `<hr>`/`.divider`; `ui::draw` expands it to a full-width rule once it
  knows the body's actual column width, which the renderer cannot know
  in isolation.

See [Media](/architecture/media) for what happens to the `images`/
`audio` filename lists after extraction.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

Run: `pnpm --dir site docs:dev`, open `/architecture/rendering-pipeline`, confirm the flowchart renders. Stop the dev server after confirming.

- [ ] **Step 3: Commit**

```bash
git add site/architecture/rendering-pipeline.md
git commit -m "docs: write rendering pipeline architecture page"
```

---

### Task 8: Write `architecture/anki-client.md`

**Files:**
- Modify: `site/architecture/anki-client.md`

**Interfaces:**
- Consumes: nothing. Links forward to `/flows/type-answer`.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/anki/client.rs:1-179` and `src/app/fake.rs:1-26` (both read this session):

```md
# Anki client

`src/anki/client.rs` defines `AnkiClient`, the trait every AnkiConnect
call goes through, plus `HttpAnkiClient`, its `ureq`-backed
implementation. Tests use a scripted `FakeClient`
(`src/app/fake.rs`, `#[cfg(test)]` only) instead of a real
AnkiConnect server.

| `AnkiClient` method | AnkiConnect action | Called from |
|---|---|---|
| `version()` | `version` | `run::preflight` |
| `media_dir()` | `getMediaDirPath` | `run::preflight` |
| `deck_stats()` | `deckNamesAndIds` + `getDeckStats` | picker load |
| `gui_deck_review(name)` | `guiDeckReview` | starting a session |
| `gui_current_card()` | `guiCurrentCard` | fetching the card in view |
| `wait_for_current_card()` | (polls `gui_current_card`) | starting a session / advancing |
| `gui_show_answer()` | `guiShowAnswer` | reveal |
| `gui_answer_card(ease)` | `guiAnswerCard` | grading |
| `gui_undo()` | `guiUndo` | undo |
| `cards_info(card_ids)` | `cardsInfo` | resolving a cloze card's ordinal |
| `gui_deck_browser()` | `guiDeckBrowser` | returning to the picker |
| `suspend(card_ids)` | `suspend` | suspend |

## Notable behaviour

- **`deck_stats`** double round-trips: `getDeckStats` reports each
  deck's own short name, but `guiDeckReview` and the picker's tree
  need the fully qualified `Parent::Child` path, so `deck_stats` cross-
  references `deckNamesAndIds` by deck id to recover it.
- **`gui_current_card`** maps AnkiConnect's `"Gui review is not
  currently active."` error to `Ok(None)` rather than propagating it —
  that message means the reviewer has no active card (e.g. right after
  `guiDeckReview` on a deck whose due cards are all daily-limit-capped),
  not a failure.
- **`wait_for_current_card`** polls `gui_current_card` — 25ms steps, a
  500ms budget — because Anki fetches the first card asynchronously
  after `guiDeckReview` returns `true`; a warm reviewer returns on the
  first poll with no sleep. The retry loop (`poll_current_card`) is
  factored out so it's unit-testable without real HTTP or long sleeps.
- **`cards_info`** is called only for `{{type:cloze:Field}}` cards,
  never eagerly — see [Type answer](/flows/type-answer).
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/architecture/anki-client.md
git commit -m "docs: write anki client architecture page"
```

---

### Task 9: Write `architecture/media.md`

**Files:**
- Modify: `site/architecture/media.md`

**Interfaces:**
- Consumes: nothing.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/media/images.rs` and `src/media/audio.rs` (both read in full this session), plus `src/run.rs:41` for `Picker::from_query_stdio`:

```md
# Media

`src/media/` resolves the filenames `render::media_refs` extracts from
card HTML into playable/drawable media, against Anki's media
directory (from `AnkiClient::media_dir`).

## Images (`media/images.rs`)

```mermaid
flowchart TD
    fn["load_image(media_dir, filename)"] --> exists{file exists?}
    exists -->|no| err[Error::Media]
    exists -->|yes| svg{".svg"?}
    svg -->|yes| rasterize[rasterize_svg via resvg/usvg]
    svg -->|no| decode["image crate decode"]
    rasterize --> img[DynamicImage]
    decode --> img
```

`.svg` media is rasterized rather than decoded — Anki templates use
SVGs for e.g. diagrams that need real vector rendering at the terminal
cell's pixel size. `rasterize_svg` parses with `usvg`, renders to a
`tiny_skia::Pixmap`, and converts to `image::RgbaImage`. Font
enumeration for SVG text (`usvg::fontdb::Database`) is expensive, so
`shared_fontdb()` loads it once into a `OnceLock` and every
rasterization reuses it — `load_image` runs on the review hot path
(`enter_front`/`reveal`), not once at startup.

The resulting `DynamicImage`, together with the `Picker` from
`ratatui_image::picker::Picker::from_query_stdio()` (detected in
`run::run` before the alternate screen), becomes a
`ratatui_image::protocol::StatefulProtocol` stored on `App::image`,
labelled via `image_pane_label` (`app/state.rs`) with the graphics
protocol and the image's true pixel size — measured before the
protocol resizes it to fit the cell grid.

## Audio (`media/audio.rs`)

`AudioPlayer` wraps a single background `mpv` subprocess:
`play(path)` stops any clip already playing, then spawns
`mpv --no-video --really-quiet --no-terminal <path>` (`mpv_args`) with
all three standard streams silenced. `play_all(dir, files)` is
best-effort: it plays only the first file in the list, resolved
against `dir`, and swallows errors (e.g. `mpv` missing from `PATH`)
rather than surfacing them — a missing player must not block review.
Dropping `AudioPlayer` stops playback, so switching cards (or quitting)
never leaves a clip running.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/architecture/media.md
git commit -m "docs: write media architecture page"
```

---

### Task 10: Write `flows/review-session.md`

**Files:**
- Modify: `site/flows/review-session.md`

**Interfaces:**
- Consumes: nothing.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/app/state.rs` (full read this session) and `src/anki/client.rs:93-179`:

```md
# Flow: a review session

From picking a deck to a card being graded — every AnkiConnect call
in order.

```mermaid
sequenceDiagram
    participant U as User
    participant A as App
    participant AC as AnkiConnect
    participant R as render::html

    U->>A: space on a deck row (Picker)
    A->>AC: deckNamesAndIds + getDeckStats
    Note over A: session_total / queue_new / queue_learn /<br/>queue_review snapshot taken here
    A->>AC: guiDeckReview(name)
    A->>AC: guiCurrentCard (polled via wait_for_current_card)
    AC-->>A: CurrentCard
    A->>R: render_side(card.question)
    R-->>A: RenderedSide (front)
    Note over A: Screen::Review { side: Front, front, back: None, … }

    U->>A: reveal (space/enter)
    A->>AC: guiShowAnswer
    A->>R: render_side(card.answer)
    R-->>A: RenderedSide (back)
    Note over A: side: Back

    U->>A: grade (1-4)
    A->>AC: guiAnswerCard(ease)
    A->>A: grades[ease-1] += 1, last_ease = Some(ease), reviewed += 1
    A->>AC: guiCurrentCard (next card, or none)
    alt another card
        A->>R: render_side(next card)
        Note over A: back to Front, next card
    else queue exhausted
        Note over A: Screen::Done { reviewed, elapsed, grades }
    end
```

`s` (suspend) takes the same "advance to next card" branch as grading,
via `AnkiClient::suspend`, but skips `guiAnswerCard` and the
`grades`/`last_ease` bookkeeping entirely — a suspended card is not
counted as answered, which is why the summary's grade percentages can
add up to less than 100% after one. `u` (undo) calls `guiUndo` and, if
`last_ease` is `Some`, decrements that ease's tally and clears
`last_ease` — a second `u` in a row has nothing left of ours to roll
back.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

Run: `pnpm --dir site docs:dev`, open `/flows/review-session`, confirm the sequence diagram renders with all four participants and the `alt`/`else` branch. Stop the dev server after confirming.

- [ ] **Step 3: Commit**

```bash
git add site/flows/review-session.md
git commit -m "docs: write review session flow page"
```

---

### Task 11: Write `flows/type-answer.md`

**Files:**
- Modify: `site/flows/type-answer.md`

**Interfaces:**
- Consumes: nothing. Links to `/guide/configuration`.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/render/typeans.rs:1-84` and `src/app/state.rs:676-721` (`build_type_answer`, read this session):

```md
# Flow: type-in-the-answer

Cards using Anki's `{{type:Field}}` (or `{{type:cloze:Field}}`)
templates get an input row instead of a plain reveal.

```mermaid
sequenceDiagram
    participant A as App
    participant TA as render::typeans
    participant AC as AnkiConnect

    Note over A: card front HTML contains [[type:Field]]<br/>or [[type:cloze:Field]]
    A->>TA: parse_type_field(html)
    TA-->>A: (TypeField { name, cloze }, html with token stripped)
    alt cloze
        A->>AC: cards_info([card_id])  (lazy — only for cloze)
        AC-->>A: ordinal
        A->>TA: cloze_expected(field_value, ord)
        Note over TA: joins every {{cN::…}} deletion whose<br/>number is ord+1
    else plain type field
        A->>TA: expected_answer(field_value)
        Note over TA: strips [sound:…], strips HTML tags,<br/>decodes entities, trims
    end
    TA-->>A: expected text, or None (unsupported → plain reveal)
    Note over A: TypeAnswerState { expected, unsupported: None }

    Note over A: user types into the input row (space types<br/>a literal space, it does not reveal)
    A->>AC: guiShowAnswer  (enter checks the answer)
    A->>TA: TypeComparison::compare(typed, expected, CompareOpts)
    TA-->>A: Vec<DiffSpan> { kind: Equal|Insert|Delete, text }
    Note over A: back side renders the diff — one row when<br/>both fit, "you"/"ans" stacked on two when not
```

`build_type_answer` (`src/app/state.rs`) is where this starts: it
inspects the front HTML for the `[[type:…]]` token and returns both
the HTML to render (token stripped) and the optional
`TypeAnswerState`. `unsupported: Some(note)` — a cloze ordinal that
couldn't be resolved, or a token naming a field the note doesn't carry
— degrades that one card to a plain reveal instead of failing the
session; `ord` is evaluated lazily via a closure so non-cloze cards
never pay the `cardsInfo` round-trip.

`CompareOpts` (`src/render/typeans.rs`) carries `ignore_case`/
`ignore_whitespace` from `[type]` in `config.toml` — see
[Configuration](/guide/configuration). Diffing itself uses the
`similar` crate's `TextDiff`, mapped from `ChangeTag` to tanki's own
`DiffKind`.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/flows/type-answer.md
git commit -m "docs: write type-answer flow page"
```

---

### Task 12: Write `flows/error-retry.md`

**Files:**
- Modify: `site/flows/error-retry.md`

**Interfaces:**
- Consumes: nothing.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/error.rs` (full read this session) and `src/main.rs`:

```md
# Flow: error and retry

Any AnkiConnect call can fail — Anki not running, AnkiConnect not
installed, a deck deleted mid-session. `src/error.rs`'s `Error` enum
(`AnkiConnect`, `Unreachable`, `BadResponse`, `Io`, `Config`, `Media`)
covers every source; a failure from any `AnkiClient` call while in
`Picker` or `Review` moves the app straight to `Screen::Error`.

```mermaid
sequenceDiagram
    participant A as App
    participant AC as AnkiConnect
    participant U as User

    A->>AC: any call (e.g. guiAnswerCard)
    AC-->>A: Err(Error::AnkiConnect(message))
    Note over A: Screen::Error { message }

    alt quit
        U->>A: q
        Note over A: process exits
    else back
        U->>A: esc
        Note over A: tears down like Back: drops current<br/>card, session counts, clock → Picker
    else retry
        U->>A: r
        Note over A: same teardown as Back, then re-fetches<br/>the deck list → Picker
    end
```

Both `esc` and `r` land on the picker with the session's counts and
clock discarded — an error raised mid-review is never resumed from
where it failed, only restarted from deck selection.
`main.rs` additionally maps `Error::Unreachable` to a distinct
process exit code (`2`, vs `1` for every other variant), so a shell
script driving `tanki` can tell "Anki wasn't running" apart from other
failures.
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/flows/error-retry.md
git commit -m "docs: write error and retry flow page"
```

---

### Task 13: Write `contributing/dev-setup.md`

**Files:**
- Modify: `site/contributing/dev-setup.md`

**Interfaces:**
- Consumes: nothing. Links to `/guide/configuration`.

- [ ] **Step 1: Replace the stub with final content**, sourced from `Cargo.toml` (`live` feature), `tests/live.rs:1-3`, and this session's own worktree setup:

```md
# Dev setup

## Build & test

```sh
cargo build
cargo test
```

The default test run uses `FakeClient` (`src/app/fake.rs`,
`#[cfg(test)]` only) — a scripted `AnkiClient` impl — so it needs no
running Anki instance.

## Live tests

`tests/live.rs` is gated behind the `live` feature and talks to a
*real* AnkiConnect on `http://127.0.0.1:8765`:

```sh
cargo test --features live --test live -- --nocapture
```

Run this only with Anki open and AnkiConnect installed; it will fail
fast (`Anki must be running with AnkiConnect`) otherwise.

## Worktrees

Isolated feature work happens under `.worktrees/` (git-ignored):

```sh
git worktree add .worktrees/<branch-name> -b <branch-name>
```

## Config while developing

tanki reads `~/.config/tanki/config.toml` at runtime — copy
`config.example.toml` there to exercise custom keybindings or styles
locally; see [Configuration](/guide/configuration).

## This docs site

```sh
pnpm --dir site install
pnpm --dir site docs:dev      # local preview
pnpm --dir site docs:build    # static build (what CI deploys)
```
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/contributing/dev-setup.md
git commit -m "docs: write dev setup contributing page"
```

---

### Task 14: Write `contributing/adding-a-screen.md`

**Files:**
- Modify: `site/contributing/adding-a-screen.md`

**Interfaces:**
- Consumes: nothing. Links to `/architecture/app-state` and `/architecture/anki-client`.

- [ ] **Step 1: Replace the stub with final content**, sourced from `src/app/state.rs:34-58` (the `#[allow(clippy::large_enum_variant)]` comment), `src/config.rs:7-23`, `src/ui/draw.rs:1-104`, and git log context (`e4324e7 test(ui): assert the image frame directly; derive its width guard`):

```md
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
```

- [ ] **Step 2: Verify**

Run: `pnpm --dir site docs:build`
Expected: exits 0, no dead-link errors.

- [ ] **Step 3: Commit**

```bash
git add site/contributing/adding-a-screen.md
git commit -m "docs: write adding-a-screen contributing walkthrough"
```

---

### Task 15: GitHub Actions workflow — build on PRs, deploy to Pages on main

**Files:**
- Create: `.github/workflows/docs.yml`

**Interfaces:**
- Consumes: `site/package.json` scripts (`docs:build`) and `site/pnpm-lock.yaml` from Task 1.
- Produces: nothing consumed by another task — this is the final task.

- [ ] **Step 1: Create `.github/workflows/docs.yml`**

```yaml
name: docs

on:
  push:
    branches: [main]
    paths:
      - 'site/**'
      - '.github/workflows/docs.yml'
  pull_request:
    paths:
      - 'site/**'
      - '.github/workflows/docs.yml'
  workflow_dispatch: {}

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: pages
  cancel-in-progress: false

jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: pnpm/action-setup@v4
        with:
          version: 10
      - uses: actions/setup-node@v4
        with:
          node-version: 20
          cache: pnpm
          cache-dependency-path: site/pnpm-lock.yaml
      - run: pnpm install --frozen-lockfile
        working-directory: site
      - run: pnpm docs:build
        working-directory: site
      - uses: actions/upload-pages-artifact@v3
        if: github.event_name != 'pull_request'
        with:
          path: site/.vitepress/dist

  deploy:
    if: github.event_name != 'pull_request'
    needs: build
    runs-on: ubuntu-latest
    environment:
      name: github-pages
      url: ${{ steps.deployment.outputs.page_url }}
    steps:
      - id: deployment
        uses: actions/deploy-pages@v4
```

- [ ] **Step 2: Verify YAML is well-formed**

Run: `python3 -c "import yaml, sys; yaml.safe_load(open('.github/workflows/docs.yml'))"` (or any available YAML parser)
Expected: no exception — confirms the workflow parses before relying on GitHub's own validation at push time.

- [ ] **Step 3: Full-site verification build**

Run: `pnpm --dir site docs:build`
Expected: exits 0. Every one of the 14 pages built (`site/.vitepress/dist/` contains an `.html` per route, or the equivalent VitePress output structure), no dead-link errors, no Mermaid parse errors in the build log.

- [ ] **Step 4: Commit**

```bash
git add .github/workflows/docs.yml
git commit -m "feat(ci): build and deploy the docs site to github pages"
```

- [ ] **Step 5: Note the one manual repo-admin step this plan cannot perform**

Report to the user: GitHub Pages' source must be switched to **"GitHub Actions"** in the repo's Settings → Pages (one-time, requires repo admin access) before `deploy-pages` can publish. The workflow itself needs no further changes once that's set.

---

## Self-Review Notes

- **Spec coverage:** all 5 design-doc sections map to tasks — Tooling/setup → Task 1; Site structure/nav → Task 1's config; Content plan → Tasks 2–14 (one per page, all 13 diagrams/tables specified verbatim); CI/deployment → Task 15; Maintenance (dead-link checking) → enforced as the verification step in every task via VitePress's default `ignoreDeadLinks: false`.
- **Placeholder scan:** stub pages in Task 1 are explicitly temporary scaffolding, each replaced by a dedicated numbered task (2–14) with full, real content — none survive past their assigned task.
- **Type/route consistency:** every route named in Task 1's `config.ts` nav/sidebar (`/guide/getting-started`, `/guide/configuration`, `/architecture/{overview,event-loop,app-state,rendering-pipeline,anki-client,media}`, `/flows/{review-session,type-answer,error-retry}`, `/contributing/{dev-setup,adding-a-screen}`) has exactly one corresponding file created in Task 1 and finalized in exactly one later task; no task introduces a route Task 1 didn't already declare.
</content>
