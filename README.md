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

Pick a deck and press `space` to start reviewing, `1`–`4` to grade.
Nested decks show as a tree: `l`/`→` opens the selected deck's subdecks,
`h`/`←` closes it (or steps up to its parent when already closed). Selecting
any deck reviews its whole subtree, since Anki recurses into subdecks itself.
Press `esc` while reviewing to drop back to the picker — it refreshes the due
counts but keeps the tree's expanded shape and your place in it. `q` exits
tanki outright.
See `config.example.toml` for keybindings and options; copy it to
`~/.config/tanki/config.toml` to customize.

On cards that use Anki's *type-in-the-answer* (`{{type:Field}}`), an input
box appears on the front: type your answer and press `enter` to check it
(`space` types a space here, it does not reveal). The answer side shows a
character diff against the expected text. Comparison is case- and
whitespace-sensitive by default; relax it with `ignore_case` /
`ignore_whitespace` under `[type]` in your config.

Cloze cards work too: on `{{type:cloze:Field}}`, the expected answer is the
cloze deletion that particular card tests, matching desktop Anki.

## Card styling

Card HTML renders through a table mapping the CSS classes Anki templates emit
to terminal styles — labels uppercased, chips bracketed and dim, `<hr>` and
`.divider` as full-width rules, `<script>`/`<style>` and `display:none`
subtrees dropped rather than dumped as text. Retune or extend it per class
under `[styles."<class>"]` in your config.
