# `src/ui/mod.rs` + `draw()` (`src/ui/draw.rs`)

The whole crate's terminal-rendering entry point: `mod.rs` wires the `ui` directory together, and `draw.rs` holds one function that paints the light theme's canvas, looks at `App::screen` and hands the frame to whichever screen module owns that variant, then snaps any leftover RGB colours on a 256-colour terminal. Between them they are under 40 lines of non-test code; every row of every screen lives in a sibling module.

## Public surface

| Signature | Purpose |
|---|---|
| `pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>)` | dispatch a frame to `draw_picker`/`draw_review`/`draw_done`/`draw_error` by `Screen` variant |

`src/ui/mod.rs` declares no items beyond the module wiring, and is the whole file:

```rust
//! Terminal rendering.
pub mod draw;

mod chrome;
mod done;
mod error;
mod picker;
mod review;
mod text;

#[cfg(test)]
mod testsupport;

pub use draw::draw;
```

`draw` is the only `pub mod`, because `tests/live.rs` imports `tanki::ui::draw`. Every other module is a plain private `mod`, so `ui` exposes exactly one function to the rest of the crate.

Inside that boundary the rule is `pub(super)`, not `pub`: the four screen entry points (`draw_picker`, `draw_review`, `draw_done`, `draw_error`) and the shared primitives (`column`, `centred_block`, `label`/`label_fit`, `paint`, `panel`, `split_row`, `chip`, `queue_chips`, `framed` and `hint_line` in `chrome.rs`; `cell_width`, `cut_to_cells`, `clamp_spans` and `progress_cells` in `text.rs`) are `pub(super) fn`, which makes them visible throughout `ui` — including `ui::review`'s own children, since visibility extends to descendants — and visible nowhere outside it. Anything used only within its own file, such as `done.rs`'s `grade_bar_line` or `picker.rs`'s `count_cols`, stays a plain private `fn`. The sibling pages below cover them file by file.

## Internal walkthrough

`mod.rs` declares the six screen and helper modules plus the test-only `testsupport`, and re-exports `draw`'s one public function so callers write `tanki::ui::draw` rather than `tanki::ui::draw::draw`. It contains no logic.

`draw.rs` is 29 lines before its test module: seven `use` statements and the dispatcher. It is the run loop's per-frame call (see [Run loop](/walkthrough/run)): it reads `frame.area()` for the whole terminal's `Rect`; if the theme has a `canvas` (only `paper`, the light theme, does) it first renders an empty `Block` styled with it over the whole area, so every cell no screen draws over is paper and ink rather than the terminal's own colours — the dark themes have no canvas and leave the terminal's background alone. It then matches `&app.screen` and forwards to exactly one of the four screen modules, threading the theme and area through, and finally runs `Theme::quantise` over the finished buffer (see [Theme](/walkthrough/render/theme)) — the one choke point for colours the palette does not own, such as highlighted code, `#rrggbb` overrides and half-block images, which it snaps to the 256-colour cube when the terminal did not advertise truecolor:

```rust
pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    // A light theme paints the whole screen first, so every cell it does not
    // draw over is paper and ink rather than the terminal's own colours.
    if let Some(canvas) = app.theme().canvas {
        frame.render_widget(ratatui::widgets::Block::default().style(canvas), area);
    }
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
    // One choke point for colours the palette does not own (highlighted
    // code, `#rrggbb` overrides, half-block images).
    app.theme().quantise(frame.buffer_mut());
}
```

There is no shared frame-level chrome (no persistent header/footer outside a screen) — each screen owns its entire area and lays out its own rows, and `draw.rs` itself holds no layout code at all. `draw_picker` (`picker.rs`) and `draw_review` (`review/mod.rs`) take `app` itself (they read several fields: `app.image`, `app.reviewed`, `app.session_total`, `app.scroll`, `app.theme()`), while `draw_done` (`done.rs`) and `draw_error` (`error.rs`) only need the fields already destructured out of the `Screen::Done`/`Screen::Error` variant plus the theme — they never need `App` itself, which is why the match arms pass fields instead of `app` for those two cases. `draw_review` additionally takes `app: &mut App<C>` rather than `&App<C>`: it calls `app.image.as_mut()` to hand the mutable `StatefulProtocol` to ratatui's stateful image widget, which needs to mutate its internal cache across frames.

## Key excerpt(s)

The dispatcher above is the entire non-trivial content of this page; everything else is single-line module wiring.

## Callers / callees

`draw()` is called once per frame from the render loop in [Run loop](/walkthrough/run) (inside `terminal.draw(|f| ui::draw(f, &mut app))` or equivalent). It calls into [Picker screen](/walkthrough/ui/picker), [Review screen](/walkthrough/ui/review), and [Done & error screens](/walkthrough/ui/done-and-error), all of which build on [Layout helpers](/walkthrough/ui/layout-helpers). Its only input beyond the frame is [`App::screen` and the rest of the app state](/walkthrough/app/state).

## Tests

`draw.rs`'s own test module has two tests. `the_light_theme_paints_every_cell_and_the_dark_ones_leave_the_terminal_alone` draws the picker at 100×30 under each theme and reads the far corner, a cell no screen draws into: under `paper` its background is the canvas colour, under `catppuccin` and `tokyo-night` it is still `Color::Reset`. `no_screen_panics_on_any_small_terminal` builds the picker, a front, a back, a type-in front, a done and an error screen and draws each at every width and height from 1 to 16 plus the sizes where a layout switches mode (49/50/51 wide for the pills, 21/22 tall for compact) and a roomy one, because the layout code is a stack of `width - n` and `height - n` sums that must degrade rather than underflow. Beyond that, every screen module's `#[cfg(test)]` tests build a full `App` and call `draw()` (via a `TestBackend` terminal), so the dispatcher is exercised by every test on the four sibling pages rather than having a test that pins the `match` arms in isolation from a screen's content. The buffer readers those tests share — `buffer_text`, `buffer_row` — and the image-pane fixtures live in `src/ui/testsupport.rs`, a `#[cfg(test)] mod` of `ui` that carries no attribute of its own.

## See also

- [Architecture overview](/architecture/overview)
- [Event loop](/architecture/event-loop)
- [Rendering pipeline](/architecture/rendering-pipeline)
