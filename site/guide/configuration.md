# Configuration

tanki reads `~/.config/tanki/config.toml`; copy
[`config.example.toml`](https://github.com/BachTranAnhDuc/tanki/blob/main/config.example.toml)
as a starting point. Every field is optional — anything you omit keeps
its default from `Config::default()` (`src/config.rs`).

## Top-level fields

| Field | Type | Default | Meaning |
|---|---|---|---|
| `anki_url` | string | `http://127.0.0.1:8765` | AnkiConnect endpoint |
| `theme` | string | `"omarchy"` | Colour theme: `"omarchy"` (follow Omarchy), `"catppuccin"`, `"tokyo-night"` or `"kanagawa"` — see [`theme`](#theme) |
| `default_code_language` | string | `"JavaScript"` | Fallback syntax-highlighting language for `<code>` blocks with no language hint |
| `image_width_percent` | integer | `30` | Percent of the card's width a picture takes; clamped to 10..=60 |

A terminal with no graphics protocol — including a pane inside a
multiplexer that does not forward one — falls back to half-blocks, whose
"pixels" are terminal cells. On that fallback a wider picture is a blockier
one, not a more detailed one.

## `[keys]`

Each entry is a list of key strings (`"space"`, `"1"`, `"u"`,
`"ctrl-z"`) bound to one `Action` (`src/config.rs`'s `Action` enum):
`Reveal`, `Grade(1..=4)` (`again`/`hard`/`good`/`easy`), `Replay`,
`Undo`, `Suspend`, `Hint`, `Quit`, `ScrollUp`, `ScrollDown`, `PageUp` /
`PageDown` (reviewing only), `Expand` / `Collapse` (picker only), `Back`. Defaults live in `Keymap::default()`
and match `config.example.toml`.

These bindings do not apply while you type an answer, where a letter is a
letter. The keys that work there are fixed: `enter` checks, `esc` leaves, `tab`
opens the hint, the arrows and `pageup`/`pagedown` scroll, `ctrl-r` replays,
`ctrl-s` suspends and `ctrl-c` quits.

## `[type]`

Controls type-in-the-answer comparison (<code v-pre>{{type:Field}}</code> /
<code v-pre>{{type:cloze:Field}}</code> cards):

- `ignore_case` (bool, default `false`)
- `ignore_whitespace` (bool, default `false`)

## `[styles."<class>"]`

Retunes the CSS-class-to-terminal-style table card HTML renders
through — see [Rendering pipeline](/architecture/rendering-pipeline).
Per class: `fg` (colour name or `#rrggbb`), `bold`/`italic`/`dim`/
`underline`, `uppercase`, `prefix`/`suffix` (literal text around the
content), `hidden` (drop the element and its contents). This table
covers card HTML only — the interface's own colours (the outline, queue
counts, grades) come from the `theme` below.

## `theme`

Picks the colours (`src/render/palette.rs`, `src/render/source.rs`):

| Name | Look |
|---|---|
| `omarchy` (default) | the theme [Omarchy](https://omarchy.org) has selected, dark or light |
| `catppuccin` | Omarchy's Catppuccin; the fallback for `omarchy` |
| `tokyo-night` | Omarchy's Tokyo Night |
| `kanagawa` | Omarchy's Kanagawa |

```toml
theme = "kanagawa"
```

`omarchy` reads `$XDG_STATE_HOME/omarchy/current/theme/colors.toml` (by default
under `~/.local/state`), the palette of whichever theme is selected, so every
Omarchy theme works, including light ones and your own. It checks for a switch
at least every 200ms and recolours everything on screen, the card included,
without losing your scroll position or typed answer. It uses `catppuccin` when
there is no Omarchy, or when the theme's `colors.toml` is missing, is not valid
TOML, or has no `background` or `foreground`. Naming a theme pins it: Omarchy
is then ignored.

A colour too close to what is behind it is made lighter or darker, keeping its
hue, until text reaches a contrast of 4.5:1 and lines and bars 3:1.

Everything is drawn on the terminal's own background, with a tint only under
the buttons, the keys and the selected deck, so a transparent terminal stays
transparent. Code blocks are
highlighted in the theme's colours. Colours are truecolor when `COLORTERM`
advertises it and snapped to the 256-colour cube otherwise.

An unknown name stops tanki at startup with an error listing the valid
ones. `theme = "paper"`, a theme tanki no longer has, starts as `catppuccin`.
The three named palettes are compiled in; `[styles.*]` retunes card HTML on top
of whichever theme is active.
