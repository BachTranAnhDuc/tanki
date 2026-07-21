# tanki — Anki review TUI (design)

**Date:** 2026-07-21
**Status:** Approved design, ready for implementation planning
**Working name:** `tanki` (terminal anki)
**Repo:** `~/code/tanki`

## Summary

`tanki` is a single-binary terminal application that reviews due Anki cards with
full visual fidelity — cloze blanking, syntax-highlighted code, tables, inline
images (including rasterized Rubik SVGs), and audio playback. It drives Anki's
own scheduler through the AnkiConnect add-on, so every grade is applied and
synced exactly as if the review happened in the Anki desktop reviewer.

The goal is a fast, keyboard-driven replacement for the desktop review screen for
someone who lives in the terminal.

## Context and constraints

- **AnkiConnect is the integration surface.** It is confirmed running and
  reachable at `http://localhost:8765` (API v6). The TUI talks to it directly
  over HTTP; it never touches the SQLite collection.
- **Anki desktop must be running.** AnkiConnect is a desktop add-on, so the Anki
  application has to be open (it can be minimized/backgrounded) while `tanki` is
  used. This is an accepted constraint, not a limitation to design around.
- **The collection is rich and varied.** ~106 decks, ~997 cards, spanning English
  vocab/grammar, coding-interview prep (JS, DSA, Leetcode), Rubik's cube,
  stoicism, and more. This variety drives the fidelity requirements:
  - **Cloze is the dominant format** (`{{c1::…}}`) across DSA, Cloze Vocab, JS
    Interview, Daily Stoic. Must blank on the front and reveal on the back.
  - **Rich HTML on answers**: `<code>`, `<pre class="code-block">`, `<table>`,
    `<ul>`, bold/italic, links.
  - **Images**: Rubik cards are `<img src="…svg">` cube diagrams; Image Occlusion
    note types exist. Useless as text — must render as images.
  - **Audio**: language and Stoic cards carry `[sound:…mp3]` references.
- **Terminal capabilities.** Primary terminals are kitty and ghostty, both of
  which support the kitty graphics protocol; `mpv` is installed for audio. Full
  fidelity is therefore achievable in the target environment.

## Key decisions

| Decision | Choice | Rationale |
|---|---|---|
| Primary purpose | Review due cards | The daily study grind; a keyboard-driven replacement for the desktop reviewer. |
| Rendering fidelity | Full (rich text + inline images + audio) | The collection contains image-only decks (Rubik) and pronunciation audio that are meaningless without media. |
| Language / stack | Rust + ratatui | Single static binary; pure-Rust SVG rasterization (`resvg`); mature kitty-graphics support (`ratatui-image`); `cargo` already installed. |
| Review engine | Drive Anki's real reviewer via AnkiConnect `gui*` actions | Anki picks the exact next card and provides real interval labels for free; scheduling matches desktop exactly; less code than re-implementing the queue. |

## User flow

```
launch
  → preflight: is Anki running / AnkiConnect reachable + compatible?
  → deck picker: tree of nested decks with due counts, plus an "All due" entry
  → review loop:
        show FRONT  → autoplay audio, render inline image, cloze shows [...]
        space/enter → reveal BACK (shows real "Again 10m / Good 1d" labels)
        1–4         → grade card, advance to next
  → Done screen (cards reviewed, time elapsed) when the queue empties
```

### Keybindings (Anki-standard defaults, configurable via TOML)

| Key | Action |
|---|---|
| `space` / `enter` | Reveal answer; after reveal, grade **Good** |
| `1` `2` `3` `4` | Grade Again / Hard / Good / Easy |
| `r` | Replay audio |
| `u` | Undo last answer |
| `s` | Suspend current card |
| `j` / `k` / arrows | Scroll long cards |
| `q` | Quit |

Bindings are sensitive to the user's existing terminal/tmux/zellij chords and are
therefore fully remappable in config.

## Architecture

The system is split into focused, independently testable components communicating
through narrow interfaces.

