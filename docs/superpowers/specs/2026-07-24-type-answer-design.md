# tanki — type-in-the-answer (design)

**Date:** 2026-07-24
**Status:** Approved design, ready for implementation planning
**Feature:** Type-in-the-answer for Anki `{{type:Field}}` cards
**Builds on:** `2026-07-21-tanki-review-tui-design.md` (v1 review loop)

## Summary

Add Anki's classic *type-in-the-answer* to the tanki review loop. On the front of
a card whose template uses `{{type:Field}}`, the reviewer types their answer into
an input field; on reveal, tanki renders a character-level diff of the typed text
against the expected answer — correct characters in green, wrong ones in red,
missed ones underlined — mirroring desktop Anki's `typeGood` / `typeBad` /
`typeMissed` comparison.

Grading is unchanged: the diff is feedback only, the reviewer still grades `1`–`4`
by hand exactly as today. Regular (non-type) cards are entirely unaffected.

## Why tanki must own the diff

tanki drives Anki's real reviewer over AnkiConnect, but it renders its *own* TUI
from the HTML AnkiConnect returns — it does not display Anki's GUI. AnkiConnect
exposes no "submit typed answer → comparison HTML" action; that comparison lives
in the desktop reviewer's JavaScript, unreachable over the API (`guiAnswerCard`
only takes an ease number). Therefore tanki captures the input and computes the
diff itself. This is the core reason the feature is structured as a dedicated,
self-contained module rather than delegated to Anki.

## Key decisions

| Decision | Choice | Rationale |
|---|---|---|
| Which cards | Only cards Anki marks with `{{type:Field}}` | 1:1 with desktop; unambiguous scope; other cards behave exactly as today. |
| Diff layout | Anki-faithful two lines: a `provided` line (your typing) + a `correct` line | Matches desktop muscle memory; Anki itself uses monospaced provided/correct lines. |
| Match strictness | Anki-exact by default (case- and whitespace-sensitive, HTML/media stripped), with `ignore_case` / `ignore_whitespace` config toggles | Fidelity by default; leniency available for those who want it. |
| Grading | Manual `1`–`4`, unchanged; diff is feedback only | Matches desktop; the type box never auto-grades. |
| Structure | New self-contained `typeans` module of pure functions | Highest-value, fixture-testable surface; mirrors how `render` is treated; no coupling to ratatui/HTTP. |
| Diff engine | `similar` crate, char-level | A correct LCS diff is subtle; `similar` yields exactly the Equal/Delete/Insert opcodes needed. Pure Rust, no C deps. |

## Mechanism (verified)

Confirmed against the Anki manual (`docs.ankiweb.net/templates/fields.html`) and
AnkiConnect:

- `{{type:Field}}` shows a text box during review; on reveal Anki compares the
  typed input against the field's content, styling parts with CSS classes
  `typeGood` (right), `typeBad` (wrong), `typeMissed` (missing), on a monospaced
  provided/correct pair of lines. Single-line only. A `{{type:cloze:Text}}`
  variant exists.
- AnkiConnect's `guiCurrentCard` result already includes a `fields` map
  (`{ "Front": { "value": …, "order": … }, … }`) and `modelName`. The current
  `CurrentCard` struct simply does not deserialize them. The expected answer is
  therefore available in the *same* response tanki already fetches — no extra
  round-trip.

**Open implementation checkpoint:** Anki was offline during design, so the exact
in-HTML token form (`[[type:Field]]`) that Anki embeds in the rendered
question/answer could not be live-confirmed. Detection is isolated behind
`parse_type_field`, so if the live token differs, only that one function changes.
Confirm against a real type card as the first implementation step (a live
`guiCurrentCard` dump). Fallback if the token is absent from rendered HTML: fetch
the card template via `modelName` and scan for `{{type:`.

## Architecture

Follows the existing focused-module layout (`anki / render / media / app / ui /
config`). One new module plus small, additive changes to four existing ones.

### New: `render/typeans.rs` — detection, extraction, diff

Pure, ratatui-free, HTTP-free. Public surface:

