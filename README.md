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

The picker is a tinted `D E C K S` panel listing your decks as a tree with
three right-aligned count columns — `new`, `lrn`, `due`, in Anki's queue
colours and dim at zero — and a `✓` on any deck with nothing left due. Above
it, the `T A N K I` wordmark row carries the collection's own totals as
chips. Selection starts on the `All due` row, where `space` reviews every
root deck; the selected row has a raised tint and an accent rail. Below it,
`j`/`k` moves, `space` starts reviewing, `l`/`→` opens the selected deck's
subdecks, `h`/`←` closes it (or steps up to its parent when already
closed). Selecting any deck reviews its whole subtree, since Anki recurses
into subdecks itself. `q` exits tanki outright. The picker, the review
screen and the key hints share one reading column at most 88 cells wide,
centred on wider terminals.

While reviewing, the header row shows the card's own deck as a
`›`-separated breadcrumb, and on the right the queue split of the deck you
picked as it stood when the session began as `NEW` / `LRN` / `DUE` chips — a
snapshot, not a live count: it does not tick down as you grade, and on a
parent deck or `All due` it belongs to the whole subtree rather than to the
card's deck in the breadcrumb. Under it, a hairline of progress through the
session. The card is a tinted panel headed `Q U E S T I O N` on the front and
`A N S W E R` on the back, with the card type named on the right and a left
rail in the state's colour; its footer carries `n/total` answered — the
total being the same entry snapshot — and the elapsed `m:ss`. Revealing
keeps the question as a dim one-line recap above a rule. Under the card sits
one action: a full-width pill naming the key that turns the card over
(`space`, or `enter` on a type-in card), then on the back four equal pills —
`1` `AGAIN` / `2` `HARD` / `3` `GOOD` / `4` `EASY` — each showing the
interval it would schedule, one pill per button the card actually offers. The
remaining keys sit below as keycap hints; a row too narrow for all of them
drops whole hints from the right. An image renders in its own framed pane
beside the text, labelled with the graphics protocol and the source pixel
size; the column grows so the picture's share comes on top of the
88 cells of text. Terminals shorter than 22 rows drop the card's panel and
merge the header and progress into one row: the `QUESTION` / `ANSWER` word,
the deck, the card type, `n/total`, a short gauge and the clock. That row has
no space left for the queue split, which is the one thing the compact layout
gives up; the grades there are one row of `again` / `hard` / `good` / `easy`
with their intervals. Columns narrower than 50 cells keep that one-row form
for the same reason.

Press `esc` while reviewing to drop back to the picker — it refreshes the due
counts but keeps the tree's expanded shape and your place in it. `s` suspends
the card in Anki and moves straight on to the next one *without* recording a
grade, so after a suspend the summary's grade percentages describe only the
cards you answered and can add up to less than 100 %. `u` undoes the last
grade and takes it back off the session's tally as well, so an undone answer
is not counted twice. Finishing a deck ends on a summary panel: cards
answered, elapsed and average per card as three stats, and one bar per grade
with its count and share of
the session. A failed call to Anki shows as an `error` screen carrying Anki's
own message, where `q` quits, `esc` goes back to the picker, and `r` retries
— retry abandons the current card and the session's counts and clock with it,
returning to the picker, so an error raised mid-review is not resumable.

See `config.example.toml` for keybindings and options; copy it to
`~/.config/tanki/config.toml` to customize.

On cards that use Anki's *type-in-the-answer* (`{{type:Field}}`), a tinted
input field with a `❯` prompt appears under the card on the front: type
your answer and press `enter`
to check it (`space` types a space here, it does not reveal). The answer side
replaces it with a character diff of what you typed against the expected
text, on one row when both fit and stacked on two when they do not. Stacking
is not unlimited: each of those two rows is indented and labelled, so an
expected answer longer than the terminal width less eight cells is still
clipped on the right of its own row. Comparison is case- and
whitespace-sensitive by default; relax it with `ignore_case` /
`ignore_whitespace` under `[type]` in your config.

Cloze cards work too: on `{{type:cloze:Field}}`, the expected answer is the
cloze deletion that particular card tests, matching desktop Anki.

## Card styling

Card HTML renders through a table mapping the CSS classes Anki templates emit
to terminal styles — labels uppercased, chips bracketed and dim, `<hr>` and
`.divider` as full-width rules, `<script>`/`<style>` and `display:none`
subtrees dropped rather than dumped as text. Retune or extend it per class
under `[styles."<class>"]` in your config. That table covers card HTML only;
the interface's own colours — the `QUESTION` / `ANSWER` states, the queue
counts, the grades — come from the theme below, and so do the card-content
defaults (cloze, code, labels, links).

## Themes

`theme = "…"` in `config.toml` picks the palette:

| theme | look |
| --- | --- |
| `omarchy` (default) | follows the theme [Omarchy](https://omarchy.org) has selected |
| `catppuccin` | Catppuccin Mocha, mauve accent; also what `omarchy` falls back to |
| `tokyo-night` | Tokyo Night, blue accent |
| `kanagawa` | Kanagawa, oni-violet accent on warm ink panels |

`omarchy` reads `~/.local/state/omarchy/current/theme.name` and uses the
matching palette: `catppuccin`, `tokyo-night` and `kanagawa`, including copies
of them such as `kanagawa-walls`. It follows a switch while tanki is running
(the card on screen keeps its text colours until the next card).
On a machine without Omarchy, with an Omarchy theme tanki has no palette for
(`rose-pine`, `nord`, …) or with a light one (`catppuccin-latte`), it uses
`catppuccin`, which is dark, so on a light terminal pin a theme by name or
expect dark panels. A name pins that palette and ignores Omarchy.

Every theme only tints the card, deck list, pills and selected row over your
terminal's own background, so a translucent terminal and kitty graphics keep
working. Code blocks are highlighted with a syntax theme chosen to stay
readable on the active palette. An unknown name stops tanki at startup and
lists the valid ones. The base colours of each palette follow the Omarchy
and anki-awesome card stylesheets, so tanki and the cards read as one set;
semantic colours are adjusted for contrast.
