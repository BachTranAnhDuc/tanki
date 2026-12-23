# Media

`src/media/` resolves the filenames `render::media_refs` extracts from
card HTML into something drawable, against Anki's media directory. It
is the only module that reads files off disk during a review — a job
that has nothing to do with the state machine, which is why it lives
behind one narrow module instead of inside `app`.

**Audio is not here.** tanki asks Anki to replay it, through
`AnkiClient::gui_play_audio`, and never touches the files. Anki is on
the same side of the same card (`reveal` calls `guiShowAnswer`) and its
own autoplay may already be playing the clip, so a second player would
sound on top of it. Whether a card plays by itself is therefore Anki's
deck option, not a tanki setting.

```mermaid
flowchart TD
    fn["load_image(media_dir, filename)"] --> exists{file exists?}
    exists -->|no| err[Error::Media]
    exists -->|yes| svg{".svg"?}
    svg -->|yes| rasterize["rasterize_svg via resvg/usvg<br/>scale = (1024 / long side).max(1.0)"]
    svg -->|no| decode["image crate decode"]
    rasterize --> img[DynamicImage]
    decode --> img
```

## Boundary

Inbound: `App` in `src/app/state/` is the only caller, through the one
re-export in `src/media/mod.rs`, `load_image`, from `enter_front` and
`reveal` in `state/review.rs`.
The filenames it passes in come from `extract_images` in
`src/render/media_refs.rs`, but `render` never calls `media`: `app` carries the list from one to the other. The
directory they resolve against is `App::media_dir`, which
`run::preflight` got from `AnkiClient::media_dir` (the
`getMediaDirPath` action) before the terminal was even set up — see
[Anki client](/architecture/anki-client).

Outbound: the filesystem (`std::fs`, `image::ImageReader`), and `usvg` /
`resvg` / `tiny_skia` for vector art.

