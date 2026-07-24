# tanki

A terminal reviewer for Anki. Drives Anki's own scheduler through the
AnkiConnect add-on, so every grade syncs exactly as it would on desktop.

## Requirements
- Anki running with the AnkiConnect add-on (listening on `:8765`).
- `mpv` on PATH for audio playback.
- A terminal supporting the kitty graphics protocol (kitty, ghostty) for
  full-resolution inline images. Other terminals fall back to the
  built-in half-block protocol, which renders images at lower
  resolution rather than as a text placeholder.

## Install
    cargo install --path .

## Usage
    tanki

Pick a deck (or "All due"), press `space` to reveal, `1`–`4` to grade.
See `config.example.toml` for keybindings and options; copy it to
`~/.config/tanki/config.toml` to customize.

On cards that use Anki's *type-in-the-answer* (`{{type:Field}}`), an input
box appears on the front: type your answer and press `enter` to check it
(`space` types a space here, it does not reveal). The answer side shows a
character diff against the expected text. Comparison is case- and
whitespace-sensitive by default; relax it with `ignore_case` /
`ignore_whitespace` under `[type]` in your config.
