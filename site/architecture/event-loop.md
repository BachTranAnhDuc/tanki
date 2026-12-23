# Event loop

`src/run.rs` owns the process: it loads the config, checks Anki, takes
the terminal, builds the one `App`, spins the draw/input loop, and puts
the terminal back. It is the only module that touches crossterm's
terminal state or installs a panic hook, and it is the only module that
decides when the process exits.

```mermaid
sequenceDiagram
    participant M as main.rs
    participant R as run#58;#58;run
    participant AC as HttpAnkiClient
    participant P as ratatui_image#58;#58;Picker
    participant A as App
    participant T as Terminal (crossterm)

    M->>R: run()
    R->>R: Config#58;#58;load()
    R->>AC: version()
    R->>AC: media_dir()
    Note over R,AC: preflight() — fails fast if AnkiConnect<br/>is unreachable or too old (< v6)
    R->>P: from_query_stdio()
    Note over R,P: protocol detection writes an escape<br/>sequence and reads the reply — must<br/>happen before raw mode
    R->>T: enable_raw_mode / EnterAlternateScreen
    R->>R: install panic hook
    R->>A: App#58;#58;with_omarchy(client, config, media_dir, omarchy dir, truecolor)
    R->>A: app.picker = picker
    R->>A: app.start() — propagates on error
    loop event_loop
        R->>A: app.refresh_theme() — follows an Omarchy theme switch
        R->>T: terminal.draw → ui#58;#58;draw(f, app)
        T-->>R: event#58;#58;poll(200ms)
        T-->>R: event#58;#58;read() — Press only
        R->>R: is_ctrl_c → is_typing → keymap
        R->>A: type_key(key) or handle(action)
        A-->>R: Result
        Note over R,A: Err → app.screen = Screen#58;#58;Error
        R->>A: should_quit()?
    end
    R->>T: disable_raw_mode / LeaveAlternateScreen / show_cursor
    R-->>M: loop_result
```

## Boundary

**Inbound.** `main.rs` calls `run::run()` and does nothing else but map
the returned `Error` to an exit code. Nothing calls `event_loop`; it is
private to the module.

**Outbound.** `run` depends on `config` (`Config::load`, `Action`),
`anki` (the `AnkiClient` trait and `HttpAnkiClient`), `app`
(`App::with_omarchy`, `App::refresh_theme`, `App::start`, `App::handle`, `App::type_key`,
`App::is_typing`, `App::config_keymap_action`, `App::should_quit`,
and a direct write to `app.screen`), `ui` (`draw`), `error`, plus
crossterm, ratatui and `ratatui_image::picker::Picker`.

**Negative boundary.** `run` knows nothing about card content. It never
sees HTML, a `CurrentCard`, a `RenderedSide`, a deck name or an image;
it imports nothing from `render` but `omarchy::current_dir`, which says where to look for Omarchy's selected theme, and `supports_truecolor`, and nothing from `media`. Its only AnkiConnect calls are
the two in `preflight` — `version` and `media_dir` — and both happen
before the terminal is touched. Every other round-trip is made by `app`
underneath `handle`.

**What each side may assume.** `run` assumes `App::handle` is
total: any `Action` on any `Screen` either does something or is a no-op,
never a panic. `app` assumes it is called from a single thread with the
terminal already in raw mode and the alt screen already entered, and
that an `Err` it returns will be turned into visible state by its
caller rather than being logged and dropped.

## Types across the boundary

| Type | Direction | Defined in | Note |
|---|---|---|---|
| `pub fn preflight<C: AnkiClient>(client: &C) -> Result<PathBuf>` | `run` → `anki` → `run` | `src/run.rs` | generic over the client, so the tests call it with `FakeClient`; returns Anki's `collection.media` path |
| `Config` | `config` → `run` → `app` | `src/config.rs` | `run` reads exactly one field, `anki_url`, then moves the whole thing into `App::with_omarchy` |
| `HttpAnkiClient` | `run` → `app` | `src/anki/client.rs` | constructed here, moved into `App::with_omarchy`; `run` holds no client afterwards |
| `crossterm::event::KeyEvent` | terminal → `run` | crossterm | reaches `app` unresolved in the typing branch (`type_key(key)`), resolved in the action branch |
| `Option<Action>` | `app` → `run` | `src/config.rs` | via `app.config_keymap_action(key)`, which forwards to `Config::keys.action_for`; `run` has no `Config` of its own by then |
| `App<HttpAnkiClient>` | `run` owns it | `src/app/state/mod.rs` | `event_loop` is monomorphised on the concrete client, unlike `App<C>` itself — the trait's purpose is `FakeClient` in `app`'s tests, not a second production client |
| `Terminal<CrosstermBackend<Stdout>>` | `run` owns it | ratatui | passed to `draw` per frame; never escapes the module |
| `Option<Picker>` | `run` → `app.picker` | ratatui-image | `None` when detection fails; images are then simply not rendered |
| `Result<()>` | `run` → `main` | `src/error.rs` | the loop's result, returned *after* teardown |

