# tanki — deck tree, cloze type-in, card styling (design)

**Date:** 2026-08-31
**Status:** Approved design, ready for implementation planning
**Features:** (1) collapsible nested deck picker, (2) type-in-the-answer for
`{{type:cloze:Field}}` cards, (3) class-aware card rendering for the
anki-awesome template collection
**Builds on:** `2026-07-21-tanki-review-tui-design.md` (v1 review loop),
`2026-07-24-type-answer-design.md` (type-in-the-answer)

## Summary

Three changes that together make tanki usable against the author's real
collection (106 decks, three levels deep, cloze-based english decks authored in
`~/Documents/study/anki-awesome`):

1. The picker shows the deck **tree** — expandable, with due counts — instead of
   only top-level decks.
2. Typing works on `{{type:cloze:Text}}` cards, which is what every english
   template actually uses.
3. Card HTML renders as *styled structure* rather than a text dump: template
   `<script>` blocks and hidden audio holders stop leaking into the pane, and the
   anki-awesome class vocabulary maps to terminal styles.

## Observed state (verified)

| Claim | Evidence |
|---|---|
| Picker lists only top-level decks | `src/app/state.rs:124` filters `!d.name.contains("::")`; 7 of 106 decks reachable |
| Parent due counts are already aggregates | Live `getDeckStats`: `Word Skills` new=286 = sum of its children |
| `guiDeckReview` on a parent reviews children | Anki behaviour; today's single-deck queue relies on it |
| Cloze typing is hard-disabled | `src/app/state.rs:461` → `unsupported: Some("cloze type-in not yet supported")` |
| Every english template uses the cloze variant | `templates/english/cloze-vocab/default/front.html:14`, `back.html:12` |
| `CurrentCard` already carries `cardId` | `src/anki/types.rs:14` |
| Script/hidden text leaks into the TUI | `src/render/html.rs:125` falls through to `descend`, so `<script>` text nodes and `.hidden-audio` (`[sound:…mp3]`) render as visible text; `<hr>` silently vanishes |
| Live cloze note shape | Note 1777441442174: `Text = "And the coffee afterwards was a bit {{c1::weak}}."` |
| Chips are space-separated, not glued | `collapse_ws` (`src/render/html.rs:180`) turns inter-tag whitespace into one space, so `2.2 Taste Word Skills adjective` reads as prose — the defect is indistinguishability from body text, not missing separators |
| Grade buttons 2-4 are clipped today | `src/ui/draw.rs:206-209` pushes one `Line` per button into a `Constraint::Length(3)` footer whose inner height is 1; only `[1] Again` renders |
| Header overflows 80 columns on deep paths | `src/ui/draw.rs:135` formats the full path plus hint: `Word Skills::02 - SENSES::2.2 - Taste` reaches ~84 cells |

## Key decisions

| Decision | Choice | Rationale |
|---|---|---|
| Deck navigation | Collapsible tree, collapsed at start | 7 rows instead of ~90; hierarchy visible; scales as the collection grows. A flat indented list needs no expand state but forces scrolling past 16 OLL subdecks to reach `Word Skills`. |
| Deck selection | `space` queues the selected node's path only | Anki recurses into subdecks itself, so one `guiDeckReview` suffices. `All due` keeps the multi-root queue. |
| Cloze expected answer | Anki-faithful: `cardsInfo.ord` → cloze ordinal → parse `{{cN::…}}` from the note field | The field is already in `guiCurrentCard`; only the ordinal is missing. Deriving the ordinal from rendered HTML (`[...]` vs revealed text) is Anki-version-dependent and fragile. |
| Ordinal fetch cost | One `cardsInfo` call, only when a cloze type token is present | Non-cloze decks (Rubik, DSA, JS) pay nothing. |
| Ordinal fetch failure | Degrade that card to `unsupported`, keep the session | Keeps `enter_front` infallible; a transient AnkiConnect hiccup must not end a review. |
| Styling fidelity | Built-in class→style table plus `[styles.*]` config overrides | Deterministic, no CSS parsing, retunable without recompiling. A real CSS subset engine (parse `cardsInfo.css`, resolve cascade) would reproduce the four themes' exact hex colours and generalise to any deck, at ~450 LOC, a new dependency, and subtle specificity risk — deferred, not rejected. |
| Rule width | `<hr>` emits a sentinel line that `draw_review` expands to body width | `render_side` has no width; threading it through would force a re-render on resize. |

## 1. Deck tree

New module `src/app/deck_tree.rs`:

```rust
pub struct DeckNode {
    pub leaf: String,      // "2.2 - Taste"
    pub path: String,      // "Word Skills::02 - SENSES::2.2 - Taste"
    pub due: u32,          // DeckStat::total(), already an aggregate
    pub children: Vec<DeckNode>,
    pub expanded: bool,    // false initially
}

pub struct DeckTree { roots: Vec<DeckNode> }

impl DeckTree {
    pub fn build(stats: &[DeckStat]) -> DeckTree;
    pub fn visible_rows(&self) -> Vec<Row>;  // DFS; descends only into expanded
}
```