```rust
pub struct TypeField { pub name: String, pub cloze: bool }

pub enum DiffKind { Good, Bad, Missed }
pub struct DiffSpan { pub kind: DiffKind, pub text: String }

pub struct TypeComparison {
    pub provided: Vec<DiffSpan>, // your line: Good + Bad
    pub correct:  Vec<DiffSpan>, // expected line: Good + Missed
    pub exact: bool,
}

pub struct CompareOpts { pub ignore_case: bool, pub ignore_whitespace: bool }

/// Find `[[type:Field]]` / `[[type:cloze:Field]]`; return the field plus the
/// HTML with the token removed. `None` => not a type card.
pub fn parse_type_field(html: &str) -> Option<(TypeField, String)>;

/// Strip HTML tags + `[sound:…]` / `<img>` refs from a field value.
pub fn expected_answer(field_value: &str) -> String;

/// SequenceMatcher-style char diff → spans.
pub fn compare(typed: &str, expected: &str, opts: CompareOpts) -> TypeComparison;
```

The diff module returns a model; `ui` maps `DiffSpan`s to styles. It is the
primary unit-test target, like `render`.

### `anki/types.rs` — expose field values

Extend `CurrentCard`, fully backward-compatible via serde defaults (every
existing mock/test still deserializes):

```rust
pub struct FieldValue { pub value: String, pub order: u32 }

pub struct CurrentCard {
    // …existing: card_id, question, answer, deck_name, buttons, next_reviews…
    #[serde(default)] pub fields: BTreeMap<String, FieldValue>,
    #[serde(rename = "modelName", default)] pub model_name: String,
}
```

### `app/state.rs` — type state on the review screen

`Screen::Review` gains one optional field; regular cards leave it `None` and keep
every existing transition (reveal / grade / undo / suspend / scroll) unchanged:

```rust
Review { card, side, front, back, type_answer: Option<TypeAnswerState> }

struct TypeAnswerState {
    field: String,
    expected: String,                    // HTML/media-stripped, computed once
    input: String,                       // what the reviewer has typed
    comparison: Option<TypeComparison>,  // filled in on reveal
}
```

- `enter_front`: `parse_type_field(&card.question)`. If `Some`, build
  `TypeAnswerState` (`expected` from `card.fields[name].value` via
  `expected_answer`) and render the front from the token-stripped HTML. If `None`,
  `type_answer = None`.
- `reveal`: when `type_answer.is_some()`, compute
  `comparison = compare(input, expected, opts)` and store it before switching to
  `Back`; strip the `[[type:…]]` token from the answer HTML before `render_side`
  so the raw token never appears.
- New: `App::is_typing()` → `true` iff `Review { side: Front, type_answer: Some }`.
- New: `App::type_key(key)` — text-entry handler (see Interaction).

### `run.rs` — route keys while typing

The event loop maps keys to `Action`s before the app sees them, so typing needs a
pre-keymap branch:

```
read key
  ├─ Ctrl-C                 → quit            (global hard-exit, any mode)
  ├─ app.is_typing()  → app.type_key(key):
  │       Char(c)           → input.push(c)   (letters, digits, space, punct — all literal)
  │       Backspace         → input.pop()
  │       Enter             → reveal (submit typed answer)
  │       Up / Down         → scroll body
  │       else              → ignore
  └─ otherwise        → existing config_keymap_action → handle(action)
```

### `ui/draw.rs` + `render/theme.rs` — the type strip

A dedicated strip appears between body and footer **only** for type cards
(vertical layout becomes `[header:1, body:Min(3), type-strip:4, footer:3]`;
unchanged for regular cards):

- **Front:** bordered single line `> {input}▌` (block cursor). Header hint becomes
  `type answer · enter: check`.
- **Back:** two monospaced lines — `provided` then `correct` — with `DiffSpan`s
  styled via three new `Theme` fields: `type_good` (green), `type_bad` (red),
  `type_missed` (yellow + underline).

```
┌ type-answer ─────────────────────┐
│ you      algorit·m               │   green matches, red 'm'
│ correct  algori t h m            │   missed 'h' underlined
└──────────────────────────────────┘
```