## Invariants

- **`detect_picker()` (`Picker::from_query_stdio()`) runs before `enable_raw_mode`.**
  Protocol detection writes a query escape sequence to stdout and reads
  the terminal's reply. Doing it after raw mode and the alt screen
  switch would mean coordinating that exchange with a terminal already
  under ratatui's control. Its failure is deliberately non-fatal —
  `.ok()` discards the error, and a terminal without graphics support
  just gets no image pane. A terminal that drops the query leaves the
  query's worker thread blocked on stdin; that thread would later
  restore cooked mode over raw mode, so `detect_picker` wakes it with a
  DA1 query and waits 300 ms before raw mode is turned on.
- **`preflight` runs before any terminal mutation.** A misconfigured or
  absent Anki must never leave the shell in raw mode. On failure `run`
  prints two lines to stderr — the error and "Start Anki (with the
  AnkiConnect add-on) and try again." — and returns the error, while
  the terminal is still exactly as the user left it.
- **The panic hook restores the terminal.** It is installed
  immediately after entering the alt screen and wraps the previous hook:
  `disable_raw_mode`, `LeaveAlternateScreen`, then `default_hook(info)`.
  Both restore calls are `let _ =` because a hook cannot return an
  error. Without it a panic mid-review would leave the user in the
  alternate screen buffer with echo off and no visible prompt.
- **Teardown runs before `loop_result` is returned.** The loop's result
  is bound to a variable, then `disable_raw_mode`, `LeaveAlternateScreen`
  and `show_cursor` run, and only then is it returned — so an error out
  of the loop still exits to a clean shell where its message is
  readable. Note the scope of that guarantee: it covers `event_loop`'s
  result only. The `?` on `App::new` sits between the alt-screen switch
  and the loop, so the two errors it can return (an unknown `theme`
  name or an unparseable `[styles.*]` colour) return from `run` without reaching the teardown
  block. The panic hook does not fire either — nothing panicked.
- **Only `KeyEventKind::Press` is acted on.** crossterm on Windows and
  under the kitty keyboard protocol also reports `Repeat` and `Release`.
  Without the filter, holding `3` would grade a card several times and
  every keystroke would fire twice — one grade per press *and* one per
  release.
- **`is_ctrl_c` precedes the keymap lookup.** Ctrl-C is the universal
  exit and must work while typing an answer, where every printable key
  is captured as literal text. Checking it after `is_typing` would make
  Ctrl-C insert a character on a type-in card.
- **`app.is_typing()` diverts keys ahead of any binding.** On a
  supported type-answer front, `type_key` gets the raw `KeyEvent` and
  the keymap is never consulted — otherwise typing "quiz" would quit on
  the `q`. This is why the typing branch takes a `KeyEvent` rather than
  an `Action`: the meaning of a key depends on the screen, and only
  `app` knows the screen.
- **An unbound key is `Ok(())`.** The `else` arm exists so that an
  unrecognised key is a no-op rather than a lookup failure; the loop
  falls through to the redraw and the `should_quit` check.
- **`should_quit` is checked at the bottom, after the draw.** `quit` is
  set by `Action::Quit` inside the same iteration, so the frame that
  handled the quit key has already been drawn. The final visible state
  is whatever was on screen when `q` was pressed.

## Failure modes