`build` splits each qualified name on `::` and inserts by path, sorting siblings
by name — the collection's numeric prefixes make lexicographic order correct.
A node is kept when its own `total() > 0` **or** any descendant is kept, so
`Default` disappears while `Word Skills::01 - THE BODY` survives to hold its due
children. Intermediate segments always exist in `deckNamesAndIds`; if one is ever
absent, `build` synthesizes a `due: 0` placeholder rather than dropping the
subtree.

`Screen::Picker` becomes `{ tree: DeckTree, selected: usize }` and `PickerEntry`
is removed. Rows render as `{indent}{marker} {leaf}  ({due} due)`, marker `▾`/`▸`
for parents and a space for leaves, two spaces of indent per depth. The synthetic
`All due` row stays first.

`Action` gains `Expand` / `Collapse`, default-bound to `l`,`right` and `h`,`left`,
added to `Keymap` and `config.example.toml`. `Collapse` on a leaf or an
already-collapsed node moves selection to the parent; `Expand` on a leaf is a
no-op. Because expand/collapse reshuffles row indices, selection is re-anchored by
**path** after each re-flatten, not by index; a vanished path clamps to row 0.

## 2. Cloze type-in

**Client.** New trait method `fn cards_info(&self, ids: &[i64]) -> Result<Vec<CardInfo>>`
invoking `cardsInfo`, with `struct CardInfo { ord: u32 }`.

**Expected answer.** New `typeans::cloze_expected(field_value: &str, ord: u32) -> Option<String>`,
mirroring Anki's own rule:

- match `\{\{c{ord+1}::(.+?)\}\}` with DOTALL, so multi-line clozes work;
- take each capture up to its first `::`, dropping the hint;
- join matches with `", "`;
- run the existing `expected_answer()` over the result to strip `[sound:…]`,
  tags and entities;
- return `None` when the field holds no cloze with that ordinal.

Live check: the note above with `ord = 0` yields `"weak"`.

**State.** `build_type_answer` gains a lazy `ord: impl FnOnce() -> Option<u32>`,
evaluated only in the `tf.cloze` branch, so the network call is skipped for
non-cloze cards. The `"cloze type-in not yet supported"` arm is deleted.
`unsupported` survives for two genuine cases: no cloze with that ordinal in the
field, and ordinal lookup failure.

**UI.** Unchanged. `is_typing()` already gates on `unsupported.is_none()`, so the
input strip, the footer hint, and the two-line `you`/`correct` diff light up as-is.

## 3. Class-aware rendering

Changes in `walk` (`src/render/html.rs`):

1. `"script" | "style" | "noscript" | "head" | "title" => {}` — no descend. This
   alone stops the JS source on every anki-awesome back template from reaching
   the pane.
2. `"hr" => rule line`.
3. Class lookup before the fallthrough, replacing the ad-hoc `.cloze` arm.
4. Skip any element whose inline `style` attribute contains `display:none`.
5. Strip `[anki:play:q:0]` / `[anki:play:a:0]` from text nodes. Found during the
   live run: modern Anki substitutes these for `[sound:…]` when it renders a
   card, and they were rendering verbatim into the body.
6. Collapse whitespace *across* element boundaries, not just within one text
   node. `collapse_ws` alone left `"] "` plus the newline between two `<span>`s
   as two spaces, and could open a line with a space.

New `src/render/class_style.rs`:

```rust
pub struct ClassRule {
    pub hidden: bool,        // drop subtree entirely
    pub block: bool,         // break line before and after
    pub uppercase: bool,
    pub style: fn(&Theme) -> Style,
    pub prefix: &'static str,
    pub suffix: &'static str,
}

pub fn rule_for(class_attr: &str, cfg: &StyleOverrides) -> Option<&ClassRule>;
```

Lookup splits the `class` attribute on whitespace and returns the **first table
entry present in that list**, so specific entries are declared before general ones
(`chip--ref` before `chip`). Styles are `fn(&Theme) -> Style` rather than literal
colours, keeping `Theme` the single palette; it gains `accent`, `label`, `dim` and
`chip` fields.

Built-in table, derived from the templates' CSS:

| Class | Treatment |
|---|---|
| `hidden-audio` | hidden — otherwise leaks `[sound:…mp3]` |
| `prompt-row` | hidden — otherwise leaves a stray `›`, since `parse_type_field` strips only the token |
| `audio-link` | hidden — a TUI has nothing to click |
| `prompt-mark`, `input-wrap` | hidden — tanki draws its own input strip |
| `breadcrumb-mark` | dim, `suffix " "` — unlike the prompt's `›`, a breadcrumb's is meaningful |
| `breadcrumb-text` | **inline** — the template uses a `<div>`, whose implied block break would otherwise split the marker from its title |
| `law-breadcrumb` | block |
| `audio-row` | block, dim, `prefix "♪ r: replay"` — its only child is the hidden link, so the prefix stands alone and still signals that the card carries audio |
| `chip--ref`, `chip--topic`, `chip--source`, `chip--pos`, `chip--register`, `chip` | dim, `prefix "["`, `suffix "] "` |
| `cloze` | accent + bold |
| `divider` | rule |
| `section-label`, `tip-label`, `term-label`, `syn-label`, `ant-label` | uppercase, bold, label colour |
| `term-value` | bold |
| `book-see-also` | dim |
| `cloze-text`, `definition`, `section-body`, `book-section`, `book-tip`, `meta-row` | block |
| `typeGood`, `typeBad`, `typeMissed` | existing diff colours |

