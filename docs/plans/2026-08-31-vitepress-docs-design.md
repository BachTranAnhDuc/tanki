# tanki docs site: VitePress + Mermaid — design

Date: 2026-08-31

## Goal

Give tanki maintainers a browsable, diagram-backed explanation of how the
app is architected and how a request/keystroke flows through its modules,
so changes can be made without re-deriving the control flow from scratch
each time.

## Why VitePress over Docusaurus

Both support Mermaid (`vitepress-plugin-mermaid` /
`@docusaurus/theme-mermaid`). Docusaurus's differentiators —
versioned docs, i18n, blog, MDX/React components — are unused weight for a
single-version, single-language Rust CLI's internal docs. VitePress
(Vue, Markdown-first, Vite build) gets the same Mermaid support with a
lighter dependency tree, faster builds, and less config surface. Revisit
if tanki ever needs versioned docs per release or multi-language docs.

## 1. Tooling & setup

- **VitePress** in a new top-level `site/` folder — `site/.vitepress/config.ts`,
  pages as `site/*.md`. Kept separate from the existing `docs/` directory,
  which holds unrelated skill-system meta content (`docs/superpowers/`).
- **pnpm** as package manager. `site/package.json` with `vitepress` as the
  real dependency; `pnpm-lock.yaml` committed.
- **Mermaid** via `vitepress-plugin-mermaid`: ` ```mermaid ` fenced blocks
  render client-side as SVG. No build-time diagram compilation; diagrams
  stay editable as plain text alongside the prose that explains them.
- `.gitignore` gains `site/node_modules`, `site/.vitepress/cache`,
  `site/.vitepress/dist`.
- Scripts: `pnpm --dir site docs:dev` (local preview),
  `pnpm --dir site docs:build` (static output for Pages).
- Config: site title "tanki", `base: '/tanki/'` (GitHub Pages project-site
  convention — confirm this matches the repo slug before first deploy),
  default theme, sidebar generated from the nav below.

## 2. Site structure & navigation

Organized by "what are you trying to understand," mirroring the existing
module boundaries (`app`, `render`, `ui`, `anki`, `media`) rather than
inventing new categories:

```
site/
  index.md                    — landing page: what tanki is, links out
  guide/
    getting-started.md        — install, AnkiConnect prereqs, first run
    configuration.md          — config.toml reference (mirrors config.example.toml)
  architecture/
    overview.md               — module map + top-level data flow diagram
    event-loop.md             — run.rs: preflight, terminal setup, event_loop
    app-state.md              — app/state.rs: App struct, Screen enum, state transitions
    rendering-pipeline.md     — render/*: HTML → styled text → ui/draw → terminal
    anki-client.md            — anki/client.rs: AnkiConnect calls, error handling
    media.md                  — media/*: image (incl. SVG rasterization) + audio resolution
  flows/
    review-session.md         — sequence diagram: picker → review → grade → done
    type-answer.md            — sequence diagram: type-in-answer detect → compare → diff render
    error-retry.md            — error screen → retry → picker flow
  contributing/
    dev-setup.md              — building, running tests (tests/live.rs), worktree conventions
    adding-a-screen.md        — walkthrough: how a new Screen variant gets wired end-to-end
```

Top nav: `Guide | Architecture | Flows | Contributing`. Sidebar
auto-generated per section (VitePress `sidebar` keyed by path prefix).
`index.md` uses VitePress's hero layout with three links: "Get started,"
"How it works," "Contribute."

## 3. Content plan & diagrams

Each `architecture/*` page: short prose (what the module owns, why it's
separate) + one Mermaid diagram + real type/function names pulled from
source while writing — no invented APIs.

- **overview.md**: `graph TD` module-dependency diagram —
  `main → run → app` (owns state) `→ {anki, render, media}` (services)
  `→ ui` (draw, reads `App`/`Screen`), keyed to `lib.rs`'s module list.
- **event-loop.md**: `sequenceDiagram` — `main → run::run → preflight
  (AnkiClient::version, media_dir) → Picker::from_query_stdio → App::new
  → event_loop`, then the loop body: `crossterm::event::read → Config
  action lookup → App method → ui::draw`. Notes the panic hook that
  restores the terminal and the Ctrl-C-always-quits rule.
- **app-state.md**: `stateDiagram-v2` over `Screen`:
  `Picker ⇄ Review → Done`, `* → Error`, edges annotated with the
  triggering key/action (`space` starts review, grade keys advance,
  `esc` returns to Picker preserving `saved_picker`, `s` suspends without
  grading, `u` undoes last ease via `last_ease`).
- **rendering-pipeline.md**: `flowchart LR` — card HTML →
  `render::html::render_side` (using `ClassMap`, `Highlighter`, `Theme`)
  → `RenderedSide` → `ui::draw` → ratatui `Terminal`, with a branch for
  `media_refs::extract_images`/`extract_audio` off the same HTML pass.
- **anki-client.md**: table of `AnkiClient` trait methods mapped to
  AnkiConnect actions, plus the `HttpAnkiClient` vs test-fake
  (`app/fake.rs`) split.
- **media.md**: image loading flow incl. SVG rasterization and
  kitty/half-block protocol selection (`Picker::from_query_stdio`);
  `AudioPlayer`/`mpv_args` for audio.
- **flows/*.md**: end-to-end `sequenceDiagram`s spanning modules —
  picker selection → `DeckStat` fetch → review loop → grade → `Done`
  summary; type-answer detection → `build_type_answer` → compare → diff
  render; AnkiConnect failure → `Error` screen → retry teardown.

Diagram content sources: `run.rs`, `app/mod.rs`, `app/state.rs` (full
1678-line pass), `anki/mod.rs`, `render/mod.rs`, `media/mod.rs`,
`ui/draw.rs`, read during writing — not guessed.

## 4. CI / deployment

New workflow `.github/workflows/docs.yml`, separate from the existing
Rust-only `ci.yml`/`audit.yml`:

- **Trigger**: push to `main` touching `site/**`, plus manual
  `workflow_dispatch`.
- **Build job**: checkout → setup pnpm → setup Node →
  `pnpm --dir site install --frozen-lockfile` →
  `pnpm --dir site docs:build` → upload `site/.vitepress/dist` via
  `actions/upload-pages-artifact`.
- **Deploy job**: `actions/deploy-pages`, `needs: build`, environment
  `github-pages`.
- Repo setting: GitHub Pages source must be switched to "GitHub Actions"
  — one-time manual step (or via API with repo admin access).
- PR builds: the `build` job also runs on PRs touching `site/**` without
  deploying, as a smoke check — catches broken Mermaid syntax or dead
  links before merge.

## 5. Maintenance / staying accurate

- **Link checking**: VitePress fails the build on dead internal Markdown
  links by default (`ignoreDeadLinks: false`) — broken cross-references
  between pages break CI, not just look bad.
- **No auto-sync from Rust source**: diagrams are hand-authored, not
  generated from `cargo doc`. Accepted tradeoff — Rust→Mermaid generation
  tooling is fragile/nonexistent, and hand-written diagrams explain *why*,
  not just *what*, which is the actual goal.
- Drift risk is real given this repo's edit velocity (the recent UI
  redesign churned `ui/draw.rs` and `app/state.rs` heavily) — mitigated
  by keeping pages anchored to module/function names rather than line
  numbers, which rot fast.
</content>
