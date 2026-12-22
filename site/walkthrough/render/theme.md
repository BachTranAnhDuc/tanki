# src/render/theme.rs

Defines `Theme`, the single struct of ratatui `Style`s tanki draws its own
chrome with — queue counts, grade pills, question/answer state labels,
panel tints, type-answer diff colours — kept apart from `class_style.rs`'s
per-CSS-class table because these colours have no HTML class behind them at
all; they're UI decisions, not card-content decisions.

Three files share the work:

- `palette.rs` reads a theme's raw colours from a `colors.toml` in Omarchy's
  format, and holds the colour arithmetic, including the contrast correction.
- `theme.rs` decides which colour paints what, and on which surface.
- `source.rs` picks the palette from the config's `theme` key, which names one
  or says `omarchy` (the default); with `omarchy.rs` it follows the theme the
  Omarchy desktop has selected. See [Following Omarchy](#following-omarchy).

## Public surface

| Item | Purpose |
|---|---|
| `pub struct Theme { … }` | every named style tanki uses, in one place: `cloze`, `code`, `link`, `bold`, `italic`, `type_good`, `type_bad`, `type_missed`, `label`, `dim`, `chip`, `chip_pos`, `chip_register`, `rule`, `accent`, `state`, `grades: [Style; 4]`, `queue_new`, `queue_learn`, `queue_review`, `key`, `keycap`, `surface`, `raised`, `selected`, plus `syntax: Syntax` for code blocks and `truecolor: bool` |
| `pub struct Syntax { text, keyword, function, constant, string, comment }` | the styles of a highlighted code block, which [Code highlighting](/walkthrough/render/code) hands to syntect |
| `pub fn Theme::new(palette: &Palette, truecolor: bool) -> Theme` | the theme a palette makes, corrected for contrast: RGB when `truecolor`, otherwise snapped to the xterm-256 palette |
| `pub fn Theme::on_selected(&self, style: Style) -> Style` | a style corrected again for the selected picker row, whose background is a colour of its own |
| `pub fn Theme::quantise(&self, buf: &mut Buffer)` | on a non-truecolor theme, snaps every `Color::Rgb` left in a drawn frame to its xterm-256 index; a no-op when `truecolor` |
| `pub fn supports_truecolor() -> bool` | `COLORTERM` contains `truecolor` or `24bit` (case-insensitive) |
| `impl Default for Theme` | Catppuccin in truecolor, so anything built without an environment (tests, tools) is deterministic |
| `pub struct Palette`, `Palette::parse(text) -> Option<Palette>`, `Palette::named(name) -> Option<Palette>`, `theme_names()` | `src/render/palette.rs`: the colours of one `colors.toml`; the three compiled in; and their names, which are what `theme = "…"` accepts besides `omarchy` |
| `pub fn readable(ink, surfaces, minimum, shown) -> Rgb` | `src/render/palette.rs`: the contrast correction |
| `pub struct ThemeSource`, `ThemeSource::new(setting, truecolor, omarchy_dir) -> Result<(ThemeSource, Theme)>`, `ThemeSource::poll(&mut self) -> Option<Theme>` | `src/render/source.rs`: turns the config's `theme` into a `Theme` (`omarchy`, a palette name, or the retired `paper`; anything else is an `Error::Config` listing the valid names) and, in `omarchy` mode, yields a new `Theme` when Omarchy switches |
| `pub fn omarchy::current_dir()`, `omarchy::palette(dir)`, `omarchy::stamp(dir)` | `src/render/omarchy.rs`: Omarchy's `current` state directory, the palette of its selected theme, and a token that changes when it switches |

## Internal walkthrough

### Palette

`Palette` holds sixteen colours under Omarchy's own names. The three themes a
config can name are Omarchy's own `colors.toml` files, copied to
`src/render/palettes/` and compiled in with `include_str!`, so a named theme
and a followed one go through the same parser.

`Palette::parse` needs a `background` and a `foreground`; without either it
returns `None` and the caller falls back to Catppuccin. Anything else may be
missing. Omarchy generates a `colors.toml` for themes older than that file, and
those number the terminal colours (`color1`) instead of naming them (`red`), so
each colour is looked up by name and then by number. After that a bright colour
falls back to its plain one, `accent` to `blue`, `selection` to a mix of
background and foreground, and the rest to the foreground. Values that are not
`#rrggbb`, such as the gradients some themes carry, count as missing.

### Which colour paints what

| Role | Palette colour |
|---|---|
| `accent`, `state`, `key`, `keycap` | `accent` |
| `selected` | `selection`, as the background |
| `surface` / `raised` | `background` moved 4% / 8% toward `foreground`, as the background |
| `dim`, `chip`, `rule` | `muted` |
| `grades` (again, hard, good, easy) | `red`, `yellow`, `green`, `blue` |
| `queue_new` / `queue_learn` / `queue_review` | `blue` / `red` / `green` |
| `cloze`, `label`, `chip_register` | `bright_yellow` |
| `chip_pos` | `bright_blue` |
| `type_good` / `type_bad` / `type_missed` | `bright_green` / `bright_red` / `bright_magenta` |
| `code` / `link` | `cyan` / `blue` |
| `syntax` keyword, function, constant, string, comment | `magenta`, `blue`, `yellow`, `green`, `muted` |

`type_bad` is also struck through, and `type_missed` underlined, so colour is
never the only cue.

`surface`, `raised` and `selected` set a text colour as well as a background.
Text on the terminal's own background is left in the terminal's own colour.
There is no whole-screen fill: every theme lays its tints over whatever
background the terminal already has, so a transparent terminal and kitty
graphics both keep working.

### Contrast

Many themes have colours too faint to read as text: Kanagawa's `red` on its own
background is 3.2:1. `Theme::new` passes each colour through `readable`, with
the surfaces it can land on (the terminal's background, `surface` and `raised`)
and the contrast it needs: 4.5:1 for text, 3:1 for `rule` and `accent`, which
draw lines and bars. A colour that already passes is used as it is. Otherwise
`readable` takes it to OKLab and steps the lightness toward white or black,
whichever these surfaces contrast with more, until it passes. The two other
OKLab axes hold the hue and stay in proportion; they shrink only when sRGB
cannot show the colour that strong at that lightness.

`shown` tells `readable` what the terminal makes of a colour. On a 256-colour
terminal that is the snapped colour, so the shade is judged as it will be seen.

The selected picker row has a background of its own, so `on_selected` corrects
the colours drawn on that row once more.

### 256 colours

`rgb_to_256` never picks one of the 16 system colours, because terminals let
users redefine those; it compares the nearest cube corner against the nearest
grey-ramp step and takes the closer. `run` passes `supports_truecolor()`, which
reads `COLORTERM` once at startup, so a 256-colour terminal gets the same
palette snapped rather than RGB escapes it would mis-render.

Highlighted code (syntect works in RGB), `#rrggbb` `[styles]` overrides and
half-block images still put `Color::Rgb` into the frame, so `quantise` walks a
drawn `Buffer` and snaps every RGB foreground and background when `truecolor`
is `false`. `ui::draw` calls it once after every screen has drawn.

### Who uses which field

`cloze`, `code`, `link`, `bold`, `italic`, `label`, `dim`, the chips and `rule`
are the styles `class_style::builtin` reaches into when building its class
table (e.g. `push("cloze", ClassRule::styled(theme.cloze))`), so they do end up
applied to card HTML, but indirectly: this file owns the colour,
`class_style.rs` the class-to-colour wiring. `type_good`/`type_bad`/`type_missed`
do double duty as the `typeGood`/`typeBad`/`typeMissed` CSS-class colours
(Anki's own template feedback) and the colours of `render::typeans::compare`'s
`DiffKind::Good`/`Bad`/`Missed` in the UI layer.

The rest is UI chrome with no HTML path: `accent` is the progress fill and the
type-in cursor; `state` is the accent in bold, for the state word, the card's
left rail and the picker's; `key` is the same for key letters, and `keycap` puts
it on the `raised` background for the keycap hints. `surface` tints panels (the
card, the deck list, the summary), `raised` anything sitting on a panel (pills,
the type-in field, count chips), and `selected` the selected picker row.

## Following Omarchy

`theme = "omarchy"`, the default, makes `ThemeSource` read the palette in
`theme/colors.toml` under Omarchy's `current` state directory
(`$XDG_STATE_HOME/omarchy/current`, from `omarchy::current_dir`). That is a copy
of the selected theme, so its name does not matter: user copies and themes
tanki has never heard of work, dark or light. With no Omarchy, or a file
`Palette::parse` cannot use, the theme is Catppuccin.

`ThemeSource::poll`, called by `App::refresh_theme` on every turn of the run
loop (at most 200ms apart, and on every keypress), compares `omarchy::stamp`
with the last one seen. The stamp joins `theme.generation` and the slug in
`theme.name`. `omarchy-theme-set` puts the new theme directory in place, then
writes the generation, then truncates and rewrites the name, so by the time the
stamp changes the colours are there; while the name is empty there is no stamp
and `poll` waits. A changed stamp with the same colours (another copy of the
theme, or the theme re-selected to cycle its wallpaper) yields nothing. A theme
whose colours were edited and applied again does.

When `poll` returns a new `Theme`, `App::refresh_theme` rebuilds the
`Highlighter` and `ClassMap` from it, then renders the card on screen again
from the HTML it already holds (`recolour_card`), with no call to Anki. The
side, scroll position, typed answer and image are left alone. It returns a
`Result` only because `ClassMap::new` does, which cannot fail after it built at
startup. A theme named in the config has no directory to watch and never
changes.

There is no config-driven override for individual `Theme` fields the way
`class_style` has `StyleOverride`. Adding a named theme means adding its
`colors.toml` to `src/render/palettes/` and a row to `NAMED` in `palette.rs`.

## Key excerpt(s)

The correction, which every theme goes through:

```rust
let [lightness, a, b] = oklab(ink);
(1..=STEPS)
    .map(|i| lightness + toward * f64::from(i) / f64::from(STEPS))
    .take_while(|l| (0.0..=1.0).contains(l))
    .map(|l| in_gamut([l, a, b]))
    .find(|&c| worst(c) >= minimum)
    .unwrap_or(pole)
```

## Callers / callees

Constructed through `ThemeSource::new(&config.theme, truecolor, ..)?` in
`App::with_omarchy` ([App state](/walkthrough/app/state)), the first thing it
builds, and stored on `App` (`run` passes `omarchy::current_dir()` and
`supports_truecolor()`; `App::new` passes no directory, so tests and tools get
`catppuccin`). It feeds [Code highlighting](/walkthrough/render/code)'s
`Highlighter::new`. Read by [Class/style table](/walkthrough/render/class-style)'s
`builtin` to seed per-class colours, by [HTML rendering](/walkthrough/render/html)
directly for inline tag styling (`<b>`, `<i>`, `<a>`, `<code>`, `<hr>`'s rule
colour), and throughout the drawing functions in [UI review](/walkthrough/ui/review),
[UI picker](/walkthrough/ui/picker), and [UI done/error](/walkthrough/ui/done-and-error)
for chrome that has no HTML equivalent. `ui::draw` calls `quantise` last on
every frame's buffer.

## Tests

The colours are tested where they are seen. `src/ui/colour_tests.rs` runs the
whole app over a throwaway Omarchy directory, draws every screen in the roomy
and compact layouts, and reads the colours of the cells back. It uses Kanagawa,
Miasma (dark, and almost every colour too faint) and Catppuccin Latte (light):

- `everything_drawn_is_readable_on_dark_faint_and_light_themes` measures each
  drawn cell against what is behind it: 4.5:1 for text, 3:1 for lines and bars.
  `everything_drawn_is_readable_in_256_colours` does the same with snapped
  colours, and checks no RGB is left.
- `a_corrected_colour_keeps_its_hue` compares the grade words with the theme's
  own colours.
- `code_blocks_are_drawn_in_the_themes_colours` looks up a keyword, a function,
  a number, a string and a comment in a drawn code block.
- `switching_theme_recolours_the_card_on_screen_and_keeps_your_place` switches
  theme while an answer is being typed, then again on the back, and compares
  the result with a card opened under the new theme.
- `a_theme_tanki_was_never_told_about_colours_the_screen` and
  `no_theme_paints_the_terminals_own_background` do what they say.

`source.rs` tests the choice of palette: a named theme ignoring Omarchy,
`omarchy` starting on the selected theme, every fallback, `paper` starting as
`catppuccin`, the unknown-name error, a switch reported once, another copy of a
palette not counting as a switch and an edited one counting, a half-written
switch waited for, a switch to a theme with no colours and back, and the
256-colour depth surviving a switch. `omarchy.rs` tests the stamp.
`theme.rs` keeps `quantise`'s test, and `palette.rs` pins `rgb_to_256` at cube
corners, a cube interior point, and mid-grey (where the ramp must win over the
cube).

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
- [Configuration](/guide/configuration)
