# `run.rs`

Owns everything between process start and the interactive loop:
AnkiConnect preflight, terminal graphics/raw-mode/alt-screen setup and
teardown (including on panic), and the event loop that turns key
presses into `App` actions and redraws.

## Public surface

| Item | Signature | Purpose |
|---|---|---|
| `preflight` | `pub fn preflight<C: AnkiClient>(client: &C) -> Result<PathBuf>` | Checks the AnkiConnect version, returns the media directory |
| `run` | `pub fn run() -> Result<()>` | Loads config, runs preflight, drives the terminal UI to completion |

`is_ctrl_c` and `event_loop` are private (`fn`, no `pub`) and are
covered here as part of `run`'s internal walkthrough since they're
inseparable from it.

## Internal walkthrough

`preflight` is the smallest possible AnkiConnect handshake: call
`client.version()`, reject anything below `6` with `Error::BadResponse`
(older AnkiConnect versions don't support the endpoints tanki needs),
then call `client.media_dir()` and return it. It's generic over
`AnkiClient` rather than hard-coded to `HttpAnkiClient` specifically so
tests can pass a `FakeClient` (`src/app/fake.rs`) instead of hitting
real HTTP — see [run.rs's tests](#tests) below.

`run` sequences six things, in an order that matters:

1. **`Config::load()`** and construct `HttpAnkiClient` from
   `config.anki_url`. No terminal state has been touched yet, so any
   config error can just return normally — `main`'s `eprintln!`-based
   error path (see [Entry point](/walkthrough/entry-point)) still
   applies.
2. **`preflight(&client)`**. This runs a plain synchronous HTTP call
   *before* raw mode or the alternate screen are entered, specifically
   so that its `eprintln!` diagnostics — the error itself plus "Start
   Anki (with the AnkiConnect add-on) and try again." — land in the
   user's normal scrollback instead of being erased when the alternate
   screen is torn down. Doing this after `EnterAlternateScreen` would
   mean the last thing printed to the *real* terminal is nothing
   useful.
3. **`detect_picker()`**, also before the alternate screen. It wraps
   `Picker::from_query_stdio()`, the ratatui-image call that queries the
   terminal (via stdio escape sequences) to detect which graphics protocol
   it supports (Kitty, iTerm2, Sixel, or none). It has to run while
   stdin/stdout are still the user's real terminal in its normal mode —
   after `EnterAlternateScreen` and raw mode the same query could interact
   oddly with the alternate buffer. Failure here is not fatal:
   `.ok()` discards the error and `app.picker` is simply `None`,
   meaning images silently degrade to no rendering rather than
   blocking startup. One case needs care: a terminal that drops the
   query (tmux without passthrough) makes `from_query_stdio` return a
   half-block picker with no capabilities while its worker thread stays
   blocked on stdin, and that thread later restores cooked mode over the
   raw mode set in step 4. When the capability list is empty,
   `detect_picker` therefore writes a DA1 query (`ESC [ c`, which tmux
   answers) and sleeps 300 ms, so the thread finishes first.
4. **Terminal setup**: `enable_raw_mode()` (so key presses arrive one
   at a time instead of line-buffered), then
   `execute!(stdout, EnterAlternateScreen)` (so tanki gets a private
   screen buffer that's restored to the shell's scrollback on exit),
   then wrap stdout in a `CrosstermBackend` and construct the
   `ratatui::Terminal`.
5. **Panic hook**: `std::panic::take_hook()` captures the *previous*
   hook (so its output — the actual panic message and backtrace — is
   preserved), and installs a new one that first disables raw mode and
   leaves the alternate screen, then delegates to the saved hook. Without
   this, a panic mid-review would leave the user's terminal in raw
   mode with the alternate screen still active — an unusable shell
   until they blindly type `reset`.
6. **`App::new` + `event_loop`**, then unconditional teardown
   (`disable_raw_mode`, `LeaveAlternateScreen`, `show_cursor`) and
   returning `loop_result`. Teardown runs whether or not the loop
   errored, because the `?` operator is deliberately not used between
   `event_loop` and the three teardown calls — `loop_result` is stored
   and returned only after the terminal is restored.

`is_ctrl_c` is a two-line helper checked *before* anything else in the
key-handling branch inside `event_loop`. Its doc comment explains why
it exists as a special case rather than going through the normal
keymap: when `App::is_typing()` is true (the type-in-the-answer
screen), every printable key including `c` is captured as literal
input text, so there is no configured binding that could ever mean
"quit" while typing. Ctrl-C is checked ahead of that typing branch so
it always means "quit," regardless of screen or focus.

`event_loop` itself is the crate's central dispatch loop:

- `app.start()?` once, before the loop, to kick off loading (deck
  stats, etc.).
- Each iteration: `terminal.draw(|f| draw(f, app))` renders the
  current state ([`ui::draw`](/walkthrough/ui/index)), then
  `event::poll(Duration::from_millis(200))` waits up to 200ms for
  input. The poll timeout, not a blocking read, is what lets the loop
  redraw periodically even with no key presses (used for background
  state like elapsed-time-based hints).
- On a `Event::Key` with `KeyEventKind::Press` (crossterm reports both
  press and release on some platforms; only press should trigger an
  action), the action is resolved in strict priority order: `is_ctrl_c`
  first, then `app.is_typing()` routes to `app.type_key(key)`,
  otherwise `app.config_keymap_action(key)` looks up the configured
  binding and calls `app.handle(action)`.
- Any `Err` from that call is converted into `Screen::Error { message
  }` rather than propagated — a mid-review failure (e.g. AnkiConnect
  drops) surfaces as an in-app error screen instead of crashing the
  whole process. See [Error & retry](/flows/error-retry).
- The loop exits via `app.should_quit()`, checked after handling —
  never via a `break` embedded in the action match itself.

## Key excerpts

The action-resolution priority chain — the one place that encodes
"Ctrl-C always wins, then typing mode, then the configured keymap":

```rust
let result = if is_ctrl_c(key) {
    app.handle(Action::Quit)
} else if app.is_typing() {
    app.type_key(key)
} else if let Some(action) = app.config_keymap_action(key) {
    app.handle(action)
} else {
    Ok(())
};
```

The panic hook, which exists purely to undo terminal setup before a
panic's default output prints to a screen the user can't scroll or
read from:

```rust
let default_hook = std::panic::take_hook();
std::panic::set_hook(Box::new(move |info| {
    let _ = disable_raw_mode();
    let _ = execute!(std::io::stdout(), LeaveAlternateScreen);
    default_hook(info);
}));
```

## Callers / callees

`run::run` is called only from [`main`](/walkthrough/entry-point). It
constructs an `HttpAnkiClient` ([Anki client](/walkthrough/anki/client))
and an [`App`](/walkthrough/app/state), and its event loop calls
`app.handle`/`app.type_key`/`app.config_keymap_action`
([App state](/walkthrough/app/state) /
[Review actions](/walkthrough/app/review-actions)) and
[`ui::draw`](/walkthrough/ui/index) every iteration.

## Tests

`run.rs`'s `#[cfg(test)]` module has two tests: `preflight_returns_media_dir`
constructs a `FakeClient` with empty deck/card lists and asserts
`preflight` returns the fake's hard-coded `/tmp` media directory —
pinning that `preflight` is generic enough to run without real HTTP.
`ctrl_c_is_a_hard_quit` asserts `is_ctrl_c` returns `true` for
Ctrl+C and `false` for a plain `c`, pinning the exact modifier check
that the priority-chain excerpt above depends on.

## See also

- [Event loop](/architecture/event-loop)
- [Error & retry](/flows/error-retry)
