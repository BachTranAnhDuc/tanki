# Flow: type-in-the-answer

Cards using Anki's <code v-pre>{{type:Field}}</code> (or <code v-pre>{{type:cloze:Field}}</code>)
templates get an input row instead of a plain reveal.

```mermaid
sequenceDiagram
    participant A as App
    participant TA as render::typeans
    participant AC as AnkiConnect

    Note over A: card front HTML contains [[type:Field]]<br/>or [[type:cloze:Field]]
    A->>TA: parse_type_field(html)
    TA-->>A: (TypeField { name, cloze }, html with token stripped)
    alt cloze
        A->>AC: cards_info([card_id])  (lazy — only for cloze)
        AC-->>A: ordinal
        A->>TA: cloze_expected(field_value, ord)
        Note over TA: joins every {{cN::…}} deletion whose<br/>number is ord+1
    else plain type field
        A->>TA: expected_answer(field_value)
        Note over TA: strips [sound:…], strips HTML tags,<br/>decodes entities, trims
    end
    TA-->>A: expected text, or None (unsupported → plain reveal)
    Note over A: TypeAnswerState { expected, unsupported: None }

    Note over A: user types into the input row (space types<br/>a literal space, it does not reveal)
    A->>AC: guiShowAnswer  (enter checks the answer)
    A->>TA: TypeComparison::compare(typed, expected, CompareOpts)
    TA-->>A: Vec<DiffSpan> { kind: Equal|Insert|Delete, text }
    Note over A: back side renders the diff — one row when<br/>both fit, "you"/"ans" stacked on two when not
```

`build_type_answer` (`src/app/state.rs`) is where this starts: it
inspects the front HTML for the `[[type:…]]` token and returns both
the HTML to render (token stripped) and the optional
`TypeAnswerState`. `unsupported: Some(note)` — a cloze ordinal that
couldn't be resolved, or a token naming a field the note doesn't carry
— degrades that one card to a plain reveal instead of failing the
session; `ord` is evaluated lazily via a closure so non-cloze cards
never pay the `cardsInfo` round-trip.

`CompareOpts` (`src/render/typeans.rs`) carries `ignore_case`/
`ignore_whitespace` from `[type]` in `config.toml` — see
[Configuration](/guide/configuration). Diffing itself uses the
`similar` crate's `TextDiff`, mapped from `ChangeTag` to tanki's own
`DiffKind`.
