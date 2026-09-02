# src/render/html.rs

Walks a card's rendered HTML side (question or answer) into a ratatui
`Text`, the terminal-facing representation tanki actually draws — this is
the one function in `render/` that turns markup into on-screen lines, and
everything else in the module (class table, theme, code highlighter, media
extraction) exists to feed it.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct RenderedSide { pub text: Text<'static>, pub images: Vec<String>, pub audio: Vec<String> }` | the rendered output: styled lines plus the media filenames found in the HTML |
| `pub fn render_side(html: &str, theme: &Theme, hl: &crate::render::code::Highlighter, classes: &ClassMap) -> RenderedSide` | the entry point — renders one card side |

## Internal walkthrough

`render_side` opens by running the *raw* HTML through `extract_images` and
`extract_audio` (from `media_refs`) before any DOM parsing happens, then
parses the same HTML with `scraper::Html::parse_fragment` and walks the
resulting tree with `walk`. Two passes over the same string, for two
different jobs: the regex pass finds media references anywhere, including
inside elements the DOM walk will later strip or hide (a `display:none`
audio holder still needs its `[sound:…]` recorded); the DOM walk only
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

`walk` (line 181) is the recursive DOM visitor and the file's real
dispatch table. Text nodes go through `strip_av_tags` (drops Anki's
internal `[anki:play:q:0]` / `[anki:play:a:0]` player directives — a
different thing from the `[sound:…]` tokens `media_refs` reads) and then
`collapse_ws` before hitting `push_span`. Element nodes first check for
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
patched in. `<pre>` and `<table>` are the two structural specials: `<pre>`
collects all descendant text via `node_text` and hands it to
`ctx.hl.highlight` (the `Highlighter` from `code.rs`), reading the language
off a `language-xxx` class; `<table>` builds a `comfy_table::Table` from
`<tr>`/`<td>`/`<th>` descendants and appends its rendered lines directly.
Every other element falls to `walk_ruled`, which decides `block` (line
break before/after) from either the class rule's `block`/`inline` override
or a hardcoded list of block-level tag names (`p`, `div`, `h1`, `h2`, `h3`,
`li`), and passes `bullet: true` only for `<li>`.

`walk_ruled` is where a `ClassRule`'s `prefix`/`suffix` affixes get emitted
— note it resets `ctx.upper` to 0 before pushing an affix and restores it
after, so a literal decoration like a chip's `"["` never gets uppercased
along with content it's not part of. `render_table` and `collapse_ws` are
straightforward: the former shells out to `comfy_table` for box-drawing,
the latter squeezes any run of whitespace characters in one text node down
to a single space (leading/trailing runs included — cross-node collapsing
is `Ctx::push_span`'s job, not this function's).

## Key excerpt(s)

Whitespace collapsing across inline element boundaries — `collapse_ws`
handles one text node, but two adjacent inline elements (e.g. a chip's
`"] "` suffix immediately followed by the whitespace text node between two
`<span>`s) each produce their own already-collapsed single space, which
would double up without this check in `push_span`:

```rust
if text.chars().all(char::is_whitespace) {
    let ends_with_space = self
        .current
        .last()
        .and_then(|s| s.content.chars().last())
        .is_none_or(char::is_whitespace);
    if ends_with_space {
        return;
    }
}
```

## Callers / callees

Called from [Review actions](/walkthrough/app/review-actions) (`enter_front` and
`reveal` in `app/state/review.rs`) once per card side. Calls out to
[Class/style table](/walkthrough/render/class-style) for per-class rules,
[Theme](/walkthrough/render/theme) for base styles, [Code highlighting](/walkthrough/render/code)
for `<pre>` blocks, and [Media refs](/walkthrough/render/media-refs) for the
image/audio filename lists. The `RULE_SENTINEL` lines it emits are expanded
to real width later by `expand_rules` in [UI layout helpers](/walkthrough/ui/layout-helpers).

## Tests

The `#[cfg(test)]` module renders small HTML fragments through `render_side`
with a default `Theme`/`ClassMap`/`Highlighter` and pins: inline styling
(`<b>` → bold span), block breaks (`<p>` pairs → separate lines,
indented `<div>` wrapping produces no leading/trailing blank line),
`<img>` stripping plus recording into `RenderedSide::images`, `<hr>` →
`RULE_SENTINEL`, `<script>`/`<style>` body suppression, `display:none`
and `.hidden-audio` subtree hiding (so a `[sound:…]` filename never leaks
into visible text even though it's still recorded), chip bracketing and
colour, class-precedence (`tip-label` over `section-label`), uppercasing
scope, the audio-row replay hint, `[anki:play:...]` stripping, and the
`inline` override keeping a breadcrumb marker and its text on one line.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
