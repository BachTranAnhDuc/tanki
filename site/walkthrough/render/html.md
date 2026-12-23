# src/render/html.rs

Walks a card's rendered HTML side (question or answer) into a ratatui
`Text`, the terminal-facing representation tanki actually draws — this is
the one function in `render/` that turns markup into on-screen lines, and
everything else in the module (class table, theme, code highlighter, media
extraction) exists to feed it.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct RenderedSide { pub text: Text<'static>, pub images: Vec<String>, pub blanks: Vec<String>, pub tables: Vec<CardTable>, pub hints: Vec<Range<usize>> }` | the rendered output: styled lines, the image filenames found in the HTML, what the card shows in place of each word it hides (`[...]`, or a hint like `[animal]`), the tables its `TABLE_SENTINEL` lines stand for, and which lines are hints |
| `pub fn render_side(html: &str, hints_open: bool, theme: &Theme, hl: &crate::render::code::Highlighter, classes: &ClassMap) -> RenderedSide` | the entry point — renders one card side, its hints shut or open |

## Internal walkthrough

`render_side` opens by running the *raw* HTML through `extract_images`
(from `media_refs`) before any DOM parsing happens, then
parses the same HTML with `scraper::Html::parse_fragment` and walks the
resulting tree with `walk`. Two passes over the same string, for two
different jobs: the regex pass finds images anywhere, including inside
elements the DOM walk will later strip or hide; the DOM walk only
produces visible text and styling.

The walk is driven by a mutable `Ctx`, which is the accumulator threaded
through every recursive call: `lines` holds completed `Line`s, `current`
holds the spans not yet flushed to a line, and `upper` is a *depth* counter
for `uppercase` class rules — a `section-label`'s uppercasing must apply to
every descendant text node, not just spans written directly under it, so
`upper` is incremented on entry and decremented on exit rather than being a
one-shot flag. `Ctx::push_span` is where text actually lands, and it does
double duty: it applies `.to_uppercase()` when `upper > 0`, and it collapses
whitespace *across* element boundaries (see Key excerpts below).

Two more fields shape the lines. `gap` is set when a section begins and makes
the next line with text on it bring a blank one, unless it comes first or right
under a rule; waiting for that line means an empty section leaves nothing
behind. Every line goes through `push_line` for this. `lead` counts the spans
at the start of a line that only mark what follows, like a breadcrumb's `›`:
`ensure_block_break` does not break after those alone, so the title stays beside
its mark however many `<div>`s the template puts it in, and `end_block` drops
a mark that found no title.

`walk` is the recursive DOM visitor and the file's real
dispatch table. Text nodes go through `strip_av_tags` (drops Anki's
internal `[anki:play:q:0]` / `[anki:play:a:0]` player directives — a
different thing from the `[sound:…]` tokens `media_refs` reads) and then
`collapse_ws` before hitting `push_text`, which is `push_span` less a leading
space the line already has. Element nodes first check for
`<script>`/`<style>`/`<noscript>`/`<head>`/`<title>` (dropped outright —
descending into a `<script>` body would dump JS source into the card) and
an inline `style="display:none"` (checked via `is_display_none`, which
parses the CSS `prop: value` pairs by hand rather than pulling in a CSS
parser for one property). Then it resolves the element's `class` attribute
against `ClassMap::rule_for` to get an optional `ClassRule`: a `hidden` rule
returns immediately (drops the subtree), a `rule` rule (currently only
`.divider`) calls `ctx.push_rule()` and returns.

What's left is a `match` on tag name. `<br>` breaks the line; `<hr>` pushes
a rule (same `RULE_SENTINEL` mechanism as `.divider` — Anki itself separates
question from answer with `<hr id=answer>`); `<img>` is silently dropped
(already recorded by `extract_images`); `<b>`/`<strong>`, `<i>`/`<em>`,
`<a>`, `<code>` each just `descend` with the theme's matching `Style`
patched in. An `<a class=hint>` followed by the hidden element Anki gives the same
class is a <code v-pre>{{hint:Field}}</code> instead, and `walk_hint` draws it on lines of its own:
`▸` and the label when shut, `▾` and the hidden text when open. `<pre>` and `<table>` are the two structural specials: `<pre>`
collects all descendant text via `node_text` and hands it to
`ctx.hl.highlight` (the `Highlighter` from `code.rs`), reading the language
off a `language-xxx` class; `read_table` keeps the text of a `<table>`'s cells as a
`CardTable` (`src/render/table.rs`) and leaves a `TABLE_SENTINEL` line for it.
Every other element falls to `walk_ruled`, which decides `block` (line
break before/after) from either the class rule's `block`/`inline` override
or a hardcoded list of block-level tag names (`p`, `div`, `h1`, `h2`, `h3`,
`li`), and passes `bullet: true` only for `<li>`.

`walk_ruled` is where a `ClassRule`'s `prefix`/`suffix` affixes get emitted
— note it resets `ctx.upper` to 0 before pushing an affix and restores it
after, so a literal decoration never gets uppercased along with content it's
not part of. A rule with a `separator` hands its children to `walk_joined`,
which puts the separator between the ones that produced any text, so an empty
chip leaves no stray dot. `cell_text` gives a table cell a line for each
`<br>` or block in it, and `collapse_ws` squeezes any run of whitespace characters in one text node down
to a single space (leading/trailing runs included — cross-node collapsing
is `Ctx::push_text`'s job, not this function's).

`CardTable::lines` lays a table out once the width is known. Each column has a
least width: its longest word, but between 12 and 24 cells, and never more than
its longest line. If those fit, `comfy_table` draws a grid and wraps inside the
cells, with each least width as a lower bound. If they do not, each row becomes
`Header: value` lines, one per cell that has something in it, with a blank line
between rows.

Three things on a card are left for the screen that draws it. A
`TYPE_SENTINEL` in a text node, which `parse_type_field` puts where the
template asks for the typed answer, is pushed as a line of its own
(`push_type_mark`); inside a `<pre>` or a table there is no line to give it,
so `node_text` and `cell_text` drop it. A table is a `TABLE_SENTINEL` line. And `blanks` collects the text of each cloze that is
still hidden, which is how the back tells a sentence it repeats from one it
does not.

## Key excerpt(s)

Whitespace collapsing across inline element boundaries — `collapse_ws`
handles one text node, but two adjacent inline elements (e.g. a span ending
in a space immediately followed by the whitespace text node between two
`<span>`s) each produce their own already-collapsed single space, which
would double up without this check in `push_span`:

```rust
if text.chars().all(char::is_whitespace) && self.after_space() {
    return;
}
```

## Callers / callees

Called from [Review actions](/walkthrough/app/review-actions) (`enter_front` and
`reveal` in `app/state/review.rs`) once per card side. Calls out to
[Class/style table](/walkthrough/render/class-style) for per-class rules,
[Theme](/walkthrough/render/theme) for base styles, [Code highlighting](/walkthrough/render/code)
for `<pre>` blocks, and [Media refs](/walkthrough/render/media-refs) for the
image filename list. The `RULE_SENTINEL` lines it emits are expanded
to real width later by `expand_rules` in [UI layout helpers](/walkthrough/ui/layout-helpers), its
`TABLE_SENTINEL` lines by `expand_tables` there,
and the `TYPE_SENTINEL` line and `blanks` are used by [Review screen](/walkthrough/ui/review).

## Tests

The `#[cfg(test)]` module renders small HTML fragments through `render_side`
with a default `Theme`/`ClassMap`/`Highlighter` and pins: inline styling
(`<b>` → bold span), block breaks (`<p>` pairs → separate lines,
indented `<div>` wrapping produces no leading/trailing blank line),
`<img>` stripping plus recording into `RenderedSide::images`, `<hr>` →
`RULE_SENTINEL`, `<script>`/`<style>` body suppression, `display:none`
and `.hidden-audio` subtree hiding (so a `[sound:…]` filename never leaks
into visible text), a row of chips joined with dots, uppercasing
scope, the audio-row note, `[anki:play:...]` stripping, and the
`inline` override keeping a breadcrumb marker and its text on one line. Hints,
tables, section gaps and titles with blocks of their own are tested on the drawn
screen, in `src/ui/look_tests.rs`.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
