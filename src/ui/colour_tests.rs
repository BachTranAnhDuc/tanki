//! What the theme does to a drawn screen: the whole app over an Omarchy state
//! directory, read back from the colours of the cells it drew.

use crate::anki::{CurrentCard, FieldValue};
use crate::app::fake::{app_on_omarchy, press, some_card, FakeClient};
use crate::app::{App, Screen};
use crate::config::Action;
use crate::render::omarchy::fixture::Current;
use crate::ui::draw::draw;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::buffer::{Buffer, Cell};
use ratatui::style::Color;
use ratatui::Terminal;

type Rgb = (u8, u8, u8);

/// One Omarchy theme, with the two colours the terminal itself supplies:
/// tanki leaves its own background alone, so a cell without a colour is drawn
/// in these.
struct Fixture {
    name: &'static str,
    palette: &'static str,
    background: Rgb,
    foreground: Rgb,
}

/// Dark, and nearly every colour in it misses 4.5:1 on its own background.
const MIASMA: Fixture = Fixture {
    name: "miasma",
    palette: include_str!("../render/testdata/miasma.toml"),
    background: (0x22, 0x22, 0x22),
    foreground: (0xc2, 0xc2, 0xb0),
};

/// Light, and every colour in it misses 4.5:1.
const LATTE: Fixture = Fixture {
    name: "catppuccin-latte",
    palette: include_str!("../render/testdata/catppuccin-latte.toml"),
    background: (0xef, 0xf1, 0xf5),
    foreground: (0x4c, 0x4f, 0x69),
};

const KANAGAWA: Fixture = Fixture {
    name: "kanagawa",
    palette: include_str!("../render/palettes/kanagawa.toml"),
    background: (0x1f, 0x1f, 0x28),
    foreground: (0xdc, 0xd7, 0xba),
};

/// Every colour in it but `muted` is readable as it is, so it is drawn as is.
const CATPPUCCIN: Fixture = Fixture {
    name: "catppuccin",
    palette: include_str!("../render/palettes/catppuccin.toml"),
    background: (0x1e, 0x1e, 0x2e),
    foreground: (0xcd, 0xd6, 0xf4),
};

/// What Omarchy generates for a theme older than `colors.toml`, from its
/// Alacritty config (Dracula's here): the colours are numbered, not named, and
/// a selection the theme never set is its foreground.
const NUMBERED: Fixture = Fixture {
    name: "dracula",
    palette: r##"
accent = "#bd93f9"
selection = "#f8f8f2"
background = "#282a36"
foreground = "#f8f8f2"
color0 = "#282a36"
color1 = "#ff5555"
color2 = "#50fa7b"
color3 = "#f1fa8c"
color4 = "#bd93f9"
color5 = "#ff79c6"
color6 = "#8be9fd"
color7 = "#f8f8f2"
color8 = "#6272a4"
color9 = "#ff6e6e"
color10 = "#69ff94"
color11 = "#ffffa5"
color12 = "#d6acff"
color13 = "#ff92df"
color14 = "#a4ffff"
color15 = "#ffffff"
"##,
    background: (0x28, 0x2a, 0x36),
    foreground: (0xf8, 0xf8, 0xf2),
};

/// A card using every piece of card text the renderer colours.
fn rich_card() -> CurrentCard {
    let front = r#"<div class="meta-row"><span class="chip chip--pos">phr-v</span>
        <span class="chip chip--register">informal</span><span class="chip chip--ref">2.2</span></div>
        <p>happy to <span class="cloze">[...]</span> my <code>image</code>, <a href="x">more</a></p>
        <a class=hint href="">Definition</a><div class=hint style="display: none">show people</div>
        [[type:Answer]]"#;
    let back = r#"<p>happy to <span class="cloze">show off</span> my image</p><hr>
        <div class="section-label">Note</div><div class="term-label">See</div>
        <p><span class="typeGood">sho</span><span class="typeBad">e</span><span class="typeMissed">w</span></p>
        <div class="audio-row"></div>
        <pre><code>// a comment
const a = 42;
function f(x) { return "text" + x; }</code></pre>"#;
    let answer = FieldValue {
        value: "show off".into(),
        order: 0,
    };
    CurrentCard {
        question: front.into(),
        answer: back.into(),
        deck_name: "Word Skills::2.2 - Plans".into(),
        fields: [("Answer".to_string(), answer)].into(),
        ..some_card(1).unwrap()
    }
}

