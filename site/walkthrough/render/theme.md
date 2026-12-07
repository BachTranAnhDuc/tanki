# src/render/theme.rs

Defines `Theme`, the single struct of ratatui `Style`s tanki draws its own
chrome with — queue counts, grade pills, question/answer state labels,
panel tints, type-answer diff colours — kept apart from `class_style.rs`'s
per-CSS-class table because these colours have no HTML class behind them at
all; they're UI decisions, not card-content decisions. One fixed dark
palette: slate neutrals, a single indigo accent, and desaturated semantic
colours that appear only where they mean something.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct Theme { pub cloze: Style, pub code: Style, pub link: Style, pub bold: Style, pub italic: Style, pub type_good: Style, pub type_bad: Style, pub type_missed: Style, pub label: Style, pub tip: Style, pub dim: Style, pub chip: Style, pub rule: Style, pub accent: Style, pub state_front: Style, pub state_back: Style, pub grades: [Style; 4], pub queue_new: Style, pub queue_learn: Style, pub queue_review: Style, pub key: Style, pub keycap: Style, pub surface: Style, pub raised: Style, pub truecolor: bool }` | every named colour/style tanki uses, in one place, plus whether the palette is true RGB |
| `pub fn Theme::new(truecolor: bool) -> Theme` | the palette as RGB when `truecolor`, otherwise each colour snapped to the xterm-256 palette |
| `pub fn Theme::detect() -> Theme` | `Theme::new(supports_truecolor())` — what the app builds |
| `pub fn supports_truecolor() -> bool` | `COLORTERM` contains `truecolor` or `24bit` (case-insensitive) |
| `pub(crate) fn rgb_to_256(r: u8, g: u8, b: u8) -> u8` | nearest xterm-256 index: the 6×6×6 cube or the 24-step grey ramp, whichever is closer |
| `pub fn Theme::quantise(&self, buf: &mut Buffer)` | on a non-truecolor theme, snaps every `Color::Rgb` left in a drawn frame to its xterm-256 index; a no-op when `truecolor` |
| `impl Default for Theme` | `Theme::new(true)`, so anything built without an environment (tests, tools) is deterministic |

## Internal walkthrough

`Theme::new` names ten base tones once — `surface`, `raised`, `rule`, `dim`,
`accent` (indigo), `teal`, `red`, `amber`, `green`, `blue` — through a
`tone(r, g, b)` closure that returns `Color::Rgb` on a truecolor terminal
and `Color::Indexed(rgb_to_256(..))` otherwise, then builds the struct
from them. `rgb_to_256` never picks one of the 16 system colours, because
terminals let users redefine those; it compares the nearest cube corner
against the nearest grey-ramp step and takes the closer. `detect` reads
`COLORTERM` once at startup, so a 256-colour terminal gets the same palette
quantised rather than RGB escapes it would mis-render.

The palette only covers colours this file owns. Highlighted code
(syntect's RGB theme), `#rrggbb` `[styles]` overrides and half-block
images still put `Color::Rgb` into the frame, so `Theme::new` also
records `truecolor`, and `quantise` walks a drawn `Buffer` and snaps
every RGB foreground and background through `rgb_to_256` when it is
`false`. `ui::draw` calls it once after every screen has drawn — the
single choke point for colours the palette does not own.

It's worth reading the field list as two groups. The first — `cloze`,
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
`state_back` teal in bold ("this is the answer"), colouring the state word
and the card's left rail; `grades` is a fixed-size `[Style; 4]` for
again/hard/good/easy (red, amber, green, blue); `queue_new`/`queue_learn`/
`queue_review` (blue, red, green) colour the queue counts and chips; `key`
is the accent in bold for key letters; `keycap` is the same on the
`raised` background, for the keycap hints. `surface` and `raised` are
background-only: `surface` tints panels (the card, the deck list, the
summary), `raised` anything sitting on a panel (the selected row, pills,
the type-in field, count chips). Both are laid over whatever background
the terminal already has — there is never a full-screen fill — so a
transparent terminal and kitty graphics both keep working.

There is no config-driven override for `Theme` fields the way
`class_style` has `StyleOverride`; retuning the base palette means editing
this file, not the user's config (only the class-to-style *mapping*, not
this underlying palette, is user-configurable).

## Key excerpt(s)

The one decision point — RGB or a palette index — made once per colour:

```rust
let tone = |r: u8, g: u8, b: u8| -> Color {
    if truecolor {
        Color::Rgb(r, g, b)
    } else {
        Color::Indexed(rgb_to_256(r, g, b))
    }
};
```

## Callers / callees

Constructed once via `Theme::detect()` in `App::new`
([App state](/walkthrough/app/state)) and stored on `App`; read by
[Class/style table](/walkthrough/render/class-style)'s `builtin` to seed
per-class colours, by [HTML rendering](/walkthrough/render/html) directly
for inline tag styling (`<b>`, `<i>`, `<a>`, `<code>`, `<hr>`'s rule
colour), and throughout the drawing functions in [UI review](/walkthrough/ui/review),
[UI picker](/walkthrough/ui/picker), and [UI done/error](/walkthrough/ui/done-and-error)
for chrome that has no HTML equivalent. `ui::draw` calls `quantise` on
every frame's buffer. Tests build theirs with `Theme::default()`.

## Tests

`quantiser_snaps_to_the_nearest_xterm_256_index` pins `rgb_to_256` at cube
corners, a cube interior point, and mid-grey (where the ramp must win over
the cube). `without_truecolor_no_palette_colour_is_rgb` checks that
`Theme::new(false)` leaves no `Color::Rgb` in any field, `grades`
included, foreground or background.
`rgb_a_drawn_frame_carries_is_snapped_without_truecolor_and_kept_with_it`
pins `quantise`: an RGB cell becomes its indexed colour under
`Theme::new(false)`, a named colour is left alone, and `Theme::new(true)`
leaves RGB untouched. `Theme::default()` is otherwise exercised
indirectly by nearly every test in `render/` and `ui/`.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
