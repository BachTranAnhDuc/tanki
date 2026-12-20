# Flow: startup

From `main` calling `run()` to the first frame on screen — the flow
that decides whether tanki can run at all, and the only one that can
fail before there is a `Screen` to report the failure on.

## Preconditions

None beyond a terminal. Anki may or may not be running; establishing
that is this flow's job. `main` is eight lines and holds nothing, so at
entry there is no `Config`, no client, no `App`, no raw mode and no
alternate screen.

## Sequence

```mermaid
sequenceDiagram
    participant M as main.rs
    participant R as run::run
    participant CF as Config
    participant AC as AnkiConnect
    participant P as ratatui_image::Picker
    participant T as Terminal (crossterm)
    participant A as App
    participant L as run::event_loop

    M->>R: run()
    R->>CF: Config::load()
    CF-->>R: Config, or Err(Config) with nothing yet to restore
    R->>AC: version
    R->>AC: getMediaDirPath
    Note over R,AC: preflight() — the only failure in this flow<br/>that explains itself on stderr
    R->>P: detect_picker() — Picker::from_query_stdio().ok()
    Note over R,P: writes a query escape sequence to stdout and reads<br/>the reply from stdin — before the alt screen owns both
    R->>T: enable_raw_mode + EnterAlternateScreen + Terminal::new
    R->>R: std::panic::set_hook (restore, then the default hook)
    R->>A: App::new(client, config, media_dir)
    R->>A: app.picker = picker
    R->>L: event_loop(&mut terminal, &mut app)
    L->>A: app.start()?
    A->>AC: deckNamesAndIds + getDeckStats
    A->>A: DeckTree::build
    Note over A: Screen::Picker { tree, selected: 0 }
    L->>T: terminal.draw, which calls ui::draw(frame, app)
    Note over L,T: first frame, then event::poll(200ms)
```

## Step by step

