# tanki

A terminal reviewer for Anki. Drives Anki's own scheduler through the
AnkiConnect add-on, so every grade syncs exactly as it would on desktop.

## Requirements
- Anki running with the AnkiConnect add-on (listening on `:8765`).
- `mpv` on PATH for audio playback.
- A terminal supporting the kitty graphics protocol (kitty, ghostty) for
  full-resolution inline images. Other terminals fall back to the
  built-in half-block protocol, which renders images at lower
  resolution rather than as a text placeholder. Detection is by querying
  the terminal, so running inside a multiplexer that does not forward the
  graphics protocol (tmux without passthrough, herdr without
  `experimental.kitty_graphics`, …) also lands on half-blocks — the image
  pane's title says which protocol is in play. `image_width_percent` in
  the config sets how much of the card row the image takes (default 30%).

## Install
    cargo install --path .

## Usage
    tanki

The picker lists your decks as a tree with three right-aligned count columns
— `new`, `lrn`, `due`, in Anki's queue colours and dim at zero — and a `✓`
on any deck with nothing left due; the top row carries the collection's own
totals. Selection starts on the `All due` row, where `space` reviews every
root deck; below it, `j`/`k` moves, `space` starts reviewing, `l`/`→` opens
the selected deck's subdecks, `h`/`←` closes it (or steps up to its parent
when already closed). Selecting any deck reviews its whole subtree, since
Anki recurses into subdecks itself. `q` exits tanki outright.

While reviewing, the status row shows the card's own deck as a `›`-separated
breadcrumb, and on the right the queue split of the deck you picked as it
stood when the session began — a snapshot, not a live count: it does not tick
down as you grade, and on a parent deck or `All due` it belongs to the whole
subtree rather than to the card's deck in the breadcrumb. Under it, a hairline
of progress through the session, `n/total` answered — the total being the same
entry snapshot — and the elapsed `m:ss`. The card sits in one box titled
`question` on the front and `answer` on the back, with the card type named on
the right; revealing keeps the question as a dim one-line recap above a rule.
`1`–`4` grades, from a single row of `again` / `hard` / `good` / `easy`
carrying the interval each would schedule, one entry per button the card
actually offers. An image renders in its own pane beside the text, labelled
with the graphics protocol and the source pixel size. Terminals shorter than
20 rows drop the card's frame and merge the status and progress rows into one:
the `question` / `answer` word, the deck, the card type, `n/total`, a short
gauge and the clock, all on the top row. That row has no space left for the
queue split, which is the one thing the compact layout gives up.

Press `esc` while reviewing to drop back to the picker — it refreshes the due
counts but keeps the tree's expanded shape and your place in it. `s` suspends
the card in Anki and moves straight on to the next one *without* recording a
grade, so after a suspend the summary's grade percentages describe only the
cards you answered and can add up to less than 100 %. `u` undoes the last
grade and takes it back off the session's tally as well, so an undone answer
is not counted twice. Finishing a deck ends on a summary: cards answered,
elapsed, average per card, and one bar per grade with its count and share of
the session. A failed call to Anki shows as an `error` screen carrying Anki's
own message, where `q` quits, `esc` goes back to the picker, and `r` retries
— retry abandons the current card and the session's counts and clock with it,
returning to the picker, so an error raised mid-review is not resumable.

See `config.example.toml` for keybindings and options; copy it to
`~/.config/tanki/config.toml` to customize.

On cards that use Anki's *type-in-the-answer* (`{{type:Field}}`), an input
row appears under the card on the front: type your answer and press `enter`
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
the interface's own colours — the `question` / `answer` states, the queue
counts, the grades — are compiled defaults.
