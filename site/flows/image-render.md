# Flow: image render

From a card side whose HTML carries an `<img src=…>` to pixels inside
the review screen's image pane — one pass of decode, protocol
conversion and pane-fitting resize, ending with `App::image` holding a
`StatefulProtocol` that the next `draw` renders.

## Preconditions

- `Picker::from_query_stdio().ok()` ran in `run::run` and produced
  `Some`, and the result was assigned to `App::picker`. The query
  writes to stdout and reads a reply from stdin, so it happens
  *before* raw mode and the alternate screen — see
  [Startup](/flows/startup). A terminal with no graphics support is
  not a failure here: the call still returns `Ok`, with a picker whose
  `protocol_type()` is `Halfblocks`. `None` means the query failed
  outright, and then no image pane is ever built.
- `App::media_dir` is known — `run::preflight` fetched it via
  `AnkiClient::media_dir` (`getMediaDirPath`) before the TUI started.
- A card is on screen (`Screen::Review`), and the side being entered
  has at least one `<img>` in its HTML.

## Sequence

```mermaid
flowchart TD
    side["enter_front (front) / reveal (back)"] --> rs["render_side -> extract_images(html)"]
    rs --> clear["image = None<br/>image_label = None"]
    clear --> first{"picker Some<br/>and images.first() Some?"}
    first -->|no| nopane["no pane; card text takes full width"]
    first -->|yes| load["media#58;#58;load_image(media_dir, file)"]
    load --> svg{".svg"?}
    svg -->|yes| ras["rasterize_svg: long side -> 1024<br/>scale clamped at 1.0"]
    svg -->|no| dec["image crate decode at the file's own size"]
    ras --> dyn["DynamicImage"]
    dec --> dyn
    load -->|Err| swallow["if let Ok discards it<br/>pane stays empty"]
    dyn --> label["image_pane_label(picker, &img)"]
    label --> proto["picker.new_resize_protocol(img)"]
    proto --> state["App#58;#58;image + App#58;#58;image_label"]
    state --> split["image_area_and_body(card_area, width_percent)"]
    split --> widget["StatefulImage::new()<br/>.resize(Resize::Fit(Some(FilterType::Lanczos3)))"]
    widget --> term["terminal: half-blocks, sixel, kitty or iTerm2"]
```

## Step by step

| Step | Trigger | AnkiConnect call | App mutation | Drawn |
|---|---|---|---|---|
| 1 | a card side is entered: `enter_front` for the front, `reveal` for the back (`src/app/state/review.rs`) | `guiCurrentCard` already delivered the card, `answer` HTML included; `reveal` sends `guiShowAnswer` first and re-uses that same card | — | previous frame still |
| 2 | `render_side` runs `extract_images` on the raw HTML (`src/render/media_refs.rs`) before any DOM parsing | — | `RenderedSide::images: Vec<String>` — every `src` in document order; the `<img>` elements themselves are dropped from the rendered text | nothing yet |
| 3 | the side is rendered, so the old pane can go | — | `image = None`, `image_label = None`, cleared unconditionally and before anything can fail | the previous side's pane is gone from the next frame |
| 4 | the guard `if let (Some(picker), Some(file)) = (self.picker.as_mut(), front.images.first())` — `back.images.first()` in `reveal` | — | none; both halves must be `Some` | no pane at all if either is `None` |
| 5 | `media::load_image(&self.media_dir, file)` (`src/media/images.rs`) | — | none — `media` keeps no state | blocks this frame: `.svg` is rasterized with the long side scaled up to `SVG_TARGET_LONG_SIDE` = 1024 px (a 20×10 declaration becomes 1024×512; a 2000×1000 one stays 2000×1000, because the scale is clamped at 1.0), anything else is decoded at the file's own pixel size |
| 6 | `image_pane_label(picker, &img)` (`src/app/state/review.rs`) | — | builds the label string from `picker.protocol_type()` (`Debug`-formatted and lowercased, since `ProtocolType` has no `Display`) and `img.width()`/`img.height()` — `"kitty · 480×320"` | this is the *decoded* size, measured before any pane fitting: for an SVG it is what the rasterizer produced, not the `width`/`height` in the file |
| 7 | `picker.new_resize_protocol(img)` | — | `image = Some(StatefulProtocol)`, `image_label = Some(label)` — the label is computed one line earlier so the two are assigned together | — |
| 8 | the next `draw` (`src/ui/draw.rs`) dispatches to `draw_review` (`src/ui/review/mod.rs`), which sees `app.image.is_some()` | — | none; `ui` only reads `App` | `column_cap` widens the centred review column past `COLUMN_MAX` so the picture's share comes on top of the reading width; then `image_area_and_body(r.card, app.image_width_percent())` from `src/ui/review/layout.rs` splits the card row horizontally, the image taking its configured share clamped to `10..=60` |
| 9 | `framed(…)` builds the pane's block | — | none | thin rounded `theme.rule` border — the only framed thing on the review screen — with `IMAGE` as the left title, the protocol/size label as the right title — dropped if both cannot share the edge |
| 10 | `render_stateful_widget` with `StatefulImage::new().resize(Resize::Fit(Some(FilterType::Lanczos3)))` | — | the protocol re-encodes when the requested size differs from its `last_encoding_area`; otherwise it replays the cached encoding | the 1024-px raster downscaled into the pane's inner area with Lanczos3 rather than the crate's nearest-neighbour default, transmitted using the detected protocol |

