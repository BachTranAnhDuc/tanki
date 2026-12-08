# src/render/code.rs

Wraps `syntect` to turn a `<pre>` block's code text into syntax-highlighted
ratatui `Line`s, in the syntect theme the active tanki theme names, with a
configurable fallback language when a card's `language-xxx` class doesn't
match anything syntect knows.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct Highlighter { syntaxes: SyntaxSet, themes: ThemeSet, default_language: String, syntax_theme: String }` | holds syntect's loaded syntax/theme sets plus the configured fallback language and the syntect theme name (fields private) |
| `impl Highlighter { pub fn new(default_language: &str, syntax_theme: &str) -> Highlighter }` | loads syntect's default syntax and theme sets once and records which bundled theme to colour with |
| `impl Highlighter { pub fn highlight(&self, code: &str, language: Option<&str>) -> Vec<Line<'static>> }` | highlights `code`, one `Line` per input line |

## Internal walkthrough

`Highlighter::new` loads `SyntaxSet::load_defaults_newlines()` and
`ThemeSet::load_defaults()` — syntect's bundled syntax/theme data — once,
storing them on the struct alongside the fallback language name from
config and the syntect theme name. This is why `Highlighter` is constructed once in `App::new` and
held on `App` rather than built per-card: loading these default sets isn't
free, and a card's `<pre>` block is rendered on every review-hot-path call
to `render_side`.

`highlight` resolves which syntax to use with a three-step fallback chain:
try the caller-supplied `language` (from a template's `language-xxx`
class, via `html.rs`'s `language_from_class`) against
`find_syntax_by_token`; if that's `None` or fails to match, fall back to
`find_syntax_by_name(&self.default_language)` — the value of
`Config::default_code_language`, "JavaScript" by default; if even that
somehow fails, fall back to `find_syntax_plain_text()`, which can never
fail. The colour scheme is the bundled syntect theme named by
`syntax_theme`, which `App::new` takes from the active
[Theme](/walkthrough/render/theme)'s `syntax_theme`: `base16-mocha.dark` for
`catppuccin`, `base16-ocean.dark` for `tokyo-night`, `InspiredGitHub` for
`paper` (a dark scheme's pale inks would vanish on its cream panels). There
is no separate config knob for it — picking the tanki `theme` picks it — and
a name missing from the theme set falls back to `base16-ocean.dark`. The actual highlighting loop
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
theme's `syntax_theme` (see [App state](/walkthrough/app/state)), then called from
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
`highlighted_code_is_readable_on_every_themes_panel` builds a `Highlighter`
with each theme's `syntax_theme`, highlights a JavaScript snippet, and
checks every coloured span has a WCAG contrast ratio of at least 2.5
against that theme's `surface` — the panel code is drawn on.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
