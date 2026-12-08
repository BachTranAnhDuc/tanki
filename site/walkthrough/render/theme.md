# src/render/theme.rs

Defines `Theme`, the single struct of ratatui `Style`s tanki draws its own
chrome with — queue counts, grade pills, question/answer state labels,
panel tints, type-answer diff colours — kept apart from `class_style.rs`'s
per-CSS-class table because these colours have no HTML class behind them at
all; they're UI decisions, not card-content decisions. The colours come from
one of three named palettes, picked by the config's `theme` key:
`catppuccin` (Catppuccin Mocha, the default), `tokyo-night` and `paper`, the
one light theme. Each is a single accent plus semantic colours that appear
only where they mean something.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct Theme { pub cloze: Style, pub code: Style, pub link: Style, pub bold: Style, pub italic: Style, pub type_good: Style, pub type_bad: Style, pub type_missed: Style, pub label: Style, pub tip: Style, pub dim: Style, pub chip: Style, pub rule: Style, pub accent: Style, pub state_front: Style, pub state_back: Style, pub grades: [Style; 4], pub queue_new: Style, pub queue_learn: Style, pub queue_review: Style, pub key: Style, pub keycap: Style, pub surface: Style, pub raised: Style, pub selected: Style, pub canvas: Option<Style>, pub syntax_theme: &'static str, pub truecolor: bool }` | every named colour/style tanki uses, in one place, plus the whole-screen canvas (light theme only), the syntect theme for code blocks, and whether the palette is true RGB |
| `pub fn theme_names() -> impl Iterator<Item = &'static str>` | `catppuccin`, `tokyo-night`, `paper` — every name `theme = "…"` accepts, the default first, read off the private `THEMES` table |
| `pub fn Theme::named(name: &str, truecolor: bool) -> Result<Theme>` | the named palette as RGB when `truecolor`, otherwise snapped to the xterm-256 palette; an unknown name is `Error::Config` listing `theme_names()` — what the app builds |
| `pub fn supports_truecolor() -> bool` | `COLORTERM` contains `truecolor` or `24bit` (case-insensitive) |
| `pub(crate) fn rgb_to_256(r: u8, g: u8, b: u8) -> u8` | nearest xterm-256 index: the 6×6×6 cube or the 24-step grey ramp, whichever is closer |
| `pub fn Theme::quantise(&self, buf: &mut Buffer)` | on a non-truecolor theme, snaps every `Color::Rgb` left in a drawn frame to its xterm-256 index; a no-op when `truecolor` |
| `impl Default for Theme` | `Theme::build(&CATPPUCCIN, true)` — Mocha in truecolor, so anything built without an environment (tests, tools) is deterministic |

## Internal walkthrough

A theme is data, not code. The private `Palette` struct holds one theme's
colours as plain RGB tuples, keyed by the roles the interface uses —
`surface`, `raised`, `selected`, `rule`, `dim`, `accent`, `back` (the answer
side's colour), `red`, `amber`, `green`, `blue`, `cloze`, `code`, `link`,
`label`, `tip` — plus an optional `canvas` `(background, ink)` pair and the
`syntax_theme` name. Three `const` tables fill it in:

- `CATPPUCCIN` — Catppuccin Mocha: mauve `#cba6f7` accent, teal answer
  side, and tints stepped from base `#1e1e2e` upwards — `surface` between
  base and surface0, `raised` is surface0, `selected` surface1. Code blocks
  use syntect's `base16-mocha.dark`.
- `TOKYO_NIGHT` — the `--bg-*` and `--accent-*` tokens of the anki-awesome
  `word-skills/focused` card stylesheet: blue accent, green answer side;
  `dim`, `selected` and `label` have no token and are derived for
  legibility. Code blocks use `base16-ocean.dark`.
- `PAPER` — the `--paper-*` tokens of `paper.css` for canvas, ink, accent
  and blue: ink `#2a2724` on cream `#fbf7f0`, rust `#8a3a2c` accent. The
  semantic colours (grades, queue counts, `dim`, `rule`) are not tokens but
  darkened for contrast on cream. The only palette with a `canvas`, and
  code blocks use `InspiredGitHub`, whose dark inks read on cream.

The private `THEMES` table pairs each name with its palette —
`[(&str, &Palette); 3]`, the default first — and is the one list of
themes: `theme_names()` reads the names off it, and `Theme::named` looks
the name up in it (or returns the `Error::Config` that lists
`theme_names()`). `named` and `Default` (Mocha, truecolor) both hand a
palette to the private `Theme::build`, the one place colour
logic lives. `build` turns each RGB role into a `Color` through a `tone`
closure that returns `Color::Rgb` on a truecolor terminal and
`Color::Indexed(rgb_to_256(..))` otherwise, then fills the struct from the
roles — so every theme gets exactly the same field wiring and differs only
in values. `rgb_to_256` never picks one of the 16 system colours, because
terminals let users redefine those; it compares the nearest cube corner
against the nearest grey-ramp step and takes the closer. `App::new` passes
`supports_truecolor()`, which reads `COLORTERM` once at startup, so a
256-colour terminal gets the same palette quantised rather than RGB escapes
it would mis-render.

The palette only covers colours this file owns. Highlighted code
(syntect's RGB theme), `#rrggbb` `[styles]` overrides and half-block
images still put `Color::Rgb` into the frame, so `build` also records
`truecolor`, and `quantise` walks a drawn `Buffer` and snaps every RGB
foreground and background through `rgb_to_256` when it is `false`.
`ui::draw` calls it once after every screen has drawn — the single choke
point for colours the palette does not own.

It's worth reading the field list as three groups. The first — `cloze`,
`code`, `link`, `bold`, `italic`, `label`, `tip`, `dim`, `chip`, `rule` —
are the styles `class_style::builtin` reaches into when building its class
table (e.g. `push("cloze", ClassRule::styled(theme.cloze))`), so in
practice they *do* end up applied to card HTML, but indirectly: this file
just owns the colour, `class_style.rs` owns the class-to-colour wiring.
`type_good`/`type_bad`/`type_missed` are shared the same way, doing double
duty as both the `typeGood`/`typeBad`/`typeMissed` CSS-class colours
(Anki's own template feedback) and the colours `render::typeans::compare`'s
`DiffKind::Good`/`Bad`/`Missed` output gets painted with in the UI layer.

The second group is pure UI chrome with no HTML path at all: `accent` is
the one accent (focus, the progress fill, the type-in cursor);
`state_front` is the accent in bold ("a question is being asked") and
`state_back` the palette's answer colour in bold ("this is the answer"),
colouring the state word and the card's left rail; `grades` is a fixed-size
`[Style; 4]` for again/hard/good/easy (red, amber, green, blue);
`queue_new`/`queue_learn`/`queue_review` (blue, red, green) colour the queue
counts and chips; `key` is the accent in bold for key letters; `keycap` is
the same on the `raised` background, for the keycap hints. `surface`,
`raised` and `selected` are background-only, three steps of one tint:
`surface` tints panels (the card, the deck list, the summary), `raised`
anything sitting on a panel (pills, the type-in field, count chips), and
`selected` the selected picker row, one step above `raised`.

The third group is per-theme setup rather than colours for a widget.
`canvas` is ink on paper for the whole screen: `ui::draw` paints it over the
frame before any screen draws. Only `paper` sets it — dark ink on a dark
terminal would be unreadable, so the light theme cannot rely on the
terminal's background. The dark themes leave it `None`, so their tints are
laid over whatever background the terminal already has — a transparent
terminal and kitty graphics both keep working. `syntax_theme` is the name
`App::new` passes to `Highlighter::new`, so code blocks are coloured to
suit the palette's panels.

The choice of palette is the user's (`theme` in the config); the palettes
themselves are compiled in. There is no config-driven override for
individual `Theme` fields the way `class_style` has `StyleOverride`;
retuning a palette or adding one means editing this file (adding one is a
`Palette` const and its row in `THEMES`; nothing else lists the names).

## Key excerpt(s)

The one decision point — RGB or a palette index — made once per colour,
for every theme:

```rust
let tone = |(r, g, b): Rgb| -> Color {
    if truecolor {
        Color::Rgb(r, g, b)
    } else {
        Color::Indexed(rgb_to_256(r, g, b))
    }
};
```

## Callers / callees

Constructed once via `Theme::named(&config.theme, supports_truecolor())?` in
`App::new` ([App state](/walkthrough/app/state)), the first thing it builds,
and stored on `App`; its `syntax_theme` feeds
[Code highlighting](/walkthrough/render/code)'s `Highlighter::new`. Read by
[Class/style table](/walkthrough/render/class-style)'s `builtin` to seed
per-class colours, by [HTML rendering](/walkthrough/render/html) directly
for inline tag styling (`<b>`, `<i>`, `<a>`, `<code>`, `<hr>`'s rule
colour), and throughout the drawing functions in [UI review](/walkthrough/ui/review),
[UI picker](/walkthrough/ui/picker), and [UI done/error](/walkthrough/ui/done-and-error)
for chrome that has no HTML equivalent. `ui::draw` paints `canvas` first and
calls `quantise` last on every frame's buffer. Tests build theirs with
`Theme::default()` or `Theme::named`.

## Tests

`quantiser_snaps_to_the_nearest_xterm_256_index` pins `rgb_to_256` at cube
corners, a cube interior point, and mid-grey (where the ramp must win over
the cube). `every_named_theme_builds_and_is_distinct` builds every name
`theme_names()` yields, checks `accent`, `dim`, `rule`, `surface`, `raised` and
`selected` are all set (a role left at `Style::default()` would inherit the
terminal's colour), and that no two themes share an accent.
`the_default_theme_is_catppuccin_mocha_with_a_mauve_accent` pins
`Theme::default()`'s accent to `#cba6f7` and to `named("catppuccin")`'s.
`an_unknown_theme_names_the_valid_ones` checks the error for an unknown
name contains it and every valid one. `only_the_light_theme_paints_a_canvas`
checks `canvas` is `Some` for `paper` alone, with both ink and background.
`without_truecolor_no_palette_colour_is_rgb_in_any_theme` checks that
`Theme::named(name, false)` leaves no `Color::Rgb` in any field of any
theme, `grades` and `canvas` included, foreground or background.
`every_theme_names_a_syntax_theme_that_exists` checks each theme's
`syntax_theme` is in syntect's `ThemeSet::load_defaults()`, because
`Highlighter` silently falls back to `base16-ocean.dark` for an unknown
name and a typo would only show as the wrong code colours.
`rgb_a_drawn_frame_carries_is_snapped_without_truecolor_and_kept_with_it`
pins `quantise`: an RGB cell becomes its indexed colour under
`Theme::named("catppuccin", false)`, a named colour is left alone, and the
truecolor build leaves RGB untouched. `Theme::default()` is otherwise exercised
indirectly by nearly every test in `render/` and `ui/`.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
- [Configuration](/guide/configuration)
