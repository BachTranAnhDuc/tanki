# src/render/media_refs.rs

Finds every image filename referenced by a card's raw HTML, by regex rather
than DOM traversal — a deliberate second pass separate from
[HTML rendering](/walkthrough/render/html)'s `scraper`-based walk, run before
that walk strips or hides the elements those filenames live in.

## Public surface

| Item | Purpose |
|---|---|
| `pub fn extract_images(html: &str) -> Vec<String>` | every `<img src="...">` filename, in document order |

## Internal walkthrough

`extract_images` is one regex, ``<img[^>]*\ssrc\s*=\s*["']([^"']+)["']``,
applied with `captures_iter` and collected straight into a `Vec<String>` —
no dedup, no filtering, because a card legitimately showing the same image
twice should report it twice (callers that care about uniqueness, like the
review screen, only ever look at the first entry).

Audio has no counterpart here. Anki plays it, so tanki never needs a sound's
filename — see [Media](/architecture/media).

## Callers / callees

Called from [HTML rendering](/walkthrough/render/html)'s `render_side`,
before it parses the same HTML with `scraper`, so the result lands on
`RenderedSide::images` regardless of what the DOM walk later strips or hides.
The filenames are resolved into pictures by [Images](/architecture/media)
(`src/media/`) once the review UI has a card on screen.

## Tests

The `#[cfg(test)]` module pins `<img src>` extraction with both quote styles.

## See also

- [Rendering pipeline](/architecture/rendering-pipeline)
- [Media](/architecture/media)
