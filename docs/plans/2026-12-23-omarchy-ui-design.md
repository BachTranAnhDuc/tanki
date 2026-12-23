# tanki: matching the Omarchy theme, and the UX fixes with it — design

Date: 2026-12-23
Status: design agreed; all four changes done: audio (#3), theme (#4), look (#5) and UX (#6)

## Goal

tanki should look like it belongs on the Omarchy desktop under any theme, and
its review screen should follow the card design in `anki-awesome` where that
makes sense in a terminal. The card hierarchy, colour roles and fixed sentence
carry over; serif type, font sizes and the phone rules do not.

## What is wrong today

Found by running the release build against a mock AnkiConnect serving a
read-only copy of real decks and cards.

**Theme**

- tanki has palettes for 3 themes. Every other one falls back to Catppuccin,
  which is 7 of the owner's 10 installed themes.
- The 3 palettes differ from Omarchy's. Kanagawa's accent is `#dcd7ba` and its
  selection `#363646`; tanki uses violet and wave-blue. Catppuccin's accent is
  blue; tanki uses mauve.
- On a light theme the body text is dark on a dark panel.

**UX**

- While typing an answer, the hints offer `r`, `s` and `q`, which only type
  letters.
- Replay cannot find the audio on any of the 870 cards that have it. `extract_audio`
  looks for `[sound:…]` or a file attribute, and the HTML from `guiCurrentCard`
  carries `[anki:play:a:0]` instead. On 48 Laws cards it matches `[sound:...]`
  inside a CSS comment and would play a file named `...`. Read from the code and
  the card data, not tested by ear. Each of those notes has exactly one sound, and
  every file exists.
- The `Definition` hint on Cloze Vocab fronts is drawn as a link that nothing
  opens.
- The headword has no style of its own. The provenance line runs together
  (`2.2A healthy eating planPhrasal Verbs and Idioms`).
- tanki's question recap pushes the sentence down on reveal, and repeats a
  question the card already shows.
- Wide tables wrap and break. Long cards give no sign of more text, and
  scrolling runs past the end. A stray `›` sits alone on JS and DSA cards.

## Decisions

### Theme

1. **Colours come from the active theme's `colors.toml`**, for every theme. The
   hand-tuned palettes go.
2. **Contrast is corrected, not assumed.** Text reaches 4.5:1 on the surface it
   is drawn on; outlines and bars reach 3:1. A colour that falls short has its
   lightness shifted in OKLab with its hue kept.
3. **Pinned names stay.** `theme = "catppuccin"`, `"tokyo-night"` and
   `"kanagawa"` hold Omarchy's own values and use the same code. Catppuccin is
   the fallback when there is no readable `colors.toml`.
4. **Light themes are supported** through the same correction.
5. **Code blocks are coloured from the palette**, which closes #1.
6. **A theme switch recolours the card on screen**, keeping the scroll position
   and any typed text.

| Role | `colors.toml` key |
|---|---|
| Outline, progress fill, key letters | `accent` |
| Selected row | `selection` as background |
| Button and key tint | `background` mixed 8% toward `foreground` |
| Dim text, rules, progress track | `muted` |
| Again / Hard / Good / Easy | `red` / `yellow` / `green` / `blue` |
| new / lrn / due | `blue` / `red` / `green` |
| Cloze, headword, section labels | `bright_yellow` |
| Correct / wrong / missed | `bright_green` / `bright_red` / `bright_magenta` |

Wrong text is also struck through and missed text underlined, so colour is never
the only cue.

### Look

7. **One outline around the main card or list**, square corners, on the
   terminal's own background. No filled slabs, left rails or spaced lettering.
8. **The outline is the accent colour.** After a typed answer is checked it turns
   green for an exact match, red for a miss.
9. **Review screen:**

```
 … › 2.2 - A Healthy Eating Plan                        new 29  lrn 6  due 0

┌─ Answer ─────────────────────────────────────────────────── Cloze Vocab ─┐
│  phr-v                                                                   │
│  I'm going away on holiday next week, happy to show off my new image!    │
│  ✗ put out  →  show off                                                  │
│  ──────────────────────────────────────────────────────────────────────  │
│  show sth off                                                            │
│  show people something that you are proud of                             │
│                                                                          │
│  NOTE                                                                    │
│  Separable: show off my image / show my image off.                       │
│                                                                          │
│  2.2 · A healthy eating plan · Phrasal Verbs and Idioms                  │
└─ 12/35 ━━━━━━━━━━━━━━━━─────────────────────────────────────────── 3:20 ─┘

    1 Again <1m        2 Hard 6m        3 Good 10m        4 Easy 4d

 r replay   u undo   s suspend   esc decks   q quit
```

10. **The typed answer lives under the sentence.** The input is on that line on
    the front and the result replaces it on the back, so nothing moves on reveal.
    An exact match shows one `✓` line. An empty answer shows no result line. A
    mostly wrong answer is shown whole in red, without marking letters that
    matched by chance.
11. **The recap goes** on cards whose back already repeats the question.
12. **Pictures sit inside the card**, on the right, with no frame or label of
    their own.
13. **Deck picker:**

```
┌─ Decks ──────────────────────────────────────────────  new   lrn   due ──┐
│  All due                                               892    42    45   │
│                                                                          │
│  ▸ 48 Laws of Power                                     16     2     ·   │
│  ▾ Coding Interview Patterns                            29     6     ·   │
│      00 - Interview Skills                              11     ·     ·   │
│      01 - Two Pointers                                  18     6     ·   │
│  ▸ JS Interview                                          7     4     2   │
└─ 10 decks ───────────────────────────────────────────────────────────────┘
```

    The outline wraps the list. Zeros are dots. The `T A N K I` row goes.

14. **Done and error screens** use the same box; the error outline is red.
    Behaviour is unchanged.
15. **Designed for a full or half-screen tile.** Compact mode gets the colours and
    keeps working. It starts below about 16 rows instead of 22; confirm the number
    on real cards.

### UX

16. **While typing, hints list only keys that work.** `Ctrl+R` replays and
    `Ctrl+S` suspends.
17. **`Tab` opens the hint** on the front. It is closed by default and never
    changes the grade.
18. **Scrolling stops at the end** and the outline shows `↓ 14 more`. `PgUp` and
    `PgDn` are added. `space` still grades Good.
19. **Tables wrap inside their cells.** When columns get too narrow, each row
    becomes `Header: value` lines.
20. **Card pieces:** a styled headword, a dim provenance line joined with ` · `, a
    blank line between sections, and no stray `›`.
21. **Anki plays the audio.** `r` asks Anki to replay the side it is on, and
    tanki has no player and no `autoplay` setting of its own. Changed on
    2026-12-23: the first version played the file named in the note's fields, and
    a check against the owner's Anki found two copies playing at once, because
    `guiShowAnswer` makes Anki autoplay the back. Autoplay is on in the owner's Anki, not off as
    first noted here.

## Filled in while writing this

Not discussed; say so if any is wrong.

- Inline code uses `cyan`, because cloze now has the yellow it used.
- Part-of-speech chips use `bright_blue` and register chips `bright_yellow`, as on
  the desktop cards. Other chips stay dim.
- Code blocks follow Omarchy's Helix template: keywords `magenta`, functions
  `blue`, types and numbers `yellow`, strings `green`, comments `muted`.

## Work

Four changes, in order. Each has its own tests and updates `README.md` and the
affected `site/` pages.

1. **Audio** — decision 21.
2. **Theme** — decisions 1–6.
3. **Look** — decisions 7–15.
4. **UX** — decisions 16–20.

## Checks

- Contrast: every role in every bundled palette, plus fixtures for a light theme
  and a low-contrast one, meets decision 2.
- Existing guards stay: no panic at any small size, and the terminal background
  is never painted.
- Screenshots of each screen under Kanagawa, Gruvbox, Nord and a light theme.
- Kitty graphics inside the outline in a real terminal.

## Known limits

- The rule was tried on the 34 palettes on the owner's machine. All reach 4.5:1
  and none lacks a key. In 9 of them two grades look nearly the same (6 already do
  in the raw theme, such as Lumon); the number and word tell them apart.
- A pinned theme is corrected against its own background, so on a terminal with a
  very different one it can still read badly.
- The done and error screens were reviewed in code only, and pictures were seen as
  half-blocks, not kitty graphics.

## Out of scope

Deck search, new session features, resuming after an error, and any change to the
card templates in `anki-awesome`.