Negative dependencies: `media` holds no `App`, no `Screen`, and no
`AnkiClient`, and makes no HTTP call. It does not know what a card is
— it is handed a directory and a filename. What it hands back is a
plain `image::DynamicImage`; the terminal-protocol conversion happens
in `app`, and the `StatefulProtocol` that results is owned by `App` and
drops with it (see
[Ownership](/architecture/overview#ownership)).

## Types across the boundary

| Type | Direction | Defined in | Note |
|---|---|---|---|
| `pub fn load_image(media_dir: &Path, filename: &str) -> Result<DynamicImage>` | `app` → `media` | `src/media/images.rs` | one file per call; picks rasterize-vs-decode from the extension, case-insensitively |
| `image::DynamicImage` | `media` → `app` | `image` crate | plain pixels: `media` builds no terminal protocol and needs no `Picker` |
| `Error::Media(String)` | `media` → `app` | `src/error.rs` | every image failure funnels into this one variant |
| `const SVG_TARGET_LONG_SIDE: f32 = 1024.0` | internal | `src/media/images.rs` | private, but observable: the pane label reports the raster it produced |
| `ratatui_image::picker::Picker` | `run` → `app` → `ui` | `ratatui-image` | detected once in `run::run`, stored as `App::picker` |
| `ratatui_image::protocol::StatefulProtocol` | `app` → `ui` | `ratatui-image` | built by `picker.new_resize_protocol(img)` in `app`, held as `App::image`, mutated at draw time |
| `ratatui_image::Resize`, `ratatui_image::FilterType` | `ui` → `ratatui-image` | `ratatui-image` | chosen per frame in `src/ui/review/mod.rs`; `media` never sees either |

## Invariants

- **`.svg` is rasterized, not decoded — and not at its declared
  `width`/`height`.** `rasterize_svg` scales the intrinsic size so the
  long side reaches `SVG_TARGET_LONG_SIDE` (1024 px). Vector art
  carries no resolution of its own, so something has to pick one, and
  the declaration is the wrong pick: `ratatui_image::Resize::Fit`
  never *enlarges* an image — it skips the resize entirely when the
  image already fits — so Anki's 200×200 rubik diagrams would land as
  a ~16×8-cell stamp in a pane several times that size.
- **The scale is clamped at `.max(1.0)`.** An SVG that already
  declares more pixels than the target keeps its own resolution.
  Pre-shrinking here would throw away detail the pane might have room
  for, and this function does not know the pane size — downscaling is
  the resize step's job, which does.
- **Rasterizing above the largest pane a review screen can offer keeps
  every later resize a downscale**, the direction that stays sharp:
  1024 covers a 240-column terminal at 13×27 px cells. The downscale
  is then asked for explicitly with `FilterType::Lanczos3` in
  `src/ui/review/mod.rs`, because `StatefulImage::new()` defaults to
  `Resize::Fit(None)` and `None` means nearest-neighbour, which
  smears a diagram's thin strokes.
- **`shared_fontdb` is a process-lifetime `OnceLock<Arc<Database>>`.**
  `load_system_fonts` walks the whole font directory tree, and
  `load_image` runs on the review hot path (`enter_front`/`reveal`),
  not once at startup — so the database is built lazily on the first
  SVG and cloned by `Arc` for every rasterization after it. A per-call
  `Database::new()` would pay full font enumeration on every card.
- **`App::image` and `App::image_label` move together.** Both are
  cleared before every load attempt and both are set only on success;
  a label without an image would render a claim about a picture that
  is not there. See [App state](/architecture/app-state).
- **`image_width_percent` is clamped to `10..=60`** in
  `image_area_and_body` (`src/ui/review/layout.rs`), not at config load:
  config is a text file, and below 10 % a framed picture does not fit
  while above 60 % the card text is what gets squeezed. On a terminal
  with no graphics protocol the picture is drawn as half-blocks, whose
  "pixels" are cells — there a wider pane buys a blockier picture, not
  more detail, which is why the default share is a modest 30.

## Failure modes

| Failure | Raised as | Handled where | User sees |
|---|---|---|---|
| media file not present under `media_dir` | `Error::Media("missing media file: {filename}")` — an up-front `path.exists()` check, so no confusing decoder error | **swallowed**: both callsites are `if let Ok(img) = crate::media::load_image(…)` in `enter_front` / `reveal` | no image pane, no message; the card text takes the full width |
| raster file unreadable or undecodable | `Error::Media(e.to_string())` from `ImageReader::open` / `.decode()` | same swallow | same |
| `.svg` that `usvg` cannot parse | `Error::Media("svg parse: {e}")` | same swallow | same |
| SVG with a zero-sized or unrepresentable raster | `Error::Media("zero-sized svg")`, or `Error::Media("pixmap to image")` if the pixmap will not reinterpret as `RgbaImage` | same swallow | same |
| `std::fs::read` fails inside `rasterize_svg` | `Error::Io` via `?` | same swallow | same |
| no graphics protocol in the terminal | not a failure | `Picker::from_query_stdio` returns a half-blocks picker | the pane renders in half-blocks and the label says so |

Both swallow sites are deliberate and both are total: no image failure
can reach `Screen::Error`, so `Error::Media`
exists mainly for `load_image`'s own tests and for any future caller
that wants to surface it. Contrast the funnel every other module's
errors go through — [Error funnel](/architecture/overview#error-funnel).

## Cost & blocking

`load_image` decodes or rasterizes synchronously between the keypress
and the frame it causes, on the review hot path, so a large PNG or a
text-heavy SVG delays that frame — tanki has one thread and no
prefetch, see
[Blocking model](/architecture/overview#blocking-model).

Once per process: the font database (`shared_fontdb`). Once per card
side: the file read, the decode or rasterization, the `DynamicImage`
allocation, and the `StatefulProtocol` that wraps it — the previous
side's protocol is dropped first, so at most one image is resident.

Cached and keyed on the pane: `StatefulProtocol` keeps its encoded
output and re-encodes only when the requested `Size` differs from its
`last_encoding_area` (or the source image changed). A steady-state
redraw therefore costs nothing extra even though `event_loop` repaints
unconditionally; a terminal resize, or a layout change that moves the
pane's width, pays one full Lanczos3 downscale plus one
retransmission.

## Where to change it

- **Support another raster format** — nothing, if the `image` crate
  decodes it: the non-SVG branch of `load_image` is format-agnostic.
  A format `image` does not handle needs a third branch beside the
  `is_svg` check in [media/images.rs](/walkthrough/media/images),
  returning `DynamicImage` like the others.
- **Change the raster target** — `SVG_TARGET_LONG_SIDE` and its two
  tests in [media/images.rs](/walkthrough/media/images); the
  arithmetic that picked 1024 is in the constant's doc comment and
  depends on the pane clamp in `ui::review::layout`, documented under
  [UI layout helpers](/walkthrough/ui/layout-helpers).
- **Change the pane geometry** — `image_area_and_body`'s `10..=60`
  clamp in `src/ui/review/layout.rs`
  ([UI layout helpers](/walkthrough/ui/layout-helpers)) and
  `Config::image_width_percent` in [config.rs](/walkthrough/config).
- **Change the resize filter** — the
  `Resize::Fit(Some(FilterType::Lanczos3))` expression in
  [Review screen](/walkthrough/ui/review).
- **Change the pane label** — `image_pane_label` in
  `src/app/state/review.rs`
  ([Review actions](/walkthrough/app/review-actions)), which formats
  `picker.protocol_type()` plus the decoded pixel size.
- **Change what replay does** — the `Action::Replay` arm of
  `handle_review` in [Review actions](/walkthrough/app/review-actions),
  which calls `gui_play_audio` on the
  [Anki client](/architecture/anki-client).

## Files in this module

Per-file detail: [media/images.rs](/walkthrough/media/images).
