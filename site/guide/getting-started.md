# Getting started

tanki is a terminal reviewer for Anki. It drives Anki's own scheduler
through the [AnkiConnect](https://ankiweb.net/shared/info/2055492159)
add-on, so every grade syncs exactly as it would from the desktop app.

## Requirements

- Anki running with the AnkiConnect add-on listening on `:8765`.
- Card audio plays through Anki, so tanki needs no player of its own.
- A terminal supporting the kitty graphics protocol (kitty, ghostty) for
  full-resolution inline images. Other terminals fall back to a
  built-in half-block protocol, at lower resolution.

## Install

```sh
cargo install --path .
```

## Run

```sh
tanki
```

The picker lists your decks as a tree with three right-aligned count
columns — `new`, `lrn`, `due` — and a `✓` on any deck with nothing left
due. See [Architecture overview](/architecture/overview) for how the
picker, review screen, and summary fit together, or
[Configuration](/guide/configuration) to customize keybindings and
card styling.
