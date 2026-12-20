# Flow: error and retry

An action fails somewhere inside `App::handle`, the event loop turns the
returned `Err` into `Screen::Error`, and the reviewer picks one of the
ways back out — quit, the picker, or a retry that re-asks Anki.

## Preconditions

None beyond "the event loop is running". The funnel is
screen-independent: `Picker`, `Review`, `Done` and `Error` itself all
dispatch through the same `App::handle` call in `run::event_loop`, and
every one of them can raise. Typing an answer routes through
`App::type_key` instead, which returns the same `Result` and is funnelled
identically.

The one thing that must already have happened is `app.start()`. It runs
*before* the loop body, and its `?` propagates instead of being funnelled
— see [Error funnel](/architecture/overview#error-funnel) for the
asymmetry.

## Sequence

```mermaid
sequenceDiagram
    participant U as User
    participant EL as event_loop
    participant A as App
    participant AC as AnkiConnect
    participant D as ui::draw

    U->>EL: key press
    EL->>A: app.handle(action)
    A->>AC: the action's call (e.g. guiAnswerCard)
    AC-->>A: Err(Error::AnkiConnect(msg))
    A-->>EL: Err(e)
    Note over EL: run::event_loop owns the funnel:<br/>app.screen = Screen::Error { message: e.to_string() }<br/>App never assigns this screen itself
    EL->>D: draw(f, app)
    D-->>U: draw_error — Anki's message verbatim, "r retry  q quit"

    alt q (or ctrl-c, or space/enter)
        U->>EL: Action::Quit
        Note over A: quit = true — loop breaks, run() restores the terminal
    else esc — Action::Back
        U->>A: return_to_picker()
        A->>AC: guiDeckBrowser (swallowed), deckNamesAndIds + getDeckStats
        Note over A: card torn down — reviewed / grades / started kept,<br/>saved_picker shape and selection restored
    else r — Action::Replay
        U->>A: leave_card() + reset + start()
        A->>AC: guiDeckBrowser (swallowed), deckNamesAndIds + getDeckStats
        Note over A: card torn down — reviewed = 0, grades = [0#59; 4],<br/>last_ease = None, started = now, saved_picker = None
    end
```

## Step by step

| Step | Trigger | AnkiConnect call | App mutation | Drawn |
|---|---|---|---|---|
| 1. dispatch | a key press that `Keymap::action_for` resolves | — | — | the previous frame is still on screen |
| 2. the call fails | `HttpAnkiClient::invoke` in `src/anki/client.rs` | whatever the action needed — `guiShowAnswer`, `guiAnswerCard`, `guiDeckReview`, `guiCurrentCard`, `deckNamesAndIds`, `getDeckStats` | none — the mutation the action wanted never runs | — |
| 3. `Err` unwinds | `?` in `grade` / `reveal` / `advance_deck_or_finish` / `return_to_picker`, then out of `App::handle` | — | **none.** `App` has no `Screen::Error` assignment anywhere in `src/app/state/` | — |
| 4. the funnel | `if let Err(e) = result` in `run::event_loop` | — | `app.screen = Screen::Error { message: e.to_string() }` — the `thiserror` `Display` string, so `Error::AnkiConnect` contributes `"AnkiConnect returned an error: …"` | — |
| 5. redraw | top of the next loop iteration, unconditional | — | — | `draw_error` in `src/ui/error.rs`: a tinted panel centred in a 72-cell column with a red `theme.type_bad` rail and the letter-spaced title `E R R O R`, the message verbatim and wrapped (`Wrap { trim: false }`) with the panel sized to fit it, and a keycap hint row |
| 6. `q` | `Action::Quit`, intercepted in `App::handle` before screen dispatch | — | `quit = true` and nothing else — no `leave_card`, so Anki stays parked in its own reviewer | last frame; `should_quit` breaks the loop and `run` restores the terminal |
| 7. `esc` | `Action::Back` → `return_to_picker` | `guiDeckBrowser` (swallowed), then `deckNamesAndIds` + `getDeckStats` | `audio.stop()`, `image = None`, `image_label = None`, `scroll = 0`, `deck_queue.clear()`, then the tree is rebuilt and `saved_picker.take()`'s expanded paths and selection are reapplied. `reviewed`, `grades`, `last_ease`, `started`, `session_total` and the `queue_*` split all **survive** | `draw_picker` — or `draw_done` if the rebuilt tree is empty, still reporting the abandoned session's counts and its running clock |
| 8. `r` (retry) | `Action::Replay` → `leave_card`, then `start` | same two: `guiDeckBrowser` (swallowed), then `deckNamesAndIds` + `getDeckStats` via `App::start` | the same `leave_card` teardown, plus `reviewed = 0`, `grades = [0; 4]`, `last_ease = None`, `started = Instant::now()`, `saved_picker = None`. `session_total` and the `queue_*` split are left stale until the next session starts and `handle_picker` overwrites them | `draw_picker`, or `draw_done` with a zeroed summary and a `0:00` clock when nothing is due |
| 9. space / enter | `Action::Reveal` on the `Done`/`Error` arm | — | `quit = true` | same as `q`; the hint row does not advertise this |

Both ways out re-fetch the deck list — the difference is not *whether*
Anki is re-asked but what the app keeps. `esc` treats the error as an
interruption of a session worth returning to, so it restores the tree
shape it saved on entry; `r` treats it as the end of that session, so it
drops the shape and zeroes the clock. Without the zeroing, an error hit
at 6:12 and retried ten minutes later would report the same cards at
16:12, because `done_screen` reads a clock nothing else resets.

`r` is `Keymap::replay`, the same binding that replays audio mid-review.
On `Screen::Review` it calls `AudioPlayer::play_all`; on `Done` and
`Error` the action is reused to mean "re-ask Anki". One binding, two
meanings, selected by the screen — see
[`Action`](/walkthrough/config) and the `Done`/`Error` arm of
[`handle`](/walkthrough/app/state).

`esc` works on this screen but the hint row only offers `r` and `q`. The
title is the literal word `ERROR`, not a guess at a cause: this screen
catches every action failure, so naming one the message might contradict
would be worse than naming none.

## Error branches

The taxonomy. Not every failure reaches `Screen::Error`: several sites
deliberately eat an `Err`, and several more fail before the terminal is
in a state that could show one.

| Failure | Raised as | Handled where | User sees |
|---|---|---|---|
| Any `AnkiClient` call inside an action — HTTP refused | `Error::Unreachable(url)` from `invoke`'s `send_json` mapping | funnelled by `run::event_loop` | `Screen::Error` with `could not reach Anki at … (is Anki running with AnkiConnect?)` |
| Any `AnkiClient` call inside an action — Anki answered with an `error` field | `Error::AnkiConnect(msg)` | funnelled by `run::event_loop` | `Screen::Error` with `AnkiConnect returned an error: <msg>` |
| Response unparseable, or `result` missing | `Error::BadResponse(_)` from `read_json` / `serde_json::from_value` / the missing-`result` check | funnelled by `run::event_loop` | `Screen::Error` with `unexpected AnkiConnect response: …` |
| `Config::load` — malformed `config.toml`, or no home directory | `Error::Config(_)`; a non-`NotFound` read error becomes `Error::Io` | `Config::load()?` on the first line of `run`, before raw mode is enabled | nothing drawn. The error reaches `main`, exit code `1`. A *missing* file is not a failure — it yields `Config::default()` |
| `preflight` — Anki not running | `Error::Unreachable(url)` from `client.version()` | `run` prints `tanki: <error>` and a "Start Anki (with the AnkiConnect add-on) and try again." hint to stderr, then returns the error | stderr only, exit code **`2`** — the one variant `main` distinguishes, so a wrapper script can tell "Anki wasn't running" from everything else |
| `preflight` — AnkiConnect older than 6, or `getMediaDirPath` failing | `Error::BadResponse("AnkiConnect version N < 6")`, or whatever `media_dir` raised | same stderr path in `run` | stderr only, exit code `1` |
| `App::with_omarchy` — a `theme` naming no built-in theme | `Error::Config` from `ThemeSource::new`, worded `unknown theme "…" (expected one of: omarchy, catppuccin, tokyo-night, kanagawa)` | `App::with_omarchy(...)?` in `run` | the same as the row below: nothing drawn, exit code `1`, the shell left in the alternate screen |
| `App::new` — an unparseable `[styles.*]` colour | `Error::Config` from `ClassMap::new`, worded `unknown colour "…" (expected a colour name or #rrggbb)` and prefixed with the offending class | `App::new(...)?` in `run` | nothing drawn, exit code `1`. Note this `?` fires *after* `enable_raw_mode` and `EnterAlternateScreen` and returns past `run`'s restore calls — the mis-typed colour is loud, but the shell is left to `reset` |
| `app.start()?` — the first `deck_stats` round-trip | any of the three AnkiConnect variants | `event_loop`'s own `?`, one line above the funnel | **no error screen.** The `Err` leaves `event_loop`, `run` restores the terminal, `main` exits `1`/`2`. Every failure after this line gets a screen and this one does not — [Error funnel](/architecture/overview#error-funnel) |
| `gui_current_card` when the reviewer has no active card | AnkiConnect raises `Gui review is not currently active.`, matched on `msg.contains("review is not currently active")` | **swallowed** in `HttpAnkiClient::gui_current_card`, mapped to `Ok(None)` | nothing. `None` is the honest answer — no active card — and `advance_deck_or_finish` moves to the next deck or to `Done` |
| `gui_deck_browser` on the way out of a card | `Error::AnkiConnect`/`Unreachable`/`BadResponse` | **swallowed** by `let _ = self.client.gui_deck_browser()` in `App::leave_card` | nothing. Leaving Anki's reviewer is best-effort desktop sync; failing to is no reason to trap the reviewer on a card they are leaving anyway |
| `AudioPlayer::play_all` — `mpv` not installed, or the file will not play | `Error::Io` from `Command::spawn` | **swallowed** by `let _ = self.play(...)` in `play_all` | nothing. A silent card is a smaller failure than an unreviewable one, so a missing `mpv` must not end the session |
| `TypeAnswerState::unsupported` — cloze type-in whose ordinal is unresolvable, or a <code v-pre>{{type:Field}}</code> naming a field the note does not have | not an `Error` at all: `cards_info`'s `Result` is discarded with `.ok()`, and the miss becomes `unsupported: Some(note)` | `build_type_answer` in `src/app/state/typing.rs` | a note explaining the degradation instead of an input box. `is_typing` returns `false`, so **this one card** falls back to a plain reveal and the session continues |
| `guiUndo` with nothing to undo, or `suspend` failing | any AnkiConnect variant | **swallowed** by the `.is_ok()` guards in `handle_review` | nothing; the current card stays. `guiUndo` errors when Anki's history is empty, and a stray `u` must not end a session |
| `load_image` — missing or undecodable media | `Error::Media(_)` | swallowed by `if let Ok(img) = crate::media::load_image(...)` in `enter_front` and `reveal` | the card without its image pane; see [Image render](/flows/image-render) |
| A panic anywhere below the hook's installation | not an `Error` | the hook `run` installs after entering the alternate screen: `disable_raw_mode`, `LeaveAlternateScreen`, then chain to the saved `default_hook` | the panic message on a restored terminal. The process ends on the panic, never reaching `main`'s exit-code match |
| Terminal I/O — `terminal.draw`, `event::poll` or `event::read` failing | `Error::Io`, via `#[from] std::io::Error` on the `Error` enum | nobody; the `?` ends `event_loop` | nothing new drawn. Unlike `App::new`, this one returns *through* `loop_result`, so `run`'s `disable_raw_mode` / `LeaveAlternateScreen` / `show_cursor` still run before `main` exits `1` |

## Edge cases

- **An error raised mid-review is never resumable.** Both exits go
  through `leave_card`, which clears `deck_queue` and asks Anki to leave
  its reviewer; the card that was on screen is gone either way. `esc`
  keeps the counters and the clock but not the queue, so it lands on the
  picker at deck selection, not on the card that failed.
- **The failed action may have half-committed.** `grade` books
  `grades[ease - 1]` and `last_ease` as soon as `guiAnswerCard` returns
  `Ok`, and `grade_advance` increments `reviewed` before it asks for the
  next card. So if `wait_for_current_card` is what fails, the answer is
  recorded in Anki *and* fully tallied in tanki — and then `r` zeroes
  the tally. The Anki-side grade stands; only tanki's session summary
  forgets it.
- **A retry that fails again.** `start`'s `deck_stats` propagates, the
  same `if let Err(e)` catches it, and `Screen::Error` is reassigned with
  the *new* message. The reviewer stays on the error screen and can press
  `r` again indefinitely; there is no retry counter and no backoff.
- **A retry that finds nothing due** lands on `Screen::Done` with a
  zeroed summary rather than the picker, because `start` short-circuits an
  empty `DeckTree`. A following `esc` then rebuilds the tree from scratch:
  `saved_picker` was cleared by the retry, so the abandoned session's
  expansion is not restored.
- **An error while typing an answer.** `event_loop` chooses `type_key`
  over the keymap on `app.is_typing()`, and `type_key`'s `enter` and `esc`
  arms both propagate. Once the funnel assigns `Screen::Error` the screen
  is no longer `Review`, so `is_typing` goes `false` and the next key is
  read as a binding again — `r` retries rather than typing an `r`. The
  typed input dies with the card; see [Type answer](/flows/type-answer).
- **`ctrl-c` from the error screen** is checked before the keymap by
  `is_ctrl_c` in `src/run.rs` and dispatches `Action::Quit`, which
  `App::handle` intercepts before the `Done`/`Error` arm ever sees it.
  Same teardown as `q`: none.
- **The message is Anki's own text, verbatim.** `draw_error` does not
  rewrite, truncate or classify it — a long AnkiConnect error is wrapped
  rather than clipped, because the tail is usually the part that names the
  cause. Which also means the screen shows whatever wording the installed
  AnkiConnect uses, and tanki only adds the variant's prefix.
- **A blocked `ureq` call blocks the redraw.** The failing request is
  synchronous and on the draw loop's thread, so the terminal keeps
  showing the pre-keypress frame for as long as the request takes to
  fail; the error screen appears only once the call returns. See
  [Blocking model](/architecture/overview#blocking-model).

## Source anchors

In call order:

- `Error`, `Result<T>` and the `#[from] std::io::Error` conversion —
  `src/error.rs`
- `HttpAnkiClient::invoke` (the `Unreachable` / `AnkiConnect` /
  `BadResponse` split) and `gui_current_card`'s
  `"review is not currently active"` swallow — `src/anki/client.rs`
- `Config::load` — `src/config.rs`
- `run::preflight` and `run::run` (stderr hint, raw mode, panic hook,
  `App::new(...)?`, teardown ordering) — `src/run.rs`
- `ThemeSource::new` — `src/render/source.rs`; `Theme::named` — `src/render/theme.rs`; `ClassMap::new` — `src/render/class_style.rs`
- `run::event_loop` — `is_ctrl_c`, `app.start()?`, and the
  `if let Err(e) = result` funnel — `src/run.rs`
- `App::handle`'s `Done`/`Error` arm and `App::start` —
  `src/app/state/mod.rs`
- `App::leave_card`, `App::grade`, `App::grade_advance` and the
  `.is_ok()` guards in `App::handle_review` — `src/app/state/review.rs`
- `App::return_to_picker` — `src/app/state/picker.rs`
- `build_type_answer` — `src/app/state/typing.rs`
- `AudioPlayer::play_all` — `src/media/audio.rs`
- `draw_error` — `src/ui/error.rs`
- `main` — `src/main.rs`

Module-level context: [Event loop](/architecture/event-loop),
[App state](/architecture/app-state),
[Anki client](/architecture/anki-client). Per-file detail:
[`run.rs`](/walkthrough/run), [`error.rs`](/walkthrough/error),
[`anki/client.rs`](/walkthrough/anki/client),
[`ui/error.rs`](/walkthrough/ui/done-and-error).