## Error branches

| Step | Failure | Lands |
|---|---|---|
| 5 | the filename is not under `media_dir` | `Error::Media("missing media file: …")` — **swallowed** by `if let Ok(img)`, review continues with no pane and no message |
| 5 | the file will not open or will not decode | `Error::Media(e.to_string())` from `ImageReader::open`/`.decode()` — swallowed, review continues |
| 5 | `usvg::Tree::from_data` rejects the SVG | `Error::Media("svg parse: …")` — swallowed, review continues |
| 5 | zero-sized SVG, or the pixmap will not reinterpret as `RgbaImage` | `Error::Media("zero-sized svg")` / `Error::Media("pixmap to image")` — swallowed, review continues |
| 5 | `std::fs::read` fails inside `rasterize_svg` | `Error::Io` via `?` — swallowed at the same place, review continues |
| 4 | `App::picker` is `None`, because `from_query_stdio` returned an error that `.ok()` discarded at startup | no pane for the whole session; the card text simply gets the full width |
| — | the terminal has no graphics protocol | **not an error**: `from_query_stdio` returns a picker with `ProtocolType::Halfblocks`, the pane draws in half-block cells, and the label reads `halfblocks · …` |
| 8 | the configured pane share is absurd (`0`, `95`) | clamped to `10`/`60` by `image_area_and_body`; no error, and the card keeps a usable text column |
| 9 | the pane is too narrow for both titles | `framed` drops the label and keeps the `IMAGE` word; the picture still renders into whatever cells remain |

## Edge cases

- **More than one `<img>` on a side.** `extract_images` collects every
  `src`, but only `images.first()` is loaded — a side with three
  pictures shows the first one and never touches the other two files.
  The pane holds one image by construction.
- **An image that only the answer introduces.** `reveal` repeats the
  whole flow against `card.answer`, clearing `image`/`image_label`
  first, so the pane is rebuilt per side. Anki's answer HTML normally
  re-embeds the question, which is why a front picture usually stays
  put across the reveal: it is still the first `<img>` in the answer
  HTML. An `<img>` the answer template adds *after* that one is only
  drawn if no earlier `<img>` exists in the answer's HTML.
- **Terminal resize mid-card.** `App::image` keeps the source
  `DynamicImage`, so nothing is re-read from disk; the new pane size
  no longer matches the protocol's `last_encoding_area`, so the next
  frame pays one Lanczos3 downscale and one retransmission. Every
  other redraw replays the cached encoding — and there are many, since
  the loop repaints unconditionally, see
  [Blocking model](/architecture/overview#blocking-model).
- **A terminal under 22 rows.** `COMPACT_ROWS = 22` puts the review
  screen in compact mode, which drops the *card's* tinted panel and
  merges the header and progress rows — but the image pane keeps its
  own frame and label, because it is a pane of its own rather than
  card chrome. See [Review screen](/walkthrough/ui/review).
- **Half-blocks.** Under the half-block fallback a "pixel" is a
  terminal cell, so widening `image_width_percent` buys a blockier
  picture, not a more detailed one — see
  [Configuration](/guide/configuration).
- **A multiplexer that does not forward the graphics protocol.**
  `ratatui-image` detects tmux from the environment and takes its
  best guess at the outer terminal's protocol, but a multiplexer that
  swallows the escape sequences leaves a framed, labelled pane whose
  pixels never arrive. tanki cannot tell the difference — nothing
  reads the terminal back — so the fix is configuration or running
  outside the multiplexer, see
  [Configuration](/guide/configuration).

## Source anchors

In call order:

- `Picker::from_query_stdio`, then `app.picker = picker`, in
  `src/run.rs`
- `enter_front` and `reveal` in `src/app/state/review.rs` — the two
  entries to this flow
- `extract_images` in `src/render/media_refs.rs`, called from
  `render_side` in `src/render/html.rs`
- `load_image`, `rasterize_svg`, `shared_fontdb` and
  `SVG_TARGET_LONG_SIDE` in `src/media/images.rs`
- `image_pane_label` in `src/app/state/review.rs`
- `draw_review` in `src/ui/review/mod.rs`; `column_cap`,
  `image_area_and_body` and `COMPACT_ROWS` in
  `src/ui/review/layout.rs`; `framed` in `src/ui/chrome.rs`

Module-level context: [Media](/architecture/media) for what crosses
the `media` boundary, [Rendering pipeline](/architecture/rendering-pipeline)
for where `extract_images` sits in the HTML pass.
