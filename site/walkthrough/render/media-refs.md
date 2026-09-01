# src/render/media_refs.rs

Finds every image and audio filename referenced by a card's raw HTML, by
regex rather than DOM traversal — this is a deliberate second pass separate
from [HTML rendering](/walkthrough/render/html)'s `scraper`-based walk, run
before that walk strips or hides the elements those filenames live in.

## Public surface

| Item | Purpose |
|---|---|
| `pub fn extract_images(html: &str) -> Vec<String>` | every `<img src="...">` filename, in document order |
| `pub fn extract_audio(html: &str) -> Vec<String>` | every audio filename, from `[sound:...]` tokens and replay-button attributes, deduplicated |

## Internal walkthrough

`extract_images` is one regex, ``<img[^>]*\ssrc\s*=\s*["']([^"']+)["']``,
applied with `captures_iter` and collected straight into a `Vec<String>` —
no dedup, no filtering, because a card legitimately showing the same image
twice should report it twice (callers that care about uniqueness, like the
image pane, only ever look at the first entry).

`extract_audio` runs two independent regexes over the same HTML and merges
their results. The first, `\[sound:([^\]]+)\]`, matches Anki's own raw
media syntax — the token that appears directly in note field text and
that `typeans::expected_answer` also strips. The second,
``(?:data-file|src)\s*=\s*["']([^"']+\.(?:mp3|ogg|wav|m4a|flac))["']``,
matches the `data-file`/`src` attribute on the replay-button markup Anki's
templates render for that same audio — a different HTML shape carrying the
same underlying file. Anki templates can (and do) emit both for one clip:
the `[sound:...]` token drives Anki's own web player, while an
`anki-play`/`.replay-button` element with a `data-file` attribute gives the
desktop app something clickable. Because both mechanisms can name the same
file, the second loop explicitly checks `if !out.contains(&f)` before
pushing — the first regex's matches are trusted as already-unique (one
`[sound:...]` token per occurrence), but the second must guard against
re-adding a file the first already found.

Both functions run on the *raw* HTML, before `render_side`'s DOM walk —
that walk actively strips `<img>` tags and drops `display:none`/`.hidden-
audio` subtrees, and those hidden elements are exactly where sound tokens
and replay buttons commonly live in Anki templates (see `class_style.rs`'s
`hidden-audio` and `audio-link` built-in rules). Running these regexes
first, over the unmodified string, is what keeps a hidden audio player's
filename recorded even though `render_side` never renders anything from
that part of the tree.

## Key excerpt(s)

The dedup check that keeps a `[sound:...]` token and a replay button
naming the same file from double-counting:

```rust
let attr = Regex::new(r#"(?:data-file|src)\s*=\s*["']([^"']+\.(?:mp3|ogg|wav|m4a|flac))["']"#)
    .unwrap();
for c in attr.captures_iter(html) {
    let f = c[1].to_string();
    if !out.contains(&f) {
        out.push(f);
    }
}
```

## Callers / callees

Called from [HTML rendering](/walkthrough/render/html)'s `render_side`,
before it parses the same HTML with `scraper` — the two extraction calls
run first, so their results land on `RenderedSide::images`/`::audio`
regardless of what the DOM walk later strips or hides. The filenames they
return are resolved into actual media by [Images](/architecture/media) and
[Audio](/architecture/media) (`src/media/`) once the review UI has a card
on screen.

## Tests

The `#[cfg(test)]` module pins: `<img src>` extraction with both quote
styles, `[sound:...]` token extraction, replay-button `data-file`
extraction, that a plain `<img src>` and an unrelated `data-file` don't
cross-contaminate each other's results, and — the one behaviour worth
naming explicitly — that a file matched by both `[sound:...]` and a
replay-button attribute appears exactly once in `extract_audio`'s output.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
- [Media](/architecture/media)
