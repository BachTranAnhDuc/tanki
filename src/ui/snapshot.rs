// TEMPORARY scaffolding for docs/superpowers/plans/2026-09-02-module-split.md.
// Dumps every cell of every screen at four terminal sizes so the module split
// can be proven byte-identical. Deleted in Task 7.
use crate::app::fake::{
    app_with, app_with_decks, deck, enter_type_front, press, some_card, some_type_card,
    FakeClient,
};
use crate::app::{App, Screen};
use crate::config::Action;
use crate::ui::draw::draw;
use crate::ui::testsupport::{app_with_image, buffer_row};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::fmt::Write as _;

/// 80x24 is the stock terminal, 80x19 is one row below `COMPACT_ROWS` so the
/// compact layout is covered, and the two narrow sizes exercise every
/// stand-down rule the rows have.
const SIZES: [(u16, u16); 4] = [(80, 24), (80, 19), (40, 24), (17, 12)];

/// One row's styles, run-length encoded as `<count>x[fg=… bg=… mod=…]` per
/// run. In tanki the colour and emphasis *are* the rendering -- the
/// question/answer state words, the three queue-count colours, the four grade
/// colours, the dim chrome -- and `buffer_row` only sees symbols, so a lost or
/// swapped `Style` would diff clean without this. Run-length encoding keeps
/// the file readable and points a diff at a cell range.
fn style_row(t: &Terminal<TestBackend>, y: u16) -> String {
    let buffer = t.backend().buffer();
    let w = buffer.area.width as usize;
    let y = y as usize;
    let mut runs: Vec<(usize, String)> = Vec::new();
    for cell in &buffer.content()[y * w..(y + 1) * w] {
        // `Cell::style()` reports fg/bg as `Option`s that are always `Some`;
        // `add_modifier` is the emphasis set a theme-threading bug would drop.
        let s = cell.style();
        let key = format!("fg={:?} bg={:?} mod={:?}", s.fg, s.bg, s.add_modifier);
        match runs.last_mut() {
            Some((n, prev)) if *prev == key => *n += 1,
            _ => runs.push((1, key)),
        }
    }
    let mut row = String::new();
    for (i, (n, key)) in runs.iter().enumerate() {
        if i > 0 {
            row.push(' ');
        }
        write!(row, "{n}x[{key}]").unwrap();
    }
    row
}

fn dump(out: &mut String, name: &str, mut a: App<FakeClient>) {
    for (w, h) in SIZES {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        // The review status rows read the clock at draw time
        // (`draw.rs`: `let elapsed = app.elapsed();`), so resetting `started`
        // immediately before each draw pins them at 0:00 instead of racing a
        // second boundary between runs. It does NOT reach `Screen::Done`,
        // which bakes its clock into a `String` when the session ends, long
        // before `dump` is entered; that one is pinned at its call site.
        a.started = std::time::Instant::now();
        t.draw(|f| draw(f, &mut a)).unwrap();
        writeln!(out, "=== {name} {w}x{h} ===").unwrap();
        for y in 0..h {
            writeln!(out, "|{}|", buffer_row(&t, y)).unwrap();
        }
        writeln!(out, "--- styles {name} {w}x{h} ---").unwrap();
        for y in 0..h {
            writeln!(out, "|{}|", style_row(&t, y)).unwrap();
        }
    }
}

#[test]
#[ignore = "snapshot harness; run explicitly during the module split"]
fn dump_screens() {
    let mut out = String::new();

    dump(&mut out, "picker", app_with(vec![some_card(1)]));

    let mut nested = app_with_decks(
        vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)],
        vec![some_card(1)],
    );
    nested.handle(Action::ScrollDown).unwrap();
    nested.handle(Action::Expand).unwrap();
    dump(&mut out, "picker-nested", nested);

    let mut front = app_with(vec![some_card(1)]);
    front.handle(Action::ScrollDown).unwrap();
    front.handle(Action::Reveal).unwrap();
    dump(&mut out, "review-front", front);

    let mut back = app_with(vec![some_card(1)]);
    back.handle(Action::ScrollDown).unwrap();
    back.handle(Action::Reveal).unwrap();
    back.handle(Action::Reveal).unwrap();
    dump(&mut out, "review-back", back);

    dump(&mut out, "review-image", app_with_image());

    dump(
        &mut out,
        "type-front",
        enter_type_front(vec![some_type_card(1)]),
    );

    let mut type_back = enter_type_front(vec![some_type_card(1)]);
    for c in "algoritm".chars() {
        type_back.type_key(press(c)).unwrap();
    }
    type_back
        .type_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
        .unwrap();
    dump(&mut out, "type-back", type_back);

    let mut done = app_with(vec![some_card(1), None]);
    done.handle(Action::ScrollDown).unwrap();
    done.handle(Action::Reveal).unwrap();
    done.handle(Action::Reveal).unwrap();
    done.handle(Action::Grade(3)).unwrap();
    // `Screen::Done` carries `elapsed` as a `String` baked by `done_screen()`
    // the moment the session ended -- inside the grade call above, before
    // `dump` is ever entered -- so the reset in `dump` cannot reach it, and
    // `average_secs` derives the `avg Ns / card` figure from that same
    // string. Left alone, a run that crossed a second inside the window
    // between `start()` and the grade would read `0:01 · avg 1s`, and the
    // later tasks would diff it as a rendering change. Re-pin it through the
    // production formatter rather than a literal, so a change to the clock
    // format still shows up here.
    done.started = std::time::Instant::now();
    let pinned = done.elapsed();
    if let Screen::Done { elapsed, .. } = &mut done.screen {
        *elapsed = pinned;
    }
    dump(&mut out, "done", done);

    let mut error = app_with(vec![some_card(1)]);
    error.screen = Screen::Error {
        message: "Anki did not answer".into(),
    };
    dump(&mut out, "error", error);

    // Appended last so the nine sections above keep their byte offsets.
    // `draw_review` renders the card body at `.scroll((app.scroll, 0))`, and
    // every state above leaves `scroll == 0` -- `ScrollDown` is only ever
    // issued on the picker, where it moves the selection. No render test
    // reads it either, so an extraction that dropped that call or threaded a
    // literal `0` would leave both the suite and this reference green.
    let mut scrolled = app_with(vec![some_card(1)]);
    scrolled.handle(Action::ScrollDown).unwrap();
    scrolled.handle(Action::Reveal).unwrap();
    scrolled.handle(Action::Reveal).unwrap();
    scrolled.scroll = 1;
    dump(&mut out, "review-back-scrolled", scrolled);

    let path = std::env::var("TANKI_SNAPSHOT")
        .unwrap_or_else(|_| "/home/ducbach/code/tanki/.worktrees/module-split/.superpowers/sdd/2026-09-02-module-split/screens-fallback.txt".to_string());
    std::fs::write(&path, out).unwrap();
    eprintln!("wrote {path}");
}
