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

## Files in this module

Per-file detail: [run.rs](/walkthrough/run).