fn type_text(app: &mut App<FakeClient>, text: &str) {
    for c in text.chars() {
        app.type_key(press(c)).unwrap();
    }
}

fn enter(app: &mut App<FakeClient>) {
    app.type_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
        .unwrap();
}

/// An app under `fixture`, on the front of the rich card.
fn on_the_front(fixture: &Fixture, truecolor: bool) -> (Current, App<FakeClient>) {
    let omarchy = Current::with_palette(fixture.name, fixture.palette);
    let mut app = app_on_omarchy(&omarchy, truecolor, vec![Some(rich_card())]);
    app.handle(Action::Reveal).unwrap(); // All due -> the card
    (omarchy, app)
}

fn drawn(app: &mut App<FakeClient>, width: u16, height: u16) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, app)).unwrap();
    term.backend().buffer().clone()
}

/// Every screen, each in the roomy and the compact layout.
fn every_screen(fixture: &Fixture, truecolor: bool) -> Vec<(String, Buffer)> {
    let omarchy = Current::with_palette(fixture.name, fixture.palette);
    let picker = |selected: usize| {
        let mut app = app_on_omarchy(&omarchy, truecolor, vec![]);
        for _ in 0..selected {
            app.handle(Action::ScrollDown).unwrap();
        }
        app
    };
    let (_dir, mut front) = on_the_front(fixture, truecolor);
    type_text(&mut front, "sho");
    let (_dir, mut back) = on_the_front(fixture, truecolor);
    type_text(&mut back, "shew of"); // some right, some wrong, some missed
    enter(&mut back);
    let mut done = picker(0);
    done.reviewed = 12;
    done.screen = Screen::Done {
        reviewed: 12,
        elapsed: "3:20".into(),
        grades: [3, 3, 3, 3],
    };
    let mut error = picker(0);
    error.screen = Screen::Error {
        message: "Anki did not answer".into(),
    };
    let mut apps = [
        ("picker", picker(0)),
        ("picker, second row", picker(1)),
        ("front", front),
        ("back", back),
        ("done", done),
        ("error", error),
    ];
    let mut out = Vec::new();
    for (name, app) in &mut apps {
        for height in [44, 18] {
            let label = format!("{} / {name} / {height} rows", fixture.name);
            out.push((label, drawn(app, 88, height)));
        }
    }
    out
}

/// What the xterm-256 index `i` looks like: the 6x6x6 cube, then the greys.
fn xterm(i: u8) -> Rgb {
    if i >= 232 {
        let grey = 8 + 10 * (i - 232);
        return (grey, grey, grey);
    }
    let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
    let i = i - 16;
    (level(i / 36), level(i / 6 % 6), level(i % 6))
}

/// The colour `text` is drawn in, where it first appears on the screen.
fn ink_of(buffer: &Buffer, text: &str) -> Color {
    let width = buffer.area.width as usize;
    for row in buffer.content().chunks(width) {
        // Every glyph these screens draw is one cell wide, so a character
        // index is a column.
        let line: String = row.iter().map(|c| c.symbol()).collect();
        if let Some(at) = line.find(text) {
            return row[line[..at].chars().count()].fg;
        }
    }
    panic!("{text:?} is not on the screen");
}

/// The back of the rich card.
fn on_the_back(fixture: &Fixture, truecolor: bool) -> (Current, App<FakeClient>) {
    let (omarchy, mut app) = on_the_front(fixture, truecolor);
    enter(&mut app);
    (omarchy, app)
}

fn seen(color: Color, terminal: Rgb) -> Rgb {
    match color {
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Indexed(i) => xterm(i),
        Color::Reset => terminal,
        other => panic!("{other:?} is not one of the theme's colours"),
    }
}

