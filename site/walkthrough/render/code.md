# src/render/code.rs

Wraps `syntect` to turn a `<pre>` block's code text into syntax-highlighted
ratatui `Line`s, in the colours of the active tanki theme, with a
configurable fallback language when a card's `language-xxx` class doesn't
match anything syntect knows.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct Highlighter { syntaxes: SyntaxSet, default_language: String, colours: syntect Theme }` | holds syntect's loaded grammars, the configured fallback language and the code colours (fields private) |
| `impl Highlighter { pub fn new(default_language: &str, theme: &Theme) -> Highlighter }` | loads syntect's default grammars once and builds its colours from `theme.syntax` |
| `impl Highlighter { pub fn highlight(&self, code: &str, language: Option<&str>) -> Vec<Line<'static>> }` | highlights `code`, one `Line` per input line |

## Internal walkthrough

`Highlighter::new` loads `SyntaxSet::load_defaults_newlines()`, syntect's
bundled grammars, once, storing it on the struct alongside the fallback
language name from config and the code colours. This is why `Highlighter` is
constructed once in `App::new` and
held on `App` rather than built per-card: loading the grammars isn't
free, and a card's `<pre>` block is rendered on every review-hot-path call
to `render_side`.

`highlight` resolves which syntax to use with a three-step fallback chain:
try the caller-supplied `language` (from a template's `language-xxx`
class, via `html.rs`'s `language_from_class`) against
`find_syntax_by_token`; if that's `None` or fails to match, fall back to
`find_syntax_by_name(&self.default_language)` — the value of
`Config::default_code_language`, "JavaScript" by default; if even that
somehow fails, fall back to `find_syntax_plain_text()`, which can never
fail.

The colours come from `syntect_theme`, which turns the active
[Theme](/walkthrough/render/theme)'s `syntax` styles into a syntect theme by
giving each a list of scopes, the names syntect's grammars use for the parts of
a program: keywords, functions, types and constants, strings, comments.
Operators are a kind of keyword to these grammars and are set back to plain
text. The assignment follows the one Omarchy gives its editors. The styles
arrive already corrected for contrast. There is no separate config knob:
picking the tanki `theme` picks the code colours.

The actual highlighting loop
splits `code` on `split_inclusive('\n')` (keeping newlines attached, since
syntect's line-oriented highlighter expects them) and feeds each line to
`hl.highlight_line`, converting the result through
`line_spans_or_fallback`.

`line_spans_or_fallback` exists because `unwrap_or_default()` on a syntect
`Result` would silently produce an empty `Vec` on error — dropping the
line's *content*, not just its colour, which would visibly corrupt the
code block by deleting characters. Instead, on `Err` it falls back to a
single unstyled `Span::raw` carrying the original line text, so a syntect
parse failure degrades to unhighlighted-but-complete text.

## Key excerpt(s)

The fallback chain in `highlight` — three `Option`-returning lookups
chained with `.or_else`/`.unwrap_or_else`, cheapest and most specific
first:

```rust
let syntax = language
    .and_then(|l| self.syntaxes.find_syntax_by_token(l))
    .or_else(|| self.syntaxes.find_syntax_by_name(&self.default_language))
    .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text());
```

The content-preserving error fallback in `line_spans_or_fallback`:

```rust
Err(_) => vec![Span::raw(raw_line.trim_end_matches('\n').to_string())],
```

## Callers / callees

Constructed once in `App::new` from `Config::default_code_language` and the
theme, and again when Omarchy switches theme (see [App state](/walkthrough/app/state)), then called from
[HTML rendering](/walkthrough/render/html)'s `walk` function for every `<pre>`
element it encounters, with the language read off a `language-xxx` CSS
class if present.

## Tests

The `#[cfg(test)]` module pins: that highlighting preserves line count and
text content across a multi-line input, that an unknown language name
doesn't panic and still returns the (unhighlighted-syntax) line rather than
nothing, and — exercising `line_spans_or_fallback` directly with a
constructed `syntect::Error`, since triggering a real internal parse
failure isn't practical through the public API — that an `Err` result
still yields the raw line's text rather than an empty line.
The colours are tested on the drawn screen, by
`code_blocks_are_drawn_in_the_themes_colours` in `src/ui/colour_tests.rs`; its
contrast tests cover code too.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
