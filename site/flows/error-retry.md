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
