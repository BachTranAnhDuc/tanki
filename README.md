# tanki

A terminal reviewer for Anki. Drives Anki's own scheduler through the
AnkiConnect add-on, so every grade syncs exactly as it would on desktop.

## Requirements
- Anki running with the AnkiConnect add-on (listening on `:8765`).
- Audio plays through Anki itself: `r` replays the card's audio, and Anki's
  deck options decide whether it also plays by itself.
- A terminal supporting the kitty graphics protocol (kitty, ghostty) for
  full-resolution inline images. Other terminals fall back to the
  built-in half-block protocol, which renders images at lower
  resolution rather than as a text placeholder. Detection is by querying
  the terminal, so running inside a multiplexer that does not forward the
  graphics protocol (tmux without passthrough, herdr without
  `kitty_graphics = true`, …) also lands on half-blocks — the image
  pane's title says which protocol is in play. In herdr, add
  `kitty_graphics = true` under `[terminal]` in
  `~/.config/herdr/config.toml` and restart the herdr server. `image_width_percent` in
  the config sets how much of the card row the image takes (default 30%).
- A truecolor terminal (`COLORTERM=truecolor` or `24bit`) for the intended
  palette. Without it tanki snaps its colours to the nearest of the 256
  xterm colours, so tmux and older terminals stay readable. See
  [Themes](#themes).

## Install
    cargo install --path .

## Usage
    tanki

The picker lists your decks as a tree in one outline, with three count columns:
`new`, `lrn` and `due`, in Anki's queue colours, and a `·` for zero. Selection
starts on the `All due` row, where `space` reviews every root deck. `j`/`k`
moves, `space` starts reviewing, `l`/`→` opens the selected deck's subdecks,
`h`/`←` closes it (or steps up to its parent when already closed). Selecting any
deck reviews its whole subtree, since Anki recurses into subdecks itself. `q`
exits tanki outright.

    ┌─ Answer ──────────────────────────────────── Cloze Vocab ─┐
    │  phr-v                                                    │
    │  I'm going away next week, happy to show off my image!    │
    │  ✗ shew of  →  show off                                   │
    │  ───────────────────────────────────────────────────────  │
    │  show sth off                                             │
    │  show people something that you are proud of              │
    │                                                           │
    │  NOTE                                                     │
    │  Separable: show off my image / show my image off.        │
    └─ 12/35 ━━━━━━━━━━━━━━─────────────────── ↓ 2 more ─ 3:20 ─┘

       1 Again <1m     2 Hard 6m     3 Good 10m     4 Easy 4d

While reviewing, the card sits in one outline. The top edge says `Question` or
`Answer` and names the card type. The bottom edge is a progress bar, with the
cards you have answered out of the session's total and the time so far. Above
it are the card's own deck and the `new` / `lrn` / `due` counts of the deck you
picked, as they stood when the session began: they do not tick down as you
grade. Below it is the key that turns the card over (`space`, or `enter` on a
type-in card), then on the back a button for each grade the card offers, with
the interval it would schedule. The remaining keys are at the bottom, and only
the ones that work at that moment.

When the card is longer than the screen, the bottom edge says how many lines are
below: `↓ 14 more`. `j`/`k` or the arrows scroll by a line and `PgDn`/`PgUp` by
half of what is showing, as far as the last line.

A card with a hint (`{{hint:Field}}`) shows its label, `▸ Definition`. `Tab`
opens it in place and shuts it again. It is shut on every new card, and using it
does not change the grade.

When the answer repeats the question's sentence, the sentence stays where it is
as the card turns over. When it does not, one dim line of the question is kept
above the answer. A picture sits inside the card, to the right of the text; the
card grows so the picture's share comes on top of the text's 88 cells.

Terminals shorter than 16 rows drop the outline and merge what it carried into
one row, without the queue counts. The grades move to the bottom row, and what is
left to read is said on the rule above them.

Press `esc` while reviewing to drop back to the picker — it refreshes the due
counts but keeps the tree's expanded shape and your place in it. `s` suspends
the card in Anki and moves straight on to the next one *without* recording a
grade, so after a suspend the summary's grade percentages describe only the
cards you answered and can add up to less than 100 %. `u` undoes the last
grade and takes it back off the session's tally as well, so an undone answer
is not counted twice. Finishing a deck ends on a summary: cards answered, time
and average per card, and one bar per grade with its count and share of the
session. A failed call to Anki shows as a red `Error` box with Anki's own
message, where `q` quits, `esc` goes back to the picker, and `r` retries
— retry abandons the current card and the session's counts and clock with it,
returning to the picker, so an error raised mid-review is not resumable.

See `config.example.toml` for keybindings and options; copy it to
`~/.config/tanki/config.toml` to customize.

On cards that use Anki's *type-in-the-answer* (`{{type:Field}}`), a `❯` prompt
appears where the card's template asks for the answer. Type it and press
`enter` to check it (`space` types a space here, it does not reveal). Letters are
the answer while you type, so `Ctrl+R` replays, `Ctrl+S` suspends and `Ctrl+C`
quits; `Tab`, `esc`, the arrows and `PgUp`/`PgDn` work as they do elsewhere. These
keys are fixed, whatever `[keys]` says. The result takes the prompt's place:

- `✓ show off` when it matches, and the card's outline turns green;
- `✗ shew of  →  show off` when it does not, and the outline turns red. What you
  got wrong is struck through and what you missed is underlined; an answer that
  is mostly wrong is struck through whole;
- nothing, when you typed nothing.

Comparison is case- and
whitespace-sensitive by default; relax it with `ignore_case` /
`ignore_whitespace` under `[type]` in your config.

Cloze cards work too: on `{{type:cloze:Field}}`, the expected answer is the
cloze deletion that particular card tests, matching desktop Anki.

## Card styling

Card HTML renders through a table mapping the CSS classes Anki templates emit
to terminal styles — labels uppercased, a row of chips joined with ` · `, `<hr>` and
`.divider` as full-width rules, a blank line before each section, the headword in
the labels' colour and the source as one dim line, `<script>`/`<style>` and
`display:none` subtrees dropped rather than dumped as text. A table wraps inside
its cells to fit the card; where its columns would get too narrow to read, each
row becomes `Header: value` lines instead. Retune or extend it per class
under `[styles."<class>"]` in your config. That table covers card HTML only;
the interface's own colours — the outline, the queue counts, the grades — come
from the theme below, and so do the card-content
defaults (cloze, code, labels, links).

## Themes

`theme = "…"` in `config.toml` picks the colours:

| theme | look |
| --- | --- |
| `omarchy` (default) | the theme [Omarchy](https://omarchy.org) has selected, dark or light |
| `catppuccin` | Omarchy's Catppuccin; also what `omarchy` falls back to |
| `tokyo-night` | Omarchy's Tokyo Night |
| `kanagawa` | Omarchy's Kanagawa |

`omarchy` reads the selected theme's own colours from
`~/.local/state/omarchy/current/theme/colors.toml`, so it works with every
Omarchy theme, including ones you made or copied. Switch theme while tanki is
running and everything on screen follows, the card included; your scroll
position and typed answer stay. With no Omarchy, or no colours it can read, it
uses `catppuccin`. A name pins that theme and ignores Omarchy.

A colour that would be hard to read is made lighter or darker, keeping its hue,
until text has a contrast of 4.5:1 with what is behind it and lines and bars
3:1. Code blocks use the theme's colours too.

Everything is drawn on your terminal's own background, with a tint only under
the buttons, the keys and the selected deck, so a translucent terminal and kitty graphics keep
working. An unknown name stops tanki at startup and lists the valid ones.

## Licence

[MIT](LICENSE)