/// WCAG contrast ratio.
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let luminance = |(r, g, b): Rgb| {
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Lines, rails and bars, which are shapes to see rather than words to read.
fn is_shape(cell: &Cell) -> bool {
    cell.symbol()
        .chars()
        .all(|c| matches!(c, '\u{2500}'..='\u{259f}' | '\u{25b0}' | '\u{25b1}'))
}

/// Every cell on every screen that is too faint against what is behind it.
fn too_faint(fixture: &Fixture, truecolor: bool) -> Vec<String> {
    let mut faint = std::collections::BTreeSet::new();
    for (screen, buffer) in every_screen(fixture, truecolor) {
        for cell in buffer.content() {
            if cell.symbol().trim().is_empty() {
                continue;
            }
            let ink = seen(cell.fg, fixture.foreground);
            let behind = seen(cell.bg, fixture.background);
            let ratio = contrast(ink, behind);
            let needed = if is_shape(cell) { 3.0 } else { 4.5 };
            if ratio < needed {
                faint.insert(format!(
                    "{screen}: {ink:02x?} on {behind:02x?} is {ratio:.2}:1, under {needed}"
                ));
            }
        }
    }
    faint.into_iter().collect()
}

#[test]
fn a_theme_tanki_was_never_told_about_colours_the_screen() {
    let omarchy = Current::with_palette(MIASMA.name, MIASMA.palette);
    let mut app = app_on_omarchy(&omarchy, true, vec![]);
    // Row 1 is `All due`, the selected row: miasma's `selection`.
    assert_eq!(
        drawn(&mut app, 80, 14)[(30, 1)].bg,
        Color::Rgb(0x38, 0x38, 0x38)
    );
}

#[test]
fn a_theme_whose_colours_are_numbered_is_used_too() {
    let (_omarchy, mut app) = on_the_back(&NUMBERED, true);
    let screen = drawn(&mut app, 88, 44);
    for (word, color) in [
        ("Hard", Color::Rgb(0xf1, 0xfa, 0x8c)),     // yellow: color3
        ("Good", Color::Rgb(0x50, 0xfa, 0x7b)),     // green: color2
        ("Easy", Color::Rgb(0xbd, 0x93, 0xf9)),     // blue: color4
        ("show off", Color::Rgb(0xff, 0xff, 0xa5)), // bright yellow: color11
    ] {
        assert_eq!(ink_of(&screen, word), color, "{word}");
    }
    let faint = too_faint(&NUMBERED, true);
    assert!(faint.is_empty(), "too faint:\n{}", faint.join("\n"));
}

#[test]
fn everything_drawn_is_readable_on_dark_faint_and_light_themes() {
    for fixture in [KANAGAWA, MIASMA, LATTE] {
        let faint = too_faint(&fixture, true);
        assert!(
            faint.is_empty(),
            "{} too faint:\n{}",
            faint.len(),
            faint.join("\n")
        );
    }
}

#[test]
fn everything_drawn_is_readable_in_256_colours() {
    for fixture in [KANAGAWA, MIASMA, LATTE] {
        for (screen, buffer) in every_screen(&fixture, false) {
            for cell in buffer.content() {
                for color in [cell.fg, cell.bg] {
                    assert!(
                        matches!(color, Color::Reset | Color::Indexed(_)),
                        "{screen}: {color:?} on a 256-colour terminal"
                    );
                }
            }
        }
        let faint = too_faint(&fixture, false);
        assert!(
            faint.is_empty(),
            "{} too faint:\n{}",
            faint.len(),
            faint.join("\n")
        );
    }
}

#[test]
fn no_theme_paints_the_terminals_own_background() {
    for fixture in [CATPPUCCIN, KANAGAWA, MIASMA, LATTE] {
        for (screen, buffer) in every_screen(&fixture, true) {
            // The far corner, where no screen puts anything.
            let corner = &buffer[(buffer.area.width - 1, buffer.area.height - 1)];
            assert_eq!(corner.bg, Color::Reset, "{screen}");
        }
    }
}

/// HSL hue, in degrees.
fn hue((r, g, b): Rgb) -> f64 {
    let [r, g, b] = [r, g, b].map(f64::from);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let sector = if max == r {
        (g - b) / (max - min)
    } else if max == g {
        2.0 + (b - r) / (max - min)
    } else {
        4.0 + (r - g) / (max - min)
    };
    (sector * 60.0).rem_euclid(360.0)
}

#[test]
fn a_corrected_colour_keeps_its_hue() {
    // The grade words on the back: `red`, `yellow`, `green` and `blue`, all
    // too faint as these two themes have them.
    let miasma = [
        ("Again", (0x68, 0x57, 0x42)),
        ("Hard", (0xb3, 0x6d, 0x43)),
        ("Good", (0x5f, 0x87, 0x5f)),
        ("Easy", (0x78, 0x82, 0x4b)),
    ];
    let latte = [
        ("Again", (0xd2, 0x0f, 0x39)),
        ("Hard", (0xdf, 0x8e, 0x1d)),
        ("Good", (0x40, 0xa0, 0x2b)),
        ("Easy", (0x1e, 0x66, 0xf5)),
    ];
    for (fixture, grades) in [(MIASMA, miasma), (LATTE, latte)] {
        let (_omarchy, mut app) = on_the_back(&fixture, true);
        let screen = drawn(&mut app, 88, 44);
        for (word, original) in grades {
            let ink = seen(ink_of(&screen, word), fixture.foreground);
            assert_ne!(ink, original, "{} {word} was not corrected", fixture.name);
            let turned = (hue(ink) - hue(original)).abs();
            let turned = turned.min(360.0 - turned);
            assert!(
                turned < 10.0,
                "{} {word}: {original:02x?} became {ink:02x?}, {turned:.0} degrees away",
                fixture.name
            );
        }
    }
}

#[test]
fn code_blocks_are_drawn_in_the_themes_colours() {
    let (_omarchy, mut app) = on_the_back(&CATPPUCCIN, true);
    let screen = drawn(&mut app, 88, 44);
    for (code, color) in [
        ("const a", Color::Rgb(0xf5, 0xc2, 0xe7)), // keyword: magenta
        ("f(x)", Color::Rgb(0x89, 0xb4, 0xfa)),    // function: blue
        ("42;", Color::Rgb(0xf9, 0xe2, 0xaf)),     // number: yellow
        ("text\" + x", Color::Rgb(0xa6, 0xe3, 0xa1)), // string: green
    ] {
        assert_eq!(ink_of(&screen, code), color, "{code}");
    }
    // Comments recede like the rest of the quiet text.
    assert_eq!(ink_of(&screen, "a comment"), app.theme().dim.fg.unwrap());
}

/// Switches Omarchy to `fixture` the way `omarchy-theme-set` does, and gives
/// the app the poll that the event loop makes before every frame.
fn switch(omarchy: &Current, app: &mut App<FakeClient>, fixture: &Fixture) {
    omarchy.set_palette(fixture.palette);
    omarchy.set_generation(fixture.name);
    omarchy.select(fixture.name);
    assert!(app.refresh_theme().unwrap(), "the switch went unnoticed");
}

#[test]
fn switching_theme_recolours_the_card_on_screen_and_keeps_your_place() {
    // Half way through typing an answer, hint open, scrolled down a row.
    let (omarchy, mut app) = on_the_front(&KANAGAWA, true);
    type_text(&mut app, "sho");
    app.type_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))
        .unwrap();
    app.scroll = 1;
    switch(&omarchy, &mut app, &CATPPUCCIN);
    // Too short for the whole card, or there would be nowhere to scroll to.
    let front = drawn(&mut app, 88, 6);
    assert_eq!(ink_of(&front, "[...]"), Color::Rgb(0xf9, 0xe2, 0xaf));
    ink_of(&front, "sho\u{258c}");
    ink_of(&front, "show people");
    assert_eq!(app.scroll, 1);

    // The same card again on the back, where the answer has been checked.
    enter(&mut app);
    app.scroll = 2;
    switch(&omarchy, &mut app, &MIASMA);
    let back = drawn(&mut app, 88, 12);
    assert_eq!(app.scroll, 2);
    let (_fresh_dir, mut fresh) = on_the_front(&MIASMA, true);
    type_text(&mut fresh, "sho");
    enter(&mut fresh);
    fresh.scroll = 2;
    assert_eq!(
        back,
        drawn(&mut fresh, 88, 12),
        "not what a card opened under the new theme looks like"
    );
}
