# src/render/class_style.rs

Maps the CSS classes tanki's card templates emit onto terminal `Style`s and
layout behaviour, as a fixed built-in table that a `[styles."<class>"]`
config section can retune without a recompile — this is what lets card HTML
that was written for a browser (styled with real CSS) render sensibly as
plain terminal text.

## Public surface

| Item | Purpose |
|---|---|
| `pub const RULE_SENTINEL: &str` | placeholder text emitted for `<hr>`/`.divider`; expanded to a real-width rule later by the UI layer |
| `pub struct ClassRule { pub hidden: bool, pub block: bool, pub rule: bool, pub inline: bool, pub uppercase: bool, pub style: Style, pub prefix: String, pub suffix: String, pub separator: &'static str, pub gap: bool, pub lead: bool }` | the resolved behaviour for one class |
| `pub struct StyleOverride { pub fg: Option<String>, pub bold: Option<bool>, pub italic: Option<bool>, pub dim: Option<bool>, pub underline: Option<bool>, pub uppercase: Option<bool>, pub prefix: Option<String>, pub suffix: Option<String>, pub hidden: Option<bool>, pub block: Option<bool>, pub inline: Option<bool> }` | a `[styles."<class>"]` config entry — every field optional, `None` leaves the built-in untouched |
| `pub struct ClassMap { table: Vec<(String, ClassRule)> }` | the resolved, ordered class table (fields private) |
| `impl ClassMap { pub fn new(theme: &Theme, overrides: &BTreeMap<String, StyleOverride>) -> Result<ClassMap> }` | builds the built-in table and layers config overrides on top |
| `impl ClassMap { pub fn rule_for(&self, class_attr: &str) -> Option<&ClassRule> }` | resolves a raw `class="a b c"` attribute to the first matching rule |
| `pub fn parse_color(s: &str) -> Option<Color>` | parses `#rrggbb` or a ratatui colour name, case-insensitively |

## Internal walkthrough

`ClassRule` is a plain data bag; its `impl` block is a small
builder API — `hidden()`, `styled(style)`, `.block()`, `.inline()`,
`.uppercase()`, `.section()`, `.affix(prefix, suffix)` — used purely to keep the `builtin`
table below readable as a sequence of `push("name", ClassRule::...)` calls
rather than struct literals with every field spelled out.

`StyleOverride` mirrors `ClassRule` but with every field `Option`al and
`#[serde(default, deny_unknown_fields)]`, so a `[styles."chip--ref"]` TOML
table can set just `fg` and leave everything else at the built-in default —
and a typo'd key name is a hard config error rather than silently ignored.
`StyleOverride::apply` is the merge step: it patches `rule.style`
field-by-field (`fg` via `parse_color`, each of bold/italic/dim/underline as
an independent `add_modifier`/`remove_modifier` toggle) and copies over any
other `Some` field, in place, so the entry's *position* in the table — and
therefore its lookup precedence — never changes.

`ClassMap::new` builds the built-in table via `builtin(theme)`, then for
each override either mutates the matching existing entry or appends a brand
new one (letting config introduce classes the built-in table doesn't know
about, like a project-specific `book-quote`). `ClassMap::rule_for` is the
lookup callers actually use: given a raw `class` attribute string, it finds
the *first* table entry whose name appears among the attribute's
whitespace-separated class names. Table order is precedence — `builtin`
pushes `chip--ref` before the generic `chip`, so an element with
`class="chip chip--ref"` gets the specific rule even though `chip` also
matches.

`builtin` is the actual class vocabulary, built with a local
`push` closure. Reading it top to bottom: `hidden-audio`/`prompt-row` are
dropped outright (audio holders and the input-prompt row have no terminal
value); `breadcrumb-mark`/`breadcrumb-text`/`law-breadcrumb` cooperate to
keep a `›` marker and its text on one line even though the template marks
it up with `<div>`s (`inline` cancels the block-break a `<div>` would
otherwise force, and `lead` on the mark holds off any other until there is
text beside it); `prompt-mark`/`input-wrap`/`audio-link` are hidden
because tanki draws its own input and replay hint rather than
reusing the template's; `audio-row` gets a `♪ audio` prefix since its
only visible child is the (hidden) link; it names no key, because the one that
replays depends on whether an answer is being typed. The `chip*` family are
words in a colour: the part-of-speech chip (`chip--pos`) and the register
chip (`chip--register`) have their own and the rest are dim. What sets them
apart is `meta-row`, the row templates put them in and space out in CSS: its
`separator` joins its children with ` · `. The separator is not
configurable. `cloze` gets the cloze style; `divider` sets `rule:
true`. `tip-label`/`section-label` are `.block().uppercase()` in the same
colour (separate entries, so a config can style a tip apart), and
`term-label`/`syn-label`/`ant-label` are uppercase but not forced to their
own block (they sit inline before a value). A batch of container classes
(`cloze-text`, `definition`, `section-body`, `typeans`) are marked `.block()`
with no other styling — they exist purely to force layout breaks.
`book-section`, `book-tip`, `book-see-also`, `provenance` and `card-footer` are
`.section()`: a block with a blank line above it. The last two say where the card
is from, so they are dim, and `provenance` joins its pieces with ` · `.
`headword` has the labels' colour. `typeGood`/`typeBad`/`typeMissed`
map straight to the matching `Theme` fields, styling Anki's own type-answer
feedback spans when they appear in rendered HTML.

## Key excerpt(s)

The style-property table in `StyleOverride::apply` — one array walked once,
instead of four repeated `if let Some` blocks, so adding a fifth boolean
style flag is a one-line change:

```rust
let flags = [
    (self.bold, Modifier::BOLD),
    (self.italic, Modifier::ITALIC),
    (self.dim, Modifier::DIM),
    (self.underline, Modifier::UNDERLINED),
];
for (flag, modifier) in flags {
    match flag {
        Some(true) => rule.style = rule.style.add_modifier(modifier),
        Some(false) => rule.style = rule.style.remove_modifier(modifier),
        None => {}
    }
}
```

## Callers / callees

`ClassMap::new` is called once, from `App::new` in
[App state](/walkthrough/app/state), against `Config::styles`; the resulting
`ClassMap` is threaded into every [HTML rendering](/walkthrough/render/html)
call via `render_side`. `builtin` reads `Theme` fields from
[Theme](/walkthrough/render/theme) to seed its default styles.

## Tests

The `#[cfg(test)]` module builds `ClassMap`s (with and without overrides)
and pins: class-precedence (`specific_chip_wins_over_general_chip`,
`tip_label_wins_over_section_label`), that unknown classes resolve to
`None`, that an override touches only its named fields while leaving
untouched fields and the general fallback entry alone
(`override_touches_only_named_fields_and_keeps_precedence`), that an
override can introduce a brand-new class or clear a modifier the built-in
sets, that an unparseable colour fails with an error naming both the class
and the bad value, `parse_color`'s hex/name/case-insensitivity handling and
rejection of malformed hex, and that `divider`/`hidden-audio`/`audio-row`
carry the right flags.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
- [Configuration](/guide/configuration)
