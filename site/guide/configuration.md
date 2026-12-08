# Configuration

tanki reads `~/.config/tanki/config.toml`; copy
[`config.example.toml`](https://github.com/BachTranAnhDuc/tanki/blob/main/config.example.toml)
as a starting point. Every field is optional — anything you omit keeps
its default from `Config::default()` (`src/config.rs`).

## Top-level fields

| Field | Type | Default | Meaning |
|---|---|---|---|
| `anki_url` | string | `http://127.0.0.1:8765` | AnkiConnect endpoint |
| `theme` | string | `"catppuccin"` | Colour theme: `"catppuccin"`, `"tokyo-night"` or `"paper"` — see [`theme`](#theme) |
| `autoplay` | bool | `true` | Play a card's audio automatically |
| `default_code_language` | string | `"JavaScript"` | Fallback syntax-highlighting language for `<code>` blocks with no language hint |
| `image_width_percent` | integer | `30` | Percent of the card row given to the image pane on a card with a picture; clamped to 10..=60 |

A terminal with no graphics protocol — including a pane inside a
multiplexer that does not forward one — falls back to half-blocks, whose
"pixels" are terminal cells. The image pane's title says which protocol
is in play (`halfblocks · 1024×1024`), and on that fallback a wider pane
buys a blockier picture, not a more detailed one.

## `[keys]`

Each entry is a list of key strings (`"space"`, `"1"`, `"u"`,
`"ctrl-z"`) bound to one `Action` (`src/config.rs`'s `Action` enum):
`Reveal`, `Grade(1..=4)` (`again`/`hard`/`good`/`easy`), `Replay`,
`Undo`, `Suspend`, `Quit`, `ScrollUp`, `ScrollDown`, `Expand` /
`Collapse` (picker only), `Back`. Defaults live in `Keymap::default()`
and match `config.example.toml`.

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
covers card HTML only — the interface's own colours (`QUESTION`/
`ANSWER` states, queue counts, grades) come from the `theme` below.

## `theme`

Picks one of the built-in palettes (`src/render/theme.rs`):

| Name | Look |
|---|---|
| `catppuccin` (default) | Catppuccin Mocha: dark, mauve accent |
| `tokyo-night` | Tokyo Night: dark, blue accent |
| `paper` | light: warm ink on cream, rust accent |

```toml
theme = "paper"
```

The dark themes only tint their panels and draw over the terminal's own
background, so a transparent terminal stays transparent. `paper` paints
its own cream background over the whole screen instead, since dark ink
would be unreadable on a dark terminal. Each theme also picks a matching
syntax-highlighting scheme for code blocks. Colours are truecolor when
`COLORTERM` advertises it and snapped to the 256-colour cube otherwise.

An unknown name stops tanki at startup with an error listing the valid
ones. The palettes themselves are compiled in; `[styles.*]` retunes card
HTML on top of whichever theme is active.