| Failure | Raised as | Handled where | User sees |
|---|---|---|---|
| No home directory | `Error::Config("no home directory")` | propagates out of `Config::load` before anything else | nothing at all — see the note below — exit 1 |
| Malformed `config.toml` | `Error::Config(toml message)` | same | nothing, exit 1 |
| Missing `config.toml` | not an error — `Ok(Config::default())` | `Config::load` | defaults, silently |
| Anki not running | `Error::Unreachable(url)` from `version()` | `run`'s `match preflight(&client)` arm | the error plus "Start Anki (with the AnkiConnect add-on) and try again.", exit **2** |
| AnkiConnect older than 6 | `Error::BadResponse("AnkiConnect version {v} < 6")` | same arm | the version message, exit 1 |
| `media_dir` round-trip fails | whatever `media_dir()` returns | same arm | same, exit 1 |
| Graphics protocol detection fails | swallowed by `.ok()` in `detect_picker` | `run` | no image pane; nothing is reported |
| Unknown `theme` name, or unparseable `[styles.*]` colour | `Error::Config` from `ThemeSource::new` or `ClassMap::new` | `App::with_omarchy(...)?` returns from `run` directly, after the alt screen has been entered and before the teardown block | nothing, and the alt screen is not restored; exit 1 |
| `app.start()` fails (initial `getDeckStats`) | any `Error` | `app.start()?` **propagates** — it is above the funnel | no error screen at all; teardown restores the shell, nothing is printed, exit 1 (2 for `Unreachable`) |
| Any action error under `handle`/`type_key` | any `Error` | `event_loop`'s funnel: `app.screen = Screen::Error { message }` | the error panel, loop continues |
| `terminal.draw`, `event::poll` or `event::read` fails | `Error::Io` via `?` | propagates out of `event_loop`, ends the loop | teardown runs, nothing is printed, exit 1 |
| Panic anywhere | not an `Error` | the panic hook restores the terminal, then the default hook prints | the normal Rust panic message on a usable shell |

The two `eprintln!` lines in `run`'s `preflight` arm are the only place
in the whole program that writes an error message for the user to read:
`main` does not print, it only maps the `Error` to an exit code. Every
other failure above therefore exits *silently* with a status, which is
worth knowing before adding a new fatal check — if it should say
something, it has to say it itself. The funnel and the exit-code
mapping are described once, on
[Error funnel](/architecture/overview#error-funnel).

## Cost & blocking

The whole-program picture — single-threaded, `ureq` blocking in the
frame, `wait_for_current_card` sleeping inside the loop — is on
[Blocking model](/architecture/overview#blocking-model). Loop-local
facts:

- **One draw per iteration, unconditionally.** `terminal.draw` is
  called before the poll with no dirty check. Idle, that is a repaint
  every 200 ms — about five a second. Ratatui diffs against the
  previous buffer, so an unchanged frame writes nothing to the
  terminal; the cost is the widget-building work dispatched from
  `ui::draw`: the per-screen module under `ui` (`ui::review`,
  `ui::picker`, `ui::done` or `ui::error`) re-lays out the current
  `Screen` from scratch each time.
  This is also what makes the elapsed clock advance without a timer.
- **200 ms is the maximum input latency, not the frame time.**
  `event::poll` returns as soon as a key arrives, so a keypress is
  handled immediately; the timeout only bounds how long the loop waits
  before redrawing anyway.
- **A blocking client call swallows the interval.** While `handle` is
  inside a `guiAnswerCard` or a `wait_for_current_card`, no `poll` runs.
  Keys pressed during it queue in the terminal's input buffer and are
  drained one per iteration afterwards — which is why an impatient
  double-tap of `3` grades two cards rather than one.
- **`run` allocates almost nothing.** One `Config`, one agent, one
  terminal, one `App`, and a `PathBuf`, all once per process. The
  per-card and per-frame allocations all live in `app`, `render` and
  `ui`.

## Where to change it

- **New action:** add the variant to `Action` and its `Vec<KeyBinding>`
  field to `Keymap`, add the arm in `Keymap::action_for` (first match
  wins, so order decides precedence), then handle it in `App::handle`.
  `event_loop` needs no change — it dispatches whatever
  `config_keymap_action` returns. See [config.rs](/walkthrough/config)
  and [App state](/architecture/app-state).
- **New screen:** `run` needs no change either; the full checklist is
  [Adding a screen](/contributing/adding-a-screen).
- **Changing the poll interval:** the `Duration::from_millis(200)` in
  `event_loop` is the only knob. Lowering it raises the idle repaint
  rate and the CPU floor without improving key latency; raising it
  makes the elapsed clock visibly coarse. It is not configurable, on
  purpose.
- **Anything that must survive a panic:** it has to go in the hook in
  `run`, and it has to be infallible there.
- **A different startup check:** extend `preflight`. Keeping it generic
  over `AnkiClient` is what lets `preflight_returns_media_dir` test it
  against `FakeClient`; see [Fake client](/walkthrough/app/fake).

## Files in this module

Per-file detail: [run.rs](/walkthrough/run).