### `ankiconnect` — AnkiConnect client
A thin, typed async HTTP client for `:8765`. Wraps only the actions needed:
- `version` (preflight compatibility check)
- `deckNamesAndIds` (+ due counts for the picker)
- `guiDeckReview { name }` — start reviewing a deck
- `guiCurrentCard` — returns the rendered question/answer HTML, available ease
  buttons, and next-interval labels for the current card
- `guiShowAnswer` — flip to the answer side
- `guiAnswerCard { ease }` — submit a grade (applies the real scheduler)
- `guiUndo` — undo the last answer
- `suspend { cards }` — suspend the current card

Interface: request action + params in, typed response out. Depends only on an
HTTP client + serde. Knows nothing about rendering or the UI.

### `render` — HTML → terminal
Converts a card's rendered question/answer HTML into styled ratatui text.
- Cloze: `{{c1::…}}` → `[...]` on the front, revealed and highlighted on the back.
- Code: `<code>` / `<pre class="code-block">` with syntax highlighting (`syntect`).
- Tables, lists, bold/italic/links → aligned, styled text.
- Extracts `[sound:…]` and `<img …>` references and hands the filenames to
  `media`; they are removed from the text stream.

Pure transformation (HTML in → renderable model + media refs out). This is the
highest-value, easiest-to-test surface and is unit-tested against fixtures taken
from the user's real note types.

### `media` — images and audio
- Resolves media filenames against the profile's `collection.media` directory.
- Rasterizes SVG via `resvg`; loads raster images; feeds `ratatui-image` for
  kitty-graphics rendering.
- Plays / replays / stops audio via an `mpv` subprocess.

### `app` — state and control
State machine (`DeckPicker → Front → Back → Done`), event loop, keymap dispatch,
and progress counts. Orchestrates the other components; holds no rendering or
protocol details itself.

### `ui` — layout and widgets
ratatui layout: header (deck name + remaining counts), scrollable card body with
an image region, footer (grade buttons + next-interval labels + key hints).

### `config` — settings
TOML at `~/.config/tanki/config.toml`: keybindings, host/port, audio autoplay
on/off, theme. chezmoi-managed (only the config file; the source repo is not
tracked by chezmoi).

## Data flow

1. Startup → `version` preflight. If unreachable, show the recovery panel.
2. `deckNamesAndIds` + due counts → render the deck picker.
3. User selects a deck (or "All due") → `guiDeckReview { name }`.
4. Loop:
   - `guiCurrentCard` → render question via `render` + `media`; autoplay audio.
   - On reveal key → `guiShowAnswer`, then `guiCurrentCard` → render answer with
     the real ease buttons and interval labels.
   - On grade key → `guiAnswerCard { ease }`; fetch the next card.
5. When no current card remains → Done screen.

## Error handling

- **Anki not running / AnkiConnect unreachable:** friendly panel that offers to
  launch `/usr/local/bin/anki`, then retry the preflight.
- **API/version mismatch:** clear, specific message rather than a crash.
- **Missing media file:** inline `[missing: name]` placeholder; the review
  continues.
- **Non-graphics terminal:** auto-fallback to `[image: name]` text via
  `ratatui-image` capability detection.
- **Transient network errors:** toast + retry; never crash mid-card.

## Testing strategy

- **`render`:** fixture HTML drawn from the user's real note types (cloze, code
  block, table, `[sound:]`, `<img>`) → asserted styled output. Primary test focus.
- **`ankiconnect`:** mock HTTP server (`wiremock`) with recorded AnkiConnect
  payloads for each action.
- **`media`:** temp-dir filename resolution + an SVG-rasterize smoke test.
- **`app`:** state-transition unit tests.
- **Live smoke test:** an end-to-end pass against a running AnkiConnect, gated
  behind a Cargo feature flag so the normal suite needs no live Anki.

## Out of scope for v1 (deferred)

Ruthlessly trimmed to a focused review loop. Future phases may add:

- Adding / editing cards from the terminal
- Browsing / searching the collection
- Stats dashboard (streaks, forecasts, per-deck stats)
- Custom study / filtered decks
- Image-occlusion masking (v1 shows the full image, unmasked)

## Distribution

`cargo build --release` produces a single binary; `cargo install --path .` for
local install. Config lives at `~/.config/tanki/config.toml`.
