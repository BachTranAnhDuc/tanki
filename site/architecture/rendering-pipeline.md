# Rendering pipeline

`render` owns exactly one translation: a card side's HTML into styled
terminal lines, plus the media filenames that HTML mentions. It is a
module rather than a helper in `ui` because it is the only part of
tanki that is a pure function of its inputs — no `App`, no socket, no
files, no terminal — which is what makes card rendering testable at
all, and what forces the one cross-module protocol described below.

```mermaid
flowchart LR
    html[Card HTML<br/>from CurrentCard] --> rs[render::html::render_side]
    cm[render::class_style::ClassMap] --> rs
    hl[render::code::Highlighter] --> rs
    th[render::theme::Theme] --> rs
    rs --> out["RenderedSide { text, images, audio }"]
    out --> draw[ui::draw::draw]
    draw --> term[ratatui Terminal]

    html --> mr[render::media_refs::extract_images / extract_audio]
    mr --> li[media::images::load_image]
    mr --> ap[media::audio::AudioPlayer]
    li --> img[ratatui-image StatefulProtocol]
    img --> draw
```

## Boundary

Inbound, three modules name `render` and no others do. `app::state`
drives it: `App::new` builds the three long-lived inputs
(`ThemeSource::new`, `Highlighter::new`, `ClassMap::new`; `App::refresh_theme`
rebuilds them when Omarchy switches theme), `enter_front`
and `reveal` call `render_side` once per card side, and
`build_type_answer` and `reveal` call into `typeans`. The `ui` module
only consumes — `Theme` in `ui::chrome`, `ui::picker`, `ui::done`,
`ui::error` and `ui::review`, `RULE_SENTINEL` in `ui::review`,
`DiffKind` and `DiffSpan` in `ui::review::typing` — and it reads a
`RenderedSide`'s `text` out of `Screen::Review`
and never calls a `render` function that produces one. `config`
imports `StyleOverride` as a field type and nothing else.

Outbound, `render` depends on `scraper` (html5ever) for the DOM,
`regex` for the media and token passes, `syntect` for code colour,
`comfy_table` for `<table>`, `similar` for the answer diff, and
ratatui's `Style`/`Span`/`Line`/`Text` types. The single non-leaf
dependency inside tanki is `crate::error::{Error, Result}`, used by
`ClassMap::new` alone.

The negative half of the boundary is the load-bearing half. `render`
takes no `App` and no `AnkiClient`, opens no socket, and reads no
file — the `[sound:…]` and `<img src=…>` names it returns are strings,
and resolving them against `media_dir` is [Media](/architecture/media)'s
job. It does not read `Config` either: `StyleOverride` in
`class_style.rs` is the `Deserialize` target for a
`[styles."<class>"]` table, but `Config::load` does the reading and
`App::new` does the translation, and `reveal` translates `[type]`
into `CompareOpts`.