Overrides live under `[styles."section-label"]` with `fg`, `bold`, `italic`,
`dim`, `underline`, `uppercase`, `prefix`, `suffix`, `hidden`, `block`, `inline`,
merged over the built-in table at load. A small `parse_color` accepts colour
names and `#rrggbb`.
An unparseable colour is a startup `Error::Config` naming the class — loud at
load, never a silent per-card fallback. Unknown class *names* are accepted, so
future template classes can be styled without a tanki release.

## 4. Layout fixes surfaced by the wireframe

Both defects live on surfaces this work already touches, so they are in scope
rather than deferred.

**Grade footer.** `draw.rs:206-209` builds one `Line` per grade button, but the
footer is `Constraint::Length(3)` — inner height 1 — so only `[1] Again <1m` is
ever visible. Fix: join the buttons into a single `Line` of spans,
`[1] Again <1m  [2] Hard <10m  [3] Good 1d  [4] Easy 4d`, which is 56 cells and
fits 78. The `take(card.buttons.len())` guard stays.

**Header truncation.** `draw.rs:135` formats the full deck path plus the hint;
`Word Skills::02 - SENSES::2.2 - Taste` reaches ~84 cells and gets clipped on the
right, losing the hint. Fix: truncate the *deck path* from the left with a
leading `…` so the deepest, most informative segment survives, and size the
truncation against the actual `chunks[0].width` so the hint is never lost.

## 5. Returning to the picker

Added after the first live session: with a browsable 100-deck tree there was no
way back to it — `q` is `Action::Quit`, which `handle` intercepts globally and
exits tanki.

`Action::Back`, bound to `esc`, is accepted from `Review`, `Done` and `Error`.
`return_to_picker` stops audio, clears the image, scroll and deck queue, calls
`guiDeckBrowser` best-effort so Anki's own window stops sitting on an abandoned
card, then **refetches deck stats** — grading has changed the counts — and
rebuilds the tree.

A plain rebuild would collapse the whole hierarchy, throwing away the reviewer's
place in it, so `App` stashes `(expanded_paths, selected)` when a deck is chosen
and `DeckTree::expanded_paths` replays the shape onto the fresh tree; `selected`
is clamped to the new row count. Because every printable key is literal text on
a type-answer front, `type_key` handles `KeyCode::Esc` directly — otherwise the
input buffer would swallow the only way out.

Both footers advertise `· esc: decks`, and the `Done` screen now reads
"Press esc to pick another deck, or q to exit".

**Binding bug fixed here too:** `parse_binding` had no `"left"`/`"right"` cases,
so the arrow bindings added for expand/collapse silently never matched — only
`l`/`h` worked. It now also accepts `esc`/`escape` and `tab`.

## Wireframe

`2026-08-31-wireframe.html`, next to this document: six 80-column frames drawn
with the box characters ratatui emits — picker collapsed, picker drilled to
`2.2 - Taste`, review front with the live type box, review back with the
`week`/`weak` diff, and the current-versus-target body render side by side.
Deck names and counts are live; card content is note 1777441442174.

## Testing

- `deck_tree`: fixtures mirroring live names — `Default` pruned;
  `Word Skills::01 - THE BODY` kept via a due descendant; sibling order;
  synthesized intermediate; collapsed view = 7 rows; expand adds children;
  collapse-on-leaf selects the parent; path survives a re-flatten.
- `typeans::cloze_expected`: single cloze; two same-ordinal clozes joined `", "`;
  hint stripped (`{{c1::weak::adj}}` → `weak`); `[sound:…]` stripped; wrong
  ordinal → `None`; multi-line body.
- `state`: cloze card with `ord` → `is_typing()`, `expected == "weak"`;
  `cards_info` error → `unsupported`, `is_typing()` false, plain reveal still
  works. `FakeClient` gains `cards_info`.
- `html`: script/style text absent; `hidden-audio` filename absent; `hr` emits the
  sentinel; chips bracketed and spaced; `section-label` uppercased; the existing
  `.cloze` test still passes.
- `draw`: sentinel expands to body width; all four grade labels appear in an
  80x30 `TestBackend` buffer; a deep deck path leaves the header hint intact.

**Acceptance evidence is a live run**, not the unit tests: launch `tanki`, drill
`Word Skills` → `02 - SENSES` → `2.2 - Taste`, type `weak`, confirm the diff and a
clean card body.

## Non-goals

No CSS parsing or cascade resolution. No fuzzy deck filter (a natural later
addition on top of the tree). No cloze hint display. No typing on cards without a
`{{type:}}` token. No auto-grading — the diff stays feedback-only.
