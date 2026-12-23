# src/render/typeans.rs

Everything type-in-the-answer needs that isn't UI drawing: detecting a
<code v-pre>{{type:Field}}</code>/<code v-pre>{{type:cloze:Field}}</code> card from its rendered HTML,
reducing the note's raw field value to the plain text Anki compares
against, and diffing what the reviewer typed against that expected text —
the model half of the type-answer feature, independent of how it's drawn.

## Public surface

| Item | Purpose |
|---|---|
| `pub struct TypeField { pub name: String, pub cloze: bool }` | which field a `[[type:...]]` token names, and whether it's the cloze variant |
| `pub fn parse_type_field(html: &str) -> Option<(TypeField, String)>` | finds the first `[[type:...]]` token in rendered HTML, returns it plus the HTML with `TYPE_SENTINEL` in the token's place |
| `pub const TYPE_SENTINEL: &str` | the mark `draw_review` replaces with the input or the result |
| `pub fn expected_answer(field_value: &str) -> String` | reduces a raw note field to the plain text Anki compares against |
| `pub fn cloze_expected(field_value: &str, ord: u32) -> Option<String>` | joins every cloze deletion matching a given card ordinal |
| `pub enum DiffKind { Good, Bad, Missed }` | per-character diff classification |
| `pub struct DiffSpan { pub kind: DiffKind, pub text: String }` | one coalesced run of same-kind diff characters |
| `pub struct TypeComparison { pub provided: Vec<DiffSpan>, pub correct: Vec<DiffSpan>, pub exact: bool }` | the two diffed lines (typed vs. expected) plus an exact-match flag |
| `pub struct CompareOpts { pub ignore_case: bool, pub ignore_whitespace: bool }` | comparison normalization flags |
| `pub fn compare(typed: &str, expected: &str, opts: CompareOpts) -> TypeComparison` | character-level diff of typed vs. expected |

## Internal walkthrough

Three regexes are compiled once via `LazyLock` at module scope rather than
per-call: `TYPE_TOKEN_RE` for `[[type:...]]`/`[[type:cloze:...]]`,
`SOUND_REF_RE` for `[sound:...]`, and `CLOZE_RE` for <code v-pre>{{cN::body}}</code>. The doc
comment on `CLOZE_RE` explains why there's one shared pattern instead of a
per-ordinal one: building a fresh `Regex` (and its DFA) for every card would
be wasteful when the same pattern, filtered afterward by captured ordinal,
does the job.

`parse_type_field` is a single `Regex::captures` call: group 1 (present or
not) tells cloze-vs-plain, group 2 is the field name (trimmed — Anki's own
syntax tolerates `[[type: Answer ]]`), and `TYPE_SENTINEL` is put in place of the
match by hand (`html[..m.start()]`, the mark, `html[m.end()..]`) rather
than via `replace` — the caller needs both the parsed token *and* the
marked HTML in one pass, and `replace` would need pattern reuse.

`expected_answer` is Anki's own three-step reduction, applied in order:
strip `[sound:...]` tokens first (a `<b>` inside a sound ref would otherwise
get parsed as real markup), then parse what's left as an HTML fragment via
`scraper` and collect every text node's content — this is what strips tags
and decodes entities in one move, since `scraper`'s text iterator yields
already-decoded text — then `.trim()`. Notably it does *not* use
`CLOZE_RE` or know anything about clozes; a plain <code v-pre>{{type:Field}}</code> card's
raw field value has no cloze markup to worry about.

`cloze_expected` is the cloze-specific counterpart, and its doc comment is
worth reading closely: `ord` is the zero-based card ordinal from
`cardsInfo`, and a card numbered `ord` shows cloze <code v-pre>{{c(ord+1)::...}}</code> — so
`want = ord.checked_add(1)?` is the first line, and `checked_add` (not a
bare `+ 1`) guards against a `u32::MAX` ordinal overflowing rather than
panicking. It then iterates every `CLOZE_RE` match in the field, skipping
any whose captured number fails to parse as `u32` (rather than aborting the
whole scan) and any that don't equal `want`, and for matches that do, splits
the body on the first `::` to drop the optional hint (<code v-pre>{{c1::weak::adjective}}</code>
shows `weak`, not `weak::adjective`) before joining every matching
deletion with `", "` — a card can carry multiple <code v-pre>{{c1::...}}</code> spans, and
Anki expects all of them typed, comma-separated. The joined text still goes
through `expected_answer` at the end (stripping any HTML/sound refs *inside*
a cloze body), and an empty result becomes `None` — the doc comment
explains this covers two distinct cases the caller treats the same way: no
cloze at all with that ordinal, or the deletions present but blank.

