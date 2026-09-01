# `src/ui/mod.rs` + `draw()` (`src/ui/draw.rs`)

The whole crate's terminal-rendering entry point: one function that looks at `App::screen` and hands the frame to whichever screen-drawing function owns that variant.

## Public surface

| Signature | Purpose |
|---|---|
| `pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>)` | dispatch a frame to `draw_picker`/`draw_review`/`draw_done`/`draw_error` by `Screen` variant |

`src/ui/mod.rs` itself declares no items beyond the module wiring:

```rust
pub mod draw;
pub use draw::draw;
```

Everything else `draw.rs` defines — `image_area_and_body`, `card_block`, `status_line`, `draw_picker`, `draw_review`, `draw_done`, `draw_error`, and the rest — is private (`fn`, not `pub fn`); they exist only to be called from within `draw()`'s call tree, and are covered on the sibling pages below.

## Internal walkthrough

`mod.rs` is two lines: it declares `draw` as a submodule and re-exports its one public function, so callers write `tanki::ui::draw` rather than `tanki::ui::draw::draw`. There is no other logic in the directory's root — everything lives in `draw.rs`.

`draw()` is the run loop's per-frame call (see [Run loop](/walkthrough/run)): it reads `frame.area()` for the whole terminal's `Rect`, then matches `&app.screen` and forwards to exactly one of four private functions, threading the theme and area through:

```rust
pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    match &app.screen {
        Screen::Picker { .. } => draw_picker(frame, app, area),
        Screen::Review { .. } => draw_review(frame, app, area),
        Screen::Done {
            reviewed,
            elapsed,
            grades,
        } => draw_done(frame, *reviewed, elapsed, grades, app.theme(), area),
        Screen::Error { message } => draw_error(frame, message, app.theme(), area),
    }
}
```

There is no shared frame-level chrome (no persistent header/footer outside a screen) — each screen owns its entire area and lays out its own rows. `draw_picker` and `draw_review` take `app` itself (they read several fields: `app.image`, `app.reviewed`, `app.session_total`, `app.scroll`, `app.theme()`), while `draw_done` and `draw_error` only need the fields already destructured out of the `Screen::Done`/`Screen::Error` variant plus the theme — they never need `App` itself, which is why the match arms pass fields instead of `app` for those two cases. `draw_review` additionally takes `app: &mut App<C>` rather than `&App<C>`: it calls `app.image.as_mut()` to hand the mutable `StatefulProtocol` to ratatui's stateful image widget, which needs to mutate its internal cache across frames.

## Key excerpt(s)

The dispatcher above is the entire non-trivial content of this page; everything else is single-line module wiring.

## Callers / callees

`draw()` is called once per frame from the render loop in [Run loop](/walkthrough/run) (inside `terminal.draw(|f| ui::draw(f, &mut app))` or equivalent). It calls into [Picker screen](/walkthrough/ui/picker), [Review screen](/walkthrough/ui/review), and [Done & error screens](/walkthrough/ui/done-and-error), all of which build on [Layout helpers](/walkthrough/ui/layout-helpers). Its only input beyond the frame is [`App::screen` and the rest of the app state](/walkthrough/app/state).

## Tests

`draw.rs`'s `#[cfg(test)]` module builds a full `App` and calls `draw()` directly (via a `TestBackend` terminal) for most of its tests, so the dispatcher itself is exercised by every test on the four sibling pages rather than having a test of its own — there is no test that pins the `match` arms in isolation from a screen's content.

## See also

- [Architecture overview](/architecture/overview)
- [Event loop](/architecture/event-loop)
- [Rendering pipeline](/architecture/rendering-pipeline)