| Step | Trigger | AnkiConnect call | App mutation | Drawn |
|---|---|---|---|---|
| `main` calls `tanki::run::run()` | process start | — | no `App` yet | — |
| `Config::load()` reads `config_dir()/tanki/config.toml` | — | — | no `App` yet | — |
| `HttpAnkiClient::new(config.anki_url.clone())` builds the one `ureq::Agent` | — | — | no `App` yet | — |
| `preflight(&client)` asks `version` and rejects anything below 6 | — | `version` | no `App` yet | — |
| `preflight` returns `client.media_dir()` | — | `getMediaDirPath` | no `App` yet | — |
| `detect_picker()` runs `Picker::from_query_stdio().ok()` to detect the terminal's graphics protocol; if the reply carried no capabilities it sends one DA1 query and waits 300 ms (see below) | — | — | no `App` yet; the result is held as a local | — |
| `enable_raw_mode()`, `EnterAlternateScreen`, `Terminal::new(backend)` | — | — | no `App` yet | the alternate screen, still blank |
| `std::panic::take_hook()` + `set_hook` | — | — | no `App` yet | — |
| `App::with_omarchy(client, config, media_dir, omarchy::current_dir())` builds `ThemeSource::new(&config.theme, supports_truecolor(), ..)?` (the configured palette — or the one Omarchy has selected, for the default `omarchy` — truecolor or 256-colour from `COLORTERM`), `Highlighter::new(&config.default_code_language, theme.syntax_theme)`, `ClassMap::new(&theme, &config.styles)?` and `AudioPlayer::new()` | — | — | the whole struct: `screen` is a placeholder `Screen::Done { reviewed: 0, elapsed: "", grades: [0; 4] }`, `started = Instant::now()`, `picker = None`, `image = None` | — |
| `app.picker = picker` | — | — | `picker: Option<Picker>` | — |
| `event_loop` calls `app.start()?` | — | `deckNamesAndIds` + `getDeckStats` | `screen = Screen::Picker { tree, selected: 0 }`, or `done_screen()` when the tree is empty | — |
| `terminal.draw` renders one frame through `ui::draw` | — | — | none — `ui::draw` reads `App` and never mutates it | the first frame: the picker, or the summary |
| `event::poll(Duration::from_millis(200))` | — | — | — | nothing new; the loop redraws unconditionally on its next turn ([blocking model](/architecture/overview#blocking-model)) |

The order is not incidental. Five constraints are load-bearing:

- **Config load and preflight happen before any terminal mutation.**
  Both can fail, and until `enable_raw_mode` runs there is nothing to
  undo: the failure path is a plain early `return Err(e)` and the user's
  shell is untouched. Reversing the order would mean restoring the
  terminal in the error path of every check.
- **Graphics-protocol detection happens before `enable_raw_mode` and
  `EnterAlternateScreen`.** `Picker::from_query_stdio` works by writing
  a capability query to stdout and reading the reply off stdin, driving
  stdin's terminal attributes itself — the same two file descriptors
  crossterm and ratatui are about to take over. Run after the switch,
  the query bytes and their reply would interleave with ratatui's output
  and with crossterm's event reader.
- **The panic hook is installed after the alternate screen is entered
  and before `App::new`.** After, because there is nothing to restore
  until raw mode is on; before, because from `App::new` onward every
  statement runs with the terminal switched over, and a panic in
  construction, in the loop or in `ui::draw` would otherwise leave the
  shell inside the alternate screen with echo off. The hook calls
  `disable_raw_mode` and `LeaveAlternateScreen` and *then* the saved
  `default_hook` — printing first would put the panic message in the
  alternate screen buffer that is about to be discarded.
- **`picker` is assigned onto `App` after construction rather than
  passed in.** `App::new` is generic over `C: AnkiClient` and shared
  with the test suite, which has no terminal to query; `picker` is a
  plain `pub` field that defaults to `None`, so a test simply leaves it
  unset, or plants a `Picker::halfblocks()` when it wants an image pane.
- **`app.start()` runs inside `event_loop`, not in `run`.** It is the
  first statement of the loop function, ahead of the first
  `terminal.draw`, which is why the placeholder `Screen::Done` that
  `App::new` leaves behind is never drawn — and why a failure in
  `start()` is reported differently from every later failure (see
  below).

## Error branches

| Step | Failure | Lands |
|---|---|---|
| `Config::load` | no home directory | `Error::Config("no home directory")` out of `run`; `main` exits **1**, printing nothing |
| `Config::load` | malformed TOML | `Error::Config(<toml's message>)`; exit **1**, silently — before the alt screen, so the shell is clean but the reason is invisible |
| `Config::load` | the file exists but cannot be read | `Error::Io`; exit **1**, silently |
| `preflight` | the POST does not complete | `Error::Unreachable(url)`; `run` prints `tanki: could not reach Anki at … (is Anki running with AnkiConnect?)` and `Start Anki (with the AnkiConnect add-on) and try again.`, then `main` exits **2** — the only exit code in the process other than 1 |
| `preflight` | `version` returns below 6 | `Error::BadResponse("AnkiConnect version {v} < 6")`; the same two stderr lines (the branch prints for any preflight error), exit **1** |
| `preflight` | any other AnkiConnect or parse failure | `Error::AnkiConnect` / `Error::BadResponse`; same two stderr lines, exit **1** |
| `detect_picker()` | the query errors | **swallowed** by `.ok()` → `None`. Startup continues; images are simply never loaded |
| `detect_picker()` | the terminal never answers (tmux without passthrough) | `from_query_stdio` returns a half-block picker with no capabilities, but its worker thread is still blocked on stdin and would later restore cooked mode over raw mode. `detect_picker` sends a DA1 query and sleeps 300 ms so the thread finishes first. A bare pty that answers nothing is not helped |
| `enable_raw_mode`, `EnterAlternateScreen`, `Terminal::new` | any I/O failure | `Error::Io` through `?`; exit **1**. `?` returns from `run` above the teardown block, so whatever was already switched on stays on |
| `App::with_omarchy` | `theme` names no built-in theme | `Error::Config` from `ThemeSource::new` — `unknown theme "<name>" (expected one of: omarchy, catppuccin, tokyo-night, kanagawa)` — through `?`; exit **1**, silently, with the same skipped teardown as the row below |
| `App::new` | a `[styles]` table names a colour that cannot be parsed | `Error::Config` from `ClassMap::new` — `[styles."<class>"]: unknown colour "<value>" (expected a colour name or #rrggbb)` — through `?`; exit **1**, silently, and the same skipped teardown leaves the terminal in raw mode inside the alternate screen |
| `app.start()` | `deck_stats` fails | propagates out of `event_loop`, is captured as `loop_result`, the terminal is restored, and `main` exits **1** (or **2** for `Unreachable`) — **without ever drawing `Screen::Error`** |

That last row is the asymmetry worth remembering. `event_loop` is the
[error funnel](/architecture/overview#error-funnel): every `Err` from
`app.handle(…)` inside the loop becomes `app.screen = Screen::Error {
message }` and the user gets a screen they can press `r` on. But
`app.start()?` sits one line *above* the loop, so its failure takes the
`?` out of `event_loop` instead — the reviewer sees a bare exit status
where every later failure would have shown the error screen. A failed
initial `deck_stats` and a failed refetch on the way back to the picker
are the same call with two completely different user-visible outcomes.

## Edge cases

- **No config file at all.** `Config::load` matches
  `ErrorKind::NotFound` specifically and returns `Config::default()`:
  `anki_url` `http://127.0.0.1:8765`, `theme` `omarchy`, `autoplay` on,
  `default_code_language` `JavaScript`, `image_width_percent` 30, no
  `[styles]` overrides. Only a *present but broken* file is an error.
  See [Configuration](/guide/configuration).
- **A terminal with no graphics protocol still gets a `Picker`.**
  `from_query_stdio` absorbs "no capability", "no reply from stdin" and
  "no font size" into a default halfblocks picker with a nominal 10×20
  cell, so the common case is `Some(picker)` drawing half-blocks, not
  `None`. `.ok()` yields `None` only when the query itself fails at the
  I/O level — output not attached to a terminal, for instance — and
  then `App::picker` stays `None` and `enter_front` never even attempts
  a decode: no image pane rather than a blocky one. See
  [Media](/architecture/media).
- **Nothing due anywhere.** `DeckTree::build` prunes every branch with
  no due cards and no due descendant, so an all-caught-up collection
  produces an empty tree. `start()` checks `tree.is_empty()` and assigns
  `done_screen()` instead, because an empty picker has no row to act on
  — the first frame is the summary with `reviewed` 0, and `r` re-runs
  `start()` against fresh counts. See
  [Picker load](/flows/picker-load).
- **Anki reachable but old.** The version gate sits between
  `preflight`'s two calls, so an AnkiConnect below 6 is rejected before
  `getMediaDirPath` is ever sent — the media path never comes from a
  version whose answer tanki does not trust.
- **A panic mid-review.** The hook installed here is still in force, so
  `disable_raw_mode` and `LeaveAlternateScreen` run before the default
  hook prints the message and backtrace on the restored screen. A panic
  *before* `set_hook` — inside `Terminal::new`, say — has no such
  protection, which is the other reason nothing but the terminal
  handoff itself sits between the alternate screen and the hook.

## Source anchors

In call order:

- `main` in `src/main.rs` — the whole exit-code policy
- `run` in `src/run.rs`
- `Config::load` and `Config::default` in `src/config.rs`
- `preflight` in `src/run.rs`
- `HttpAnkiClient::new` and `invoke` in `src/anki/client.rs`
- `App::new` in `src/app/state/mod.rs`
- `Theme::named` and `supports_truecolor` in `src/render/theme.rs`; `ThemeSource` in `src/render/source.rs`; `omarchy::current_dir` in `src/render/omarchy.rs`
- `ClassMap::new` in `src/render/class_style.rs`
- `event_loop` in `src/run.rs`
- `App::start` in `src/app/state/mod.rs`
- `DeckTree::build` and `DeckTree::is_empty` in `src/app/deck_tree.rs`
- `App::done_screen` in `src/app/state/mod.rs`
- `draw` in `src/ui/draw.rs`

Per-file detail: [run.rs](/walkthrough/run),
[config.rs](/walkthrough/config), [app/state/mod.rs](/walkthrough/app/state),
[anki/client.rs](/walkthrough/anki/client).