`push_span` and `compare` are the diff engine. `push_span` is the
coalescing helper: rather than emitting one `DiffSpan` per character, it
extends the last span if its `kind` matches, so a run of ten `Good`
characters becomes one span, not ten. `compare` first `normalize`s both
strings per `CompareOpts` (whitespace-collapse, then lowercase — in that
order, so `ignore_case` applies uniformly whether or not whitespace was
already touched), then runs `similar::TextDiff::from_chars` and walks
`iter_all_changes()`, mapping Anki's own `SequenceMatcher` semantics
(documented in the function's doc comment): `Equal` pushes `Good` onto
*both* `provided` and `correct`; `Delete` (a character the reviewer typed
that isn't in the expected text) pushes `Bad` onto `provided` only;
`Insert` (a character the reviewer was expected to type but didn't) pushes
`Missed` onto `correct` only. `exact` starts `true` and flips to `false` on
the first `Delete` or `Insert` — so a `Delete`-only diff (typed too much) or
`Insert`-only diff (typed too little) are both correctly non-exact even
though only one of `provided`/`correct` carries a non-`Good` span.

## Key excerpt(s)

The ordinal-selection guard in `cloze_expected` — `checked_add` avoids a
panic on pathological input, and `continue` on an unparsable number keeps
scanning instead of abandoning deletions already found:

```rust
let want = ord.checked_add(1)?;
let mut joined = String::new();
for caps in CLOZE_RE.captures_iter(field_value) {
    let Some(num) = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) else {
        continue;
    };
    if num != want {
        continue;
    }
```

The `compare` mapping from `similar`'s change tags to tanki's `DiffKind`,
the one place Anki's SequenceMatcher behaviour is translated into this
crate's vocabulary:

```rust
ChangeTag::Equal => {
    push_span(&mut provided, DiffKind::Good, ch);
    push_span(&mut correct, DiffKind::Good, ch);
}
ChangeTag::Delete => {
    exact = false;
    push_span(&mut provided, DiffKind::Bad, ch);
}
ChangeTag::Insert => {
    exact = false;
    push_span(&mut correct, DiffKind::Missed, ch);
}
```

## Callers / callees

Called from [Review actions](/walkthrough/app/review-actions) in
`app/state/typing.rs` and `app/state/review.rs`: `typeans::parse_type_field` on the raw question/answer HTML
before it reaches [HTML rendering](/walkthrough/render/html), `typeans::expected_answer`
and `typeans::cloze_expected` when building a `TypeAnswerState`, and
`typeans::compare` when the reviewer submits typed input. `expected_answer`
itself calls into `scraper` (the same HTML-fragment parser
[HTML rendering](/walkthrough/render/html) uses) rather than duplicating tag-stripping
logic.

## Tests

The `#[cfg(test)]` module is the largest in `render/` and pins, in three
groups: `compare` behaviour (exact match, extra-typed-character marked
`Bad`, missing-character marked `Missed`, a wrong character producing both
a `Bad` and a `Missed` span, an all-missing empty input, and that
`ignore_case`/`ignore_whitespace` each independently turn an otherwise
inexact comparison exact); `parse_type_field` (plain and cloze tokens,
`None` on no token, token at string start/end, first-token-wins on
multiple tokens, and whitespace trimming inside the token); and
`expected_answer`/`cloze_expected` (HTML-tag stripping, `[sound:...]`
stripping, entity decoding, a single deletion, joining same-ordinal
deletions while skipping others, hint-dropping, sound/HTML stripping
*inside* a cloze body, a missing-ordinal `None`, blank-deletion `None`,
and a deletion body spanning multiple lines).

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
- [Type answer](/flows/type-answer)
- [Configuration](/guide/configuration)