A dedicated strip (rather than inline at the token's position in the body) is
robust to arbitrary templates and simple to lay out. Inline-at-token is a possible
later refinement.

## Interaction model

On a type card's front, tanki is in *typing mode*:

- Printable characters (including `space`, digits `1`–`4`, `q`) are **literal
  text**. `space` types a space — it does **not** reveal.
- **`enter` reveals** (submits the typed answer for comparison). This is the one
  deviation from muscle memory, and only on type cards; non-type cards keep
  `space`/`enter` both revealing.
- `Backspace` edits; `Up`/`Down` scroll the body; `Ctrl-C` is the universal exit.
- After reveal, typing mode is off — the normal keymap resumes, so `1`–`4` grade,
  `space` grades Good, `u`/`s`/`q` behave exactly as today.

## Diff algorithm

`typeans::compare` replicates Anki's `SequenceMatcher` opcode mapping over
**characters**:

| Opcode | `provided` line | `correct` line |
|---|---|---|
| equal | `Good` | `Good` |
| delete (extra chars typed) | `Bad` | — |
| insert (chars missed) | — | `Missed` |
| replace | `Bad` | `Missed` |

`exact` is true iff every opcode is `equal`. Normalization
(`ignore_case` / `ignore_whitespace`) is applied to **both** strings *before*
diffing, so the rendered lines stay consistent with the verdict. Char-level
opcodes come from `similar` (`TextDiff::from_chars`).

## Config

New `[type]` section; defaults preserve Anki-exact behavior. Deserialized into
`TypeConfig { ignore_case, ignore_whitespace }` on `Config` via `#[serde(default)]`
so existing configs keep working.

```toml
[type]
ignore_case = false        # true → case-insensitive comparison
ignore_whitespace = false  # true → trim + collapse whitespace before comparing
```

`config.example.toml` and the README document the `space` (literal) vs `enter`
(reveal) distinction on type cards. No new keybindings are required.

## Error handling & edge cases

Every case degrades to a normal review — never a crash, never a stuck session:

- **Field named in token missing from `fields`** → `type_answer = None`, render
  normally, show a subtle `[type field 'X' not found]` note.
- **Empty input on reveal** → the whole `correct` line renders as `Missed`,
  `provided` empty (matches Anki).
- **`{{type:cloze:…}}`** → detected (`cloze: true`) but deferred: fall back to a
  normal reveal with a `[cloze type-in not yet supported]` note rather than
  mis-comparing against the raw field.
- **Multiple type tokens** → use the first, ignore the rest (Anki supports one).
- **Undo / suspend from a type card** → unchanged; `enter_front` rebuilds fresh
  `type_answer`; input resets per card.
- **Type card with audio / images** → orthogonal; existing media/autoplay path is
  unaffected.

## Testing strategy

Per-module, following the existing pattern (`typeans` is the primary focus, like
`render`):

- **`typeans`** (fixtures from real note types): `parse_type_field` (plain, cloze,
  missing token, token stripped from HTML); `expected_answer` (strips tags,
  `[sound:]`, `<img>`); `compare` — exact match, one wrong char, missing char,
  extra char, transposition, empty input, `ignore_case` on/off,
  `ignore_whitespace` on/off.
- **`anki`**: extend a mock result with a `fields` map → assert it deserializes;
  assert a result *without* `fields` still parses (backward-compat).
- **`app`**: `type_key` appends / backspaces; `enter` reveals and computes
  `comparison`; `space` is literal on a type front; grade works after reveal;
  `is_typing()` true only on a type-card front; input resets across advance/undo.
  Needs a `some_type_card` fixture in `app/fake.rs`.
- **`ui`**: `TestBackend` snapshot — front shows the input strip; back shows the
  provided/correct lines with expected substrings.

## Out of scope (this iteration)

- `{{type:cloze:Text}}` comparison (detected and gracefully skipped for now).
- Inline-at-token placement of the input/diff within the card body.
- Cursor movement / multi-line input (Anki type is single-line).
- Adopting a note type's own `typeGood`/`typeBad`/`typeMissed` CSS colors.

## Dependencies

Adds `similar` (char-level diff). No other new dependencies; audio, images, and
rendering paths are untouched.
