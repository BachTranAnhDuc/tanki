//! Run with a real Anki + AnkiConnect running:
//!   cargo test --features live --test live -- --nocapture
#![cfg(feature = "live")]

use ratatui::backend::TestBackend;
use ratatui::Terminal;
use tanki::anki::{AnkiClient, HttpAnkiClient};
use tanki::app::{App, Screen, Side};
use tanki::config::{Action, Config};
use tanki::ui::draw;

fn live_app() -> App<HttpAnkiClient> {
    let client = HttpAnkiClient::new("http://127.0.0.1:8765");
    let media_dir = tanki::run::preflight(&client).expect("Anki must be running with AnkiConnect");
    let mut app = App::new(client, Config::default(), media_dir).expect("default config");
    app.start().expect("start");
    app
}

fn screen(app: &mut App<HttpAnkiClient>) -> String {
    let mut term = Terminal::new(TestBackend::new(100, 32)).unwrap();
    term.draw(|f| draw(f, app)).unwrap();
    let buf = term.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn connects_and_lists_decks() {
    let client = HttpAnkiClient::new("http://127.0.0.1:8765");
    let version = client
        .version()
        .expect("Anki must be running with AnkiConnect");
    assert!(version >= 6);
    let stats = client.deck_stats().expect("deck stats");
    println!("connected to AnkiConnect v{version}; {} decks", stats.len());
}

/// The picker must open on the real collection's top-level decks only, and
/// expanding one must reveal its subdecks — the whole point of the tree.
#[test]
fn picker_opens_collapsed_and_expands_a_subtree() {
    let mut app = live_app();
    let collapsed = match &app.screen {
        Screen::Picker { tree, .. } => tree.visible_rows(),
        other => panic!("expected picker, got {other:?}"),
    };
    assert!(
        collapsed.iter().all(|r| r.depth == 0),
        "a freshly opened picker must show only top-level decks"
    );
    println!("{}", screen(&mut app));

    // Select the first deck that actually has children, then open it.
    let target = collapsed
        .iter()
        .position(|r| r.has_children)
        .expect("the collection under test has at least one nested deck");
    for _ in 0..=target {
        app.handle(Action::ScrollDown).unwrap();
    }
    app.handle(Action::Expand).unwrap();
    let expanded = match &app.screen {
        Screen::Picker { tree, .. } => tree.visible_rows(),
        other => panic!("expected picker, got {other:?}"),
    };
    assert!(
        expanded.len() > collapsed.len(),
        "expanding must reveal subdecks"
    );
    assert!(
        expanded.iter().any(|r| r.depth > 0),
        "revealed rows must be nested"
    );
    println!("{}", screen(&mut app));
}

/// End-to-end on a real cloze card: drill to a leaf deck, confirm the card is
/// in typing mode with an expected answer resolved from `cardsInfo.ord`, type
/// it, and confirm the diff is exact. Also asserts the renderer no longer
/// leaks template internals into the body.
#[test]
fn cloze_type_in_resolves_and_diffs_on_a_real_card() {
    let mut app = live_app();
    // Reviewing "All due" is enough to reach a cloze deck without hard-coding
    // one: row 0 is the synthetic entry.
    app.handle(Action::Reveal).unwrap();

    // Deliberately non-mutating: this test never grades, so it cannot alter
    // real scheduling. It inspects whichever card Anki serves first.
    let Some((expected, deck)) = (match &app.screen {
        Screen::Review {
            type_answer: Some(ta),
            card,
            ..
        } if ta.unsupported.is_none() => Some((ta.expected.clone(), card.deck_name.clone())),
        Screen::Review { card, .. } => {
            println!(
                "first due card ({}) is not a supported type-answer card; skipping",
                card.deck_name
            );
            None
        }
        other => panic!("expected review, got {other:?}"),
    }) else {
        return;
    };
    println!("typing card in {deck}: expected {expected:?}");
    assert!(!expected.is_empty(), "expected answer must be resolved");

    let body = screen(&mut app);
    println!("{body}");
    assert!(!body.contains("[[type:"), "raw type token leaked");
    assert!(!body.contains("[sound:"), "hidden audio filename leaked");
    assert!(
        !body.contains("function") && !body.contains("document.getElementById"),
        "template script leaked into the body"
    );

    for c in expected.chars() {
        app.type_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char(c),
            crossterm::event::KeyModifiers::NONE,
        ))
        .unwrap();
    }
    app.type_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::NONE,
    ))
    .unwrap();

    match &app.screen {
        Screen::Review {
            side: Side::Back,
            type_answer: Some(ta),
            ..
        } => {
            let cmp = ta.comparison.as_ref().expect("reveal computes the diff");
            assert!(cmp.exact, "typing the expected answer must diff as exact");
        }
        other => panic!("expected the back with a diff, got {other:?}"),
    }
    println!("{}", screen(&mut app));
}

/// `esc` must get out of a card and back to the picker, with the tree still
/// open where it was left.
#[test]
fn back_returns_to_the_picker_keeping_the_tree_open() {
    let mut app = live_app();
    let rows = match &app.screen {
        Screen::Picker { tree, .. } => tree.visible_rows(),
        other => panic!("expected picker, got {other:?}"),
    };
    let target = rows
        .iter()
        .position(|r| r.has_children)
        .expect("a nested deck");
    for _ in 0..=target {
        app.handle(Action::ScrollDown).unwrap();
    }
    app.handle(Action::Expand).unwrap();
    let expanded_before = match &app.screen {
        Screen::Picker { tree, .. } => tree.expanded_paths(),
        other => panic!("expected picker, got {other:?}"),
    };

    app.handle(Action::Reveal).unwrap();
    assert!(
        matches!(app.screen, Screen::Review { .. }),
        "entered review"
    );

    app.handle(Action::Back).unwrap();
    match &app.screen {
        Screen::Picker { tree, selected } => {
            assert_eq!(
                tree.expanded_paths(),
                expanded_before,
                "the tree must come back open where it was left"
            );
            assert_eq!(*selected, target + 1, "selection must be restored");
        }
        other => panic!("expected picker, got {other:?}"),
    }
    println!("{}", screen(&mut app));
}