And `render` never learns the terminal width. It cannot: `render_side`
runs when a card is entered, the width is a property of the frame being
drawn, and the width changes under it on every resize. That single
absence is the whole reason `RULE_SENTINEL` exists — see
[Invariants](#invariants).

The payoff is testability. `render_side`'s own `#[cfg(test)]` module
renders raw HTML fragments against a `Theme::default()`, an empty-override
`ClassMap`, and a `Highlighter::new("JavaScript", "base16-ocean.dark")`, and the `typeans`
tests call `parse_type_field` / `cloze_expected` / `compare` on plain
`&str` — no `App`, no fake client, no AnkiConnect.

## Types across the boundary

| Type | Direction | Defined in | Note |
|---|---|---|---|
| `pub fn render_side(html: &str, theme: &Theme, hl: &crate::render::code::Highlighter, classes: &ClassMap) -> RenderedSide` | in | `src/render/html.rs` | the whole rendering entry point; infallible |
| `pub struct RenderedSide { pub text: Text<'static>, pub images: Vec<String>, pub audio: Vec<String> }` | out | `src/render/html.rs` | fully owned, so it can be parked in `Screen::Review` |
| `pub const RULE_SENTINEL: &str = "\u{1}tanki-rule\u{1}"` | out | `src/render/class_style.rs` | two U+0001 bytes around a literal name — card text cannot collide with it |
| `pub fn ClassMap::new(theme: &Theme, overrides: &BTreeMap<String, StyleOverride>) -> Result<ClassMap>` | in | `src/render/class_style.rs` | fallible, like `Theme::named`; both run at startup, and again together when Omarchy switches theme |
| `pub fn ClassMap::rule_for(&self, class_attr: &str) -> Option<&ClassRule>` | within | `src/render/class_style.rs` | `walk` in `html.rs` is the only caller |
| `pub struct ClassRule { pub hidden: bool, pub block: bool, pub rule: bool, pub inline: bool, pub uppercase: bool, pub style: Style, pub prefix: String, pub suffix: String }` | within | `src/render/class_style.rs` | `hidden` drops a subtree, `rule` emits `RULE_SENTINEL`, `inline` cancels a block-level tag's break |
| `pub struct StyleOverride { fg, bold, italic, dim, underline, uppercase, prefix, suffix, hidden, block, inline }` | in | `src/render/class_style.rs` | every field `Option`; `#[serde(default, deny_unknown_fields)]` |
| `pub fn Highlighter::new(default_language: &str, syntax_theme: &str) -> Highlighter` | in | `src/render/code.rs` | fed `Config::default_code_language` (`"JavaScript"` by default) and the active theme's `syntax_theme` |
| `pub fn Highlighter::highlight(&self, code: &str, language: Option<&str>) -> Vec<Line<'static>>` | within | `src/render/code.rs` | `<pre>` only |
| `pub struct Theme { … }`, `Theme::named(name, truecolor)`, `theme_names()`, `Theme::quantise`, `impl Default` | in | `src/render/theme.rs` | one flat struct of `Style` fields built from one of three compiled palettes (`catppuccin`, `tokyo-night`, `kanagawa`), picked by `Config::theme` through `ThemeSource` (which also follows Omarchy's selected theme for `theme = "omarchy"`) and rendered either as RGB or its xterm-256 quantisation; `named` looks the name up in the private `THEMES` table and is fallible — an unknown name is `Error::Config`. `theme_names()` yields the palette names, `catppuccin` first. `Default` is Catppuccin Mocha in truecolor. `ui::draw` calls `quantise` after each frame to snap RGB the palette does not own (syntect, `#rrggbb` overrides) on a 256-colour terminal |
| `pub fn extract_images(html: &str) -> Vec<String>` / `pub fn extract_audio(html: &str) -> Vec<String>` | within | `src/render/media_refs.rs` | `render_side` is the only caller in `src`; both are re-exported from `render` |
| `pub fn parse_type_field(html: &str) -> Option<(TypeField, String)>` | in | `src/render/typeans.rs` | returns the field plus the HTML with the first `[[type:…]]` token removed |
| `pub struct TypeField { pub name: String, pub cloze: bool }` | out | `src/render/typeans.rs` | `cloze` is set by the optional `cloze:` capture group |
| `pub fn expected_answer(field_value: &str) -> String` | in | `src/render/typeans.rs` | non-cloze expected text |
| `pub fn cloze_expected(field_value: &str, ord: u32) -> Option<String>` | in | `src/render/typeans.rs` | `None` means nothing to compare against |
| `pub fn compare(typed: &str, expected: &str, opts: CompareOpts) -> TypeComparison` | in | `src/render/typeans.rs` | a free function, not a method on `TypeComparison` |
| `pub struct CompareOpts { pub ignore_case: bool, pub ignore_whitespace: bool }` | in | `src/render/typeans.rs` | `Copy + Default`; both default false |
| `pub struct TypeComparison { pub provided: Vec<DiffSpan>, pub correct: Vec<DiffSpan>, pub exact: bool }` | out | `src/render/typeans.rs` | two parallel span runs, one per drawn row |
| `pub struct DiffSpan { pub kind: DiffKind, pub text: String }` | out | `src/render/typeans.rs` | runs of one `kind` are coalesced into a single span |
| `pub enum DiffKind { Good, Bad, Missed }` | out | `src/render/typeans.rs` | `Bad` only ever appears in `provided`, `Missed` only in `correct` |

Everything above is re-exported from `src/render/mod.rs` except
`parse_type_field`, `expected_answer`, `cloze_expected` and `compare`,
which callers reach as `typeans::…`.

## Invariants

- **`RULE_SENTINEL` is the render→`ui` wire protocol for horizontal
  rules.** `<hr>` and any element carrying a `rule` class (`.divider`
  in the built-in table) do not produce a rule; they produce a whole
  `Line` holding the single span `"\u{1}tanki-rule\u{1}"`. `expand_rules`
  in [UI layout helpers](/walkthrough/ui/layout-helpers) then matches
  any line that is exactly one span with that content and replaces it
  with `─` repeated to the body's real inner width. The reason is the
  boundary above: the renderer runs once per card side and the width is
  a per-frame, resize-dependent property, so a rule drawn at render
  time would be wrong at the first resize. Both consequences are worth
  stating — the sentinel must never reach the screen (a page that
  forgets `expand_rules` prints two control characters and the word
  `tanki-rule`), and the match is exact, so wrapping the sentinel in
  another span or appending to its line silently turns it back into
  literal text. `ui::review::draw_review` also emits one itself, under
  the back side's dim question recap, precisely so it goes through the
  same expansion. **This page is the only place on the site that
  explains the mechanism**;
  [render/html.rs](/walkthrough/render/html) says it emits one and
  [UI layout helpers](/walkthrough/ui/layout-helpers) says it expands
  one, and both link here.
- **Media extraction runs on the raw HTML, before the DOM exists.**
  `render_side` calls `extract_images` and `extract_audio` on its `html`
  argument first, then parses the same string with
  `Html::parse_fragment`. This is deliberate rather than incidental:
  the anki-awesome templates park audio in a `display:none` holder or a
  `.hidden-audio` element, and the DOM walk drops both subtrees, so a
  regex pass afterwards over the *visible* text would find nothing. Two
  passes over one string buy a `[sound:…]` that plays without ever
  being shown.
- **`Ctx::upper` is a depth counter, not a flag.** A `uppercase` class
  rule such as `section-label` must uppercase every descendant text
  node, not only the spans written directly under the labelled element,
  so `walk_ruled` increments `upper` on entry and decrements it on
  exit, and `Ctx::push_span` uppercases whenever `upper > 0`. A boolean
  would be clobbered by the inner of two nested labels and would
  restore the wrong value on the way out. The same function resets
  `upper` to `0` around a rule's `prefix`/`suffix` and restores it
  after, because an affix is literal decoration — a chip's `[` is not
  part of the content it brackets.
- **Whitespace collapses across inline element boundaries, not only
  within a text node.** `collapse_ws` squeezes runs inside one text
  node; that is not enough, because a chip's `"] "` suffix followed by
  the newline text node between two `<span>`s yields two independently
  collapsed single spaces. `Ctx::push_span` therefore drops an
  all-whitespace push when the previous span already ends in
  whitespace, which also guarantees a line never opens with a space.
- **Invisible subtrees are dropped, never rendered as text.** `walk`
  returns immediately for `script`, `style`, `noscript`, `head` and
  `title`, and for any element whose inline `style` attribute satisfies
  `is_display_none`. A `<script>` body is a text node like any other,
  so descending into it would dump JavaScript source into the card
  pane. `is_display_none` splits the attribute on `;` and `:` by hand
  rather than adding a CSS parser for one property.
- **`[anki:play:…]` and `[sound:…]` are different mechanisms.**
  `strip_av_tags` removes `[anki:play:q:0]`-style directives from every
  text node before it is pushed: modern Anki substitutes them *for*
  `[sound:…]` when it renders a card, and they address Anki's own
  player, so they are noise to a terminal. `[sound:…]` tokens are the
  raw media syntax, are read by `extract_audio`, and are hidden from
  the pane by the class rules instead.
- **Class-rule precedence is table order, not attribute order.**
  `rule_for` scans `ClassMap`'s `Vec` and returns the first entry whose
  name appears among the attribute's whitespace-separated classes, so
  `builtin` lists specific classes before general ones —
  `chip--ref` … `chip--register` before `chip`, `tip-label` before
  `section-label`. Templates emit `class="chip chip--ref"`, so keying on
  attribute order would make the rule depend on how the template author
  typed it. Overrides are applied *in place* by `ClassMap::new` for
  exactly this reason: retuning `[styles."chip"]` must not move `chip`
  ahead of `chip--ref`. A class the built-in table has never heard of
  is appended, so it has the lowest precedence.
- **A `RenderedSide` always has at least one line, and
  `Highlighter::highlight` always returns at least one.** `render_side`
  pushes a `Line::default()` when the walk produced nothing, and
  `highlight` does the same for empty code. Neither guards against a
  panic — `recap_line` and `expand_rules` both tolerate an empty
  `Text` — the point is that a side which renders to no visible text
  is drawn as one blank row rather than as nothing at all, so an empty
  template reads as an empty card instead of as a pane that failed to
  draw. An empty `<pre>` keeps its row for the same reason.

## Failure modes

| Failure | Raised as | Handled where | User sees |
|---|---|---|---|
| `[styles."x"].fg` is neither a ratatui colour name nor `#rrggbb` | `Error::Config` from `StyleOverride::apply`, via `parse_color` returning `None` | propagates out of `ClassMap::new` → `App::new` → the `?` in `run::run` | tanki exits with status 1 before any screen is drawn; `main` prints nothing for it, unlike the preflight failures `run::run` reports itself — see [Startup](/flows/startup) |
| `theme = "x"` names no built-in theme | `Error::Config` from `ThemeSource::new`, listing `omarchy` and `theme_names()` | propagates out of `App::with_omarchy` → the `?` in `run::run` | tanki exits with status 1 before any screen is drawn, same path as a bad `[styles]` colour |
| `[styles."x"]` carries an unknown key | serde error at `Config::load`, from `deny_unknown_fields` | earlier still — before `render` is involved at all | config load fails; see [Configuration](/guide/configuration) |
| `[styles."x"]` names a class no template emits | not a failure | `ClassMap::new` appends a fresh `ClassRule` | nothing; the rule simply never matches |
| an element's `class` matches no table entry | not a failure | `rule_for` → `None` | theme defaults; blocking decided by tag name alone |
| `<pre>` with no `language-…` class, or an unknown one | not a failure | `Highlighter::highlight` falls through `find_syntax_by_token` → `find_syntax_by_name(default_language)` → `find_syntax_plain_text` | code coloured as `Config::default_code_language` (`JavaScript`) or left plain |
| syntect's `highlight_line` returns `Err` | **swallowed** in `line_spans_or_fallback` | one unstyled `Span` carrying the raw line | that line keeps its text but loses its colour; `unwrap_or_default()` here would have dropped the content instead |
| a `<tr>` whose children include no `<td>`/`<th>` | not a failure | skipped by `render_table` before `add_row` | that row is absent from the box drawing |
| malformed or unbalanced card HTML | not a failure | html5ever error-corrects inside `Html::parse_fragment` | best-effort text; no error path exists to take |
| an `[[type:…]]` token naming a field the note lacks, an unresolvable cloze ordinal, or no deletion at that ordinal | not a failure | `build_type_answer` in `src/app/state/typing.rs` sets `unsupported: Some(note)` | a dim note in place of the input strip, and that one card falls back to a plain reveal — see [Type answer](/flows/type-answer) |

`ThemeSource::new` (and `Theme::named` under it) and `ClassMap::new` are the module's only fallible entry
points, and both run at startup (and again, with a theme that already built, when Omarchy switches theme). That is the design: a bad theme name
or colour is loud immediately
rather than degrading one card in the middle of a session. Everything
else in `render` degrades, because there is no useful way to report a
per-card rendering surprise to someone mid-review. The general error
funnel is described at
[Error funnel](/architecture/overview#error-funnel); `render` sits
outside it, since `render_side` returns no `Result`.

## Cost & blocking

`render_side` is on the review hot path: `enter_front` runs it once for
the question, `reveal` once for the answer, and both are synchronous
calls inside `App::handle`. Per card side it does two full passes over
the HTML string — the regex media pass and `Html::parse_fragment` — and
allocates a fully owned `RenderedSide`, because the `Text<'static>` is
parked in `Screen::Review` long after the HTML string it came from is
out of scope.

`extract_images` and `extract_audio` call `Regex::new` on every
invocation, so each render recompiles three patterns. This is the one
place in `render` that does not use a `LazyLock` static, unlike
`typeans`'s `TYPE_TOKEN_RE` / `SOUND_REF_RE` / `CLOZE_RE` and
`html.rs`'s `AV_TAG_RE` — all four compiled once per process, with
`CLOZE_RE` deliberately matching every ordinal so a per-ordinal pattern
never has to rebuild its DFA per card.

Constructed in `App::with_omarchy`, and again by `App::refresh_theme` (from `ThemeSource::poll`) when Omarchy switches theme: `ThemeSource::new` picks the configured
palette, takes `supports_truecolor()` (which reads `COLORTERM`) and builds
its flat struct of `Style`s; `Highlighter::new` loads syntect's
`SyntaxSet::load_defaults_newlines()` and `ThemeSet::load_defaults()` and
records the theme's `syntax_theme`; `ClassMap::new`
builds a `Vec` pre-sized for 32 entries and applies the config
overrides. These are the only caches in the module, and they are keyed
on nothing — there is no memo of rendered sides, so re-entering a card
re-renders it from scratch.

Per construct rather than per card: a `comfy_table::Table` for each
`<table>`, a syntect `HighlightLines` for each `<pre>`, and a
`String` of the whole `<pre>`'s descendant text via `node_text` before
highlighting.

Downstream, the drawing end pays per frame, not per card:
`draw_review` clones `front.text` on the back side for the dim question
recap, and `expand_rules` rebuilds the whole `Text` every redraw.
`render` itself never blocks on I/O, but it runs on the same single
thread as the draw loop, at the redraw cadence described under
[Blocking model](/architecture/overview#blocking-model).

## Where to change it

- **Support a new HTML tag.** Add an arm to the `match name` in `walk`
  ([render/html.rs](/walkthrough/render/html)), before the `_ =>`
  fallthrough. If it should merely break lines, add it to the
  `tag_is_block` list inside that fallthrough (`p`, `div`, `h1`, `h2`,
  `h3`, `li`) instead — `walk_ruled` already handles affixes, styling
  and `inline` overrides for it.
- **Add a `[styles.*]` knob.** Three edits, all in
  [render/class_style.rs](/walkthrough/render/class-style): an
  `Option` field on `StyleOverride`, its counterpart on `ClassRule`,
  and a branch in `StyleOverride::apply`. Then honour the new
  `ClassRule` field wherever it belongs — `walk` for a
  subtree-level decision like `hidden`, `walk_ruled` for a
  content-level one like `prefix` — and document it in
  [Configuration](/guide/configuration), because `deny_unknown_fields`
  makes an undocumented knob a hard config error rather than a
  silently ignored one.
- **Add a built-in class or reorder precedence.** `builtin` in
  [render/class_style.rs](/walkthrough/render/class-style). Insert
  position *is* precedence; put a specific class ahead of the general
  one it refines.
- **Accept a new colour spelling.** `parse_color`, same file.
- **Change the code colour scheme.** Each palette's `syntax_theme` in
  [render/theme.rs](/walkthrough/render/theme) names the bundled syntect
  theme [render/code.rs](/walkthrough/render/code) colours with; keep
  `every_theme_names_a_syntax_theme_that_exists` (an unknown name
  silently falls back to `base16-ocean.dark`) and
  `highlighted_code_is_readable_on_every_themes_panel` passing against
  the palette's `surface`.
- **Add a theme slot.** A field on `Theme`, a role on the private
  `Palette` with a value in each of `CATPPUCCIN`, `TOKYO_NIGHT` and
  `KANAGAWA`, and its wiring in `Theme::build` in
  [render/theme.rs](/walkthrough/render/theme), then a `builtin` rule
  or a `walk` arm that reaches for it.
- **Add a theme.** A new `Palette` const and one row for it in the
  private `THEMES` table, same file; `Theme::named`, `theme_names()` and
  the tests that iterate every theme pick it up from there.
- **Change answer-diff semantics.** `compare` and `CompareOpts` in
  [render/typeans.rs](/walkthrough/render/typeans) for the comparison
  itself; `diff_spans` and `type_strip_lines` in
  `src/ui/review/typing.rs` ([ui/review/](/walkthrough/ui/review)) for how the two span runs are
  drawn. The flow across both ends is [Type answer](/flows/type-answer).

What happens to the `images` and `audio` filename lists after they
leave `render` belongs to [Media](/architecture/media).

## Files in this module

Per-file detail: [render/html.rs](/walkthrough/render/html),
[render/class_style.rs](/walkthrough/render/class-style),
[render/theme.rs](/walkthrough/render/theme),
[render/typeans.rs](/walkthrough/render/typeans),
[render/media_refs.rs](/walkthrough/render/media-refs),
[render/code.rs](/walkthrough/render/code).
