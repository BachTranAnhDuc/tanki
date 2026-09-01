# src/render/theme.rs

Defines `Theme`, the single struct of ratatui `Style`s tanki draws its own
chrome with — queue counts, grade buttons, question/answer state labels,
type-answer diff colours — kept apart from `class_style.rs`'s per-CSS-class
table because these colours have no HTML class behind them at all; they're
UI decisions, not card-content decisions.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct Theme { pub cloze: Style, pub code: Style, pub link: Style, pub bold: Style, pub italic: Style, pub type_good: Style, pub type_bad: Style, pub type_missed: Style, pub label: Style, pub tip: Style, pub dim: Style, pub chip: Style, pub rule: Style, pub state_front: Style, pub state_back: Style, pub grades: [Style; 4], pub queue_new: Style, pub queue_learn: Style, pub queue_review: Style, pub key: Style }` | every named colour/style tanki uses, in one place |
| `impl Default for Theme` | the (currently only) way to construct one — a fixed palette, not user-configurable |

## Internal walkthrough

The whole file is one struct and one `impl Default`; there's no logic to
speak of, only a palette. It's worth reading the field list as two groups.
The first half — `cloze`, `code`, `link`, `bold`, `italic`, `label`, `tip`,
`dim`, `chip`, `rule` — are the styles `class_style::builtin` reaches into
when building its class table (e.g. `push("cloze", ClassRule::styled(theme.cloze))`),
so in practice they *do* end up applied to card HTML, but indirectly: this
file just owns the colour, `class_style.rs` owns the class-to-colour
wiring. `type_good`/`type_bad`/`type_missed` are shared the same way, doing
double duty as both the `typeGood`/`typeBad`/`typeMissed` CSS-class colours
(Anki's own template feedback) and the colours `render::typeans::compare`'s
`DiffKind::Good`/`Bad`/`Missed` output gets painted with in the UI layer.

The second half is pure UI chrome with no HTML path at all: `state_front`
(blue — "a question is being asked") and `state_back` (green — "this is the
answer") label which side of the card is showing; `grades` is a
fixed-size `[Style; 4]` for again/hard/good/easy in what the doc comment
calls "Anki's own colours" (red, peach, green, blue); `queue_new`/
`queue_learn`/`queue_review` colour the picker's per-deck queue counts; and
`key` highlights the key letters in hint rows (e.g. the `r` in "r: replay").
Every field is commented at the point it earns an explanation the name
doesn't already give (`label`'s doc comment names the CSS classes it
backs; `grades`' says "in Anki's own colours"), and left bare where the
field name is self-explanatory.

`Default::default()` is the only constructor — there is no config-driven
override for `Theme` fields the way `class_style` has `StyleOverride`;
retuning the base palette means editing this file, not the user's config
(only the class-to-style *mapping*, not this underlying palette, is
user-configurable).

## Key excerpt(s)

Not applicable — the file is a flat struct literal with no conditional
logic; see the Public surface table for the complete field list.

## Callers / callees

Constructed once via `Theme::default()` in `App::new`
([App state](/walkthrough/app/state)) and stored on `App`; read by
[Class/style table](/walkthrough/render/class-style)'s `builtin` to seed
per-class colours, by [HTML rendering](/walkthrough/render/html) directly
for inline tag styling (`<b>`, `<i>`, `<a>`, `<code>`, `<hr>`'s rule
colour), and throughout the drawing functions in [UI review](/walkthrough/ui/review),
[UI picker](/walkthrough/ui/picker), and [UI done/error](/walkthrough/ui/done-and-error)
for chrome that has no HTML equivalent.

## Tests

None in this file. `Theme::default()` is exercised indirectly by nearly
every test elsewhere in `render/` and `ui/draw.rs`, which construct a
default theme as fixture data, but this file pins no behaviour of its own
beyond "the struct builds."

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
