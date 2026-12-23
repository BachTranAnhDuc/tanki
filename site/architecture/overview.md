# Architecture overview

tanki is organized as one state-owning module (`app`) plus three
service modules it calls out to, driven by a thin entry point and
rendered by a fourth, read-only module. This page owns the facts that
belong to no single module: how blocking works, who owns what, and how
an error travels. Every other architecture and flow page links here
instead of restating them.

```mermaid
graph TD
    main[main.rs] --> run[run::run]
    run -->|owns terminal + event loop| app[app::App]
    app -->|AnkiConnect HTTP| anki[anki::AnkiClient]
    app -->|card HTML → styled text| render[render::*]
    app -->|images| media[media::*]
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

- **`run`** (`src/run.rs`) — process, terminal and event loop owner.
  See [Event loop](/architecture/event-loop).
- **`app`** (`src/app/`) — `App<C: AnkiClient>` and the `Screen` state
  machine. See [App state](/architecture/app-state).
- **`anki`** (`src/anki/`) — the `AnkiClient` trait and its blocking
  HTTP implementation. See [Anki client](/architecture/anki-client).
- **`render`** (`src/render/`) — card HTML to styled `ratatui` text.
  See [Rendering pipeline](/architecture/rendering-pipeline).
- **`media`** (`src/media/`) — image decode for files referenced from
  card HTML. See [Media](/architecture/media).
- **`ui`** (`src/ui/`) — the single `draw` entry point; reads `App`,
  never mutates its session state.
- **`config`** (`src/config.rs`) — `Config`, `Keymap`, `Action`.
- **`error`** (`src/error.rs`) — the crate-wide `Error` enum and the
  `Result<T>` alias.

## Blocking model

tanki is single-threaded and synchronous. There is no async runtime and
no worker thread anywhere in the process — `Cargo.toml` names no
executor, and `ureq` is a blocking HTTP client by construction.
`HttpAnkiClient::new` builds one `ureq::Agent` with
`Agent::new_with_defaults()` and every AnkiConnect action goes through
it on the same thread that draws frames.

The consequences are worth stating plainly, because they are the shape
of the whole program:

- **Every AnkiConnect call is a frame stall.** `guiAnswerCard`,
  `guiCurrentCard`, `guiDeckReview`, `getDeckStats`, `guiUndo`,
  `guiPlayAudio`, `suspend`, `cardsInfo` — each one is a synchronous round-trip to
  Anki's HTTP server, made on the drawing thread from under
  `App::handle` (or, for the first `getDeckStats`, from `App::start`
  just above the loop). While one is in flight nothing repaints and no
  key is read; keypresses accumulate in the terminal's input buffer and
  are handled one per iteration once it returns.
- **One call sleeps on purpose.** `wait_for_current_card` in
  `src/anki/client.rs` delegates to `poll_current_card`, which retries
  `gui_current_card` with a `500 ms` budget and a `25 ms`
  `std::thread::sleep` step between empty results. Anki fetches the
  first card of a deck asynchronously, so a cold reviewer needs the
  retry; a warm one returns on the first poll and never sleeps. When it
  does sleep, it sleeps *inside* the draw loop — up to half a second of
  a frozen UI on deck entry.
- **The loop redraws unconditionally.** `event_loop` calls
  `terminal.draw(|f| draw(f, app))?` at the top of every iteration,
  then blocks in `event::poll(Duration::from_millis(200))`. Nothing
  gates the draw on state having changed, so an idle tanki sitting on
  the picker repaints roughly five times a second. That is what makes
  the elapsed-time counter on the review and done screens tick without
  any timer.
- **There is no concurrency in the process.** Audio keeps playing
  across frames because Anki plays it: `guiPlayAudio` only asks for it
  and returns.

For a contributor this means there is nowhere to put slow work. A new
AnkiConnect action, a large image decode, or a syntax-highlighting pass
over a huge `<pre>` block all run in the frame. The mitigations
available are the ones already in use: don't call what you don't need
(`build_type_answer` takes its `ord` as an `impl FnOnce` so only cloze
type-in cards pay for a `cardsInfo` round-trip), and cache what is
reusable (`Highlighter`, `ClassMap` and the image protocol's encoded
output).

## Ownership

`App<C>` owns essentially everything with a lifetime longer than a
frame. `run::run` owns only the terminal, the panic hook and the `App`
itself; nothing else in the program holds state between iterations.

| Field | Owns | What its drop or replacement means |
|---|---|---|
| `client: C` | the `ureq::Agent` and the AnkiConnect URL | one agent per process; connection reuse across the session |
| `config: Config` | the parsed `config.toml`, including `keys` | read-only after `App::new`; there is no reload path (a theme switch in Omarchy is followed through `ThemeSource`, not by re-reading it) |
| `media_dir: PathBuf` | Anki's media directory, from `getMediaDirPath` during preflight | every image filename in card HTML is resolved against it |
| `theme: Theme` | the base style table | `ThemeSource::new(&config.theme, supports_truecolor(), omarchy::current_dir())`, built first — the configured palette (`catppuccin`, `tokyo-night` or `kanagawa`, or for `theme = "omarchy"`, the default, the colours of whichever theme Omarchy has selected), corrected for contrast, RGB on a truecolor terminal, snapped to 256 colours otherwise; rebuilt by `App::refresh_theme` when Omarchy switches theme |
| `highlighter: Highlighter` | syntect's `SyntaxSet::load_defaults_newlines()`, plus code colours built from the theme | loaded once per process (and again on an Omarchy theme switch), not per card — everything else `App::new` builds is a struct literal or a small map, so this is the bulk of its cost |
| `classes: ClassMap` | the resolved `[styles.*]` class rules | built from `config.styles` at startup, and again on an Omarchy theme switch |
| `deck_queue: Vec<String>` | decks still to enter this session, reversed so `pop` takes the next one | `advance_deck_or_finish` pops from the back; `leave_card` clears it, ending the multi-deck walk |
| `quit: bool` | the loop's exit condition, read via `should_quit` | only `Action::Quit` sets it |
| `screen: Screen` | the entire visible state: `Picker`/`Review`/`Done`/`Error` | replacing it drops the previous variant's payload — a `Review`'s `CurrentCard` and both `RenderedSide`s go with it |
| `reviewed`, `session_total`, `queue_new`, `queue_learn`, `queue_review`, `started`, `grades`, `last_ease` | the session's counters and clock | reset together on deck entry and on retry from `Done`/`Error`; `last_ease` is `None` when there is nothing of ours left to undo |
| `scroll: u16` | the card's scroll offset | zeroed in `enter_front`, in `reveal` (a scrolled front must not carry its offset onto the answer side) and in `leave_card`; moved by `draw_review` to keep the input in view while `follow_input` is set, and kept from going past the card's last line |
| `half_page: u16` | rows a page key moves | written by `draw_review`: half of what the card shows |
| `hint_open: bool` | whether the front's hint is open | cleared in `enter_front` |
| `saved_picker: Option<(Vec<String>, usize)>` | expanded paths plus selected row, to restore the tree on `esc` | `None` means rebuild the tree from scratch |
| `image: Option<StatefulProtocol>` | the decoded image plus the graphics protocol's cached encoding | one side's picture: dropped before the next side's is loaded, and in `leave_card` |
| `picker: Option<Picker>` | the detected terminal graphics protocol | assigned by `run` after `App::new` and before the loop, because detection must happen before raw mode |

Two construction details follow from this table:

- `App::new` seeds `screen` with a placeholder `Screen::Done`
  (`reviewed: 0`, empty `elapsed`, zeroed `grades`) purely because
  `Screen` has no empty variant. `start()` replaces it on the first
  line of `event_loop`, so the placeholder is never drawn.
- `App::new` returns `Result` for exactly two reasons: `ThemeSource::new`
  rejects an unknown `theme` name, and `ClassMap::new` rejects an
  unparseable colour in `[styles.*]`. A mis-typed theme name or colour
  is therefore loud at startup rather than silently ignored on every
  card.

One piece of state lives outside `App`, deliberately:
`media::images`'s font database is a process-lifetime `OnceLock`
(see [Media](/architecture/media)).

## Error funnel

`App::handle` and every action handler under it return
`Result<()>`. They do **not** set `Screen::Error` themselves.
`run::event_loop` is the single funnel that converts a returned `Err`
into visible state:

```rust
if let Err(e) = app.on_key(key) {
    app.screen = crate::app::Screen::Error {
        message: e.to_string(),
    };
}
```

`on_key` returns the result of whichever of its four branches ran — `handle(Quit)`
for Ctrl-C, `type_key` while typing, `handle(action)` for a bound key,
or `Ok(())` for an unbound one. So any error raised anywhere below
`handle` lands on the error screen with the `Display` text of its
`Error` variant as the message, and the loop keeps running: the
reviewer can press `r` to retry or `esc` to go back to the picker.

The asymmetry is on the line above the loop. `event_loop` opens with

```rust
app.start()?;
```

which propagates instead of funnelling. A failure fetching the initial
deck list therefore unwinds out of `event_loop`, through `run`'s
terminal teardown (`disable_raw_mode`, `LeaveAlternateScreen`,
`show_cursor`, all of which run before `loop_result` is returned), and
out of `main`, without the error screen ever being drawn. The reviewer
gets their shell back and no explanation: nothing prints. The same
shape applies to `Config::load`, which fails before the alt screen
exists, and to `App::new`, which fails after it — `preflight` is the
one failure path that says anything, via its own two `eprintln!`
lines. See
[Failure modes](/architecture/event-loop#failure-modes) for the
per-path table.

`main.rs` is the last stop and it distinguishes exactly one variant:

```rust
fn main() {
    if let Err(e) = tanki::run::run() {
        std::process::exit(match e {
            tanki::error::Error::Unreachable(_) => 2,
            _ => 1,
        });
    }
}
```

Exit code 2 means "Anki was not reachable"; every other variant —
`AnkiConnect`, `BadResponse`, `Io`, `Config`, `Media` — exits 1. Note
what is *not* here: `main` never prints `e`. It matches on the variant
for the code and drops the message. A successful run prints nothing and
exits 0.

Not everything becomes an `Error`. Three call sites swallow failure by
design, and their pages name them as swallow sites: `gui_current_card`
returning `Ok(None)` for an absent card, `let _ =
self.client.gui_play_audio()` in the replay branch of `handle_review`,
and `let _ = self.client.gui_deck_browser()` in `leave_card`. A fourth degrades a single card instead of the
session: `TypeAnswerState::unsupported` falls back to a plain reveal.
See [Anki client](/architecture/anki-client),
[Media](/architecture/media) and
[Error & retry](/flows/error-retry).

## Invariants

- **`app` is the only module that holds a client.** `run` constructs
  `HttpAnkiClient` and immediately moves it into `App::new`; nothing
  else in the crate performs HTTP. Without this, "which module can
  block?" would have no answer, and the blocking model above would be
  unenforceable.
- **`ui` reads `App` and never mutates its session state.** `draw`
  takes `&mut App<C>` for two reasons, neither of them session state:
  `render_stateful_widget` needs `app.image.as_mut()`, because
  `StatefulProtocol` caches its encoded output until the picture's area
  changes, and only the drawing knows how wide the card is, so it is
  what moves `app.scroll` to keep the line being typed on in view and
  stops it at the card's last line. `draw_picker` takes `&App<C>`,
  and every branch matches on `app.screen` rather than assigning to
  it. That is what makes the unconditional per-iteration redraw safe:
  a frame cannot advance the session.
- **`render` and `media` take no `App` and do no HTTP.** They receive
  plain values — `&str` of HTML, a `&Theme`, a `&Path`, a filename list
  — and return plain values. That is why both can be tested without a
  client or a terminal, and it is the reason a rendering change cannot
  accidentally cost a round-trip.
- **`render` and `media` do not depend on each other.** The link
  between them is a `Vec<String>` of filenames that
  `render::media_refs` extracts and `app` hands to `media`. Neither
  side parses the other's data.
- **`config` and `error` are leaves.** Every module may depend on them;
  they depend on nothing in the crate. `Error` is therefore usable as
  the single return type across all boundaries, which is what makes the
  funnel above a single funnel.
- **Dependency direction never reverses.** `run` → `app` → {`anki`,
  `render`, `media`}, plus `run` → `ui` → `app` for reads. There is no
  callback from a service module back into `App`.

## Where to change it

- **New key action:** add an `Action` variant and its `Keymap` field in
  `src/config.rs`, then a branch in `App::handle`'s per-screen
  dispatch. See [App state](/architecture/app-state) and
  [config.rs](/walkthrough/config).
- **New screen:** add a `Screen` variant, its `draw_*` function and its
  `handle_*` dispatch arm. The full checklist is
  [Adding a screen](/contributing/adding-a-screen).
- **New AnkiConnect action:** add it to the `AnkiClient` trait, the
  HTTP impl and `FakeClient`. See
  [Anki client](/architecture/anki-client). Budget it as a frame
  stall — see [Blocking model](/architecture/overview#blocking-model).
- **New card markup handling:** stays inside `render`; see
  [Rendering pipeline](/architecture/rendering-pipeline).
- **Cross-cutting fact:** it belongs on this page, under one of the
  three headings above, with the module page linking to it in a clause.

## Files in this module

Per-file detail: [main.rs + lib.rs](/walkthrough/entry-point),
[config.rs](/walkthrough/config), [error.rs](/walkthrough/error),
[app/mod.rs](/walkthrough/app/index), [anki/mod.rs](/walkthrough/anki/index),
[render/mod.rs](/walkthrough/render/index),
[media/mod.rs](/walkthrough/media/index), [ui/mod.rs](/walkthrough/ui/index)
— or start from the [full code walkthrough](/walkthrough/).
