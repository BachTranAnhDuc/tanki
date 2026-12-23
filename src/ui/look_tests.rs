//! What each screen looks like: the whole app over the fake Anki client, read
//! back row by row as it was drawn.

use crate::anki::{CurrentCard, DeckStat, FieldValue};
use crate::app::fake::{app_with, picker_app, press, some_card, FakeClient};
use crate::app::{App, Screen};
use crate::config::Action;
use crate::ui::draw::draw;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::Terminal;
use std::time::{Duration, Instant};

/// Draws the app, always 3:20 into its session: set here and not once per app,
/// so that a slow test never sees the clock tick.
fn drawn(app: &mut App<FakeClient>, width: u16, height: u16) -> Buffer {
    app.started = Instant::now() - Duration::from_secs(200);
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, app)).unwrap();
    term.backend().buffer().clone()
}

/// The screen as text, a row to a line, without the blanks that end a row.
fn screen(app: &mut App<FakeClient>, width: u16, height: u16) -> String {
    drawn(app, width, height)
        .content()
        .chunks(width as usize)
        .map(|row| {
            let row: String = row.iter().map(|c| c.symbol()).collect();
            row.trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Compares whole screens, showing both when they differ. Blank rows at the
/// end do not count.
#[track_caller]
fn assert_screen(got: &str, want: &str) {
    let (got, want) = (got.trim_end(), want.trim_start_matches('\n').trim_end());
    assert!(got == want, "drew:\n{got}\n\nwanted:\n{want}\n");
}

/// A card the way the Cloze Vocab template writes one, cut down to one piece
/// of each kind.
fn vocab_card() -> CurrentCard {
    let sentence = |blank: &str| {
        format!(
            r#"<div class="meta-row"><span class="chip chip--pos">phr-v</span></div>
            <div class="cloze-text">I'm going away on holiday next week, happy to {blank} my new image!</div>"#
        )
    };
    let front = sentence(r#"<span class="cloze" data-cloze="show&#x20;off">[...]</span>"#);
    let back = sentence(r#"<span class="cloze">show off</span>"#);
    let text = FieldValue {
        value: "I'm going away on holiday next week, happy to {{c1::show off}} my new image!"
            .into(),
        order: 0,
    };
    CurrentCard {
        question: format!(
            r#"{front}<div class="prompt-row"><span class="prompt-mark">&rsaquo;</span>
            <div class="input-wrap">[[type:cloze:Text]]</div></div>"#
        ),
        answer: format!(
            r#"{back}<div class="user-answer">[[type:cloze:Text]]</div><hr class="divider" />
            <div class="definition">show people something that you are proud of</div>"#
        ),
        deck_name:
            "Phrasal Verbs and Idioms::02 - BODY, HEALTH AND MIND::2.2 - A Healthy Eating Plan"
                .into(),
        next_reviews: ["<1m", "6m", "10m", "4d"].map(String::from).to_vec(),
        fields: [("Text".to_string(), text)].into(),
        model_name: "Cloze Vocab".into(),
        ..some_card(1).unwrap()
    }
}

/// [`vocab_card`] from a template that asks for no typed answer.
fn plain_vocab_card() -> CurrentCard {
    let mut card = vocab_card();
    card.question = card.question.replace("[[type:cloze:Text]]", "");
    card.answer = card.answer.replace("[[type:cloze:Text]]", "");
    card
}

/// The front of `card`, 12 cards into a session of 35.
fn reviewing(card: CurrentCard) -> App<FakeClient> {
    let mut app = app_with(vec![Some(card)]);
    app.handle(Action::Reveal).unwrap(); // All due -> the card
    (app.reviewed, app.session_total) = (12, 35);
    (app.queue_new, app.queue_learn, app.queue_review) = (29, 6, 0);
    app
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

/// Presses a key the way the terminal reports it.
fn key(app: &mut App<FakeClient>, code: KeyCode, modifiers: KeyModifiers) {
    app.on_key(KeyEvent::new(code, modifiers)).unwrap();
}

fn plain_key(app: &mut App<FakeClient>, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

fn ctrl(app: &mut App<FakeClient>, letter: char) {
    key(app, KeyCode::Char(letter), KeyModifiers::CONTROL);
}

#[test]
fn the_back_is_one_outlined_card_over_a_row_of_grades() {
    let mut app = reviewing(plain_vocab_card());
    app.handle(Action::Reveal).unwrap();
    assert_screen(
        &screen(&mut app, 76, 16),
        "
 … › 2.2 - A Healthy Eating Plan                        new 29  lrn 6  due 0

┌─ Answer ─────────────────────────────────────────────────── Cloze Vocab ─┐
│  phr-v                                                                   │
│  I'm going away on holiday next week, happy to show off my new image!    │
│  ──────────────────────────────────────────────────────────────────────  │
│  show people something that you are proud of                             │
│                                                                          │
│                                                                          │
│                                                                          │
│                                                                          │
└─ 12/35 ━━━━━━━━━━━━━━━━━━━━─────────────────────────────────────── 3:20 ─┘

    1 Again <1m         2 Hard 6m         3 Good 10m          4 Easy 4d

 r  replay   u  undo   s  suspend   esc  decks   q  quit",
    );
}

fn stat(name: &str, new: u32, learn: u32, review: u32) -> DeckStat {
    DeckStat {
        deck_id: 0,
        name: name.into(),
        new_count: new,
        learn_count: learn,
        review_count: review,
    }
}

/// The picker with `Coding Interview Patterns` selected and opened.
fn picking() -> App<FakeClient> {
    let mut app = picker_app(vec![
        stat("48 Laws of Power", 16, 2, 0),
        stat("48 Laws of Power::Law 1", 16, 2, 0),
        stat("Coding Interview Patterns", 29, 6, 0),
        stat("Coding Interview Patterns::00 - Interview Skills", 11, 0, 0),
        stat("Coding Interview Patterns::01 - Two Pointers", 18, 6, 0),
        stat("Spanish", 7, 4, 2),
    ]);
    app.handle(Action::ScrollDown).unwrap();
    app.handle(Action::ScrollDown).unwrap();
    app.handle(Action::Expand).unwrap();
    app
}

#[test]
fn the_deck_list_is_an_outline_only_as_tall_as_the_decks() {
    assert_screen(
        &screen(&mut picking(), 76, 20),
        "
┌─ Decks ──────────────────────────────────────────────── new   lrn   due ─┐
│  All due                                                 52    12     2  │
│                                                                          │
│  ▸ 48 Laws of Power                                      16     2     ·  │
│  ▾ Coding Interview Patterns                             29     6     ·  │
│      00 - Interview Skills                               11     ·     ·  │
│      01 - Two Pointers                                   18     6     ·  │
│    Spanish                                                7     4     2  │
└─ 5 decks ────────────────────────────────────────────────────────────────┘

 j/k  move   space  review   l/h  open/close   q  quit
",
    );
}

#[test]
fn the_selected_deck_is_bold_on_the_themes_selection_colour() {
    let mut app = picking();
    let buffer = drawn(&mut app, 76, 20);
    let selection = app.theme().selected.bg.unwrap();
    for y in 1..=7 {
        // Edge to edge inside the outline, on that row and no other.
        for x in 1..75 {
            let expected = if y == 4 { selection } else { Color::Reset };
            assert_eq!(buffer[(x, y)].bg, expected, "cell {x},{y}");
        }
        let name = &buffer[(5, y)];
        assert_eq!(name.modifier.contains(Modifier::BOLD), y == 4, "row {y}");
    }
}

#[test]
fn a_list_taller_than_the_screen_scrolls_inside_its_outline() {
    let decks: Vec<DeckStat> = (1..=30)
        .map(|n| stat(&format!("Deck {n:02}"), n, 0, 0))
        .collect();
    let mut app = picker_app(decks);
    for _ in 0..30 {
        app.handle(Action::ScrollDown).unwrap();
    }
    assert_screen(
        &screen(&mut app, 40, 8),
        "
┌─ Decks ──────────── new   lrn   due ─┐
│    Deck 27           27     ·     ·  │
│    Deck 28           28     ·     ·  │
│    Deck 29           29     ·     ·  │
│    Deck 30           30     ·     ·  │
└─ 30 decks ───────────────────────────┘

 j/k  move   space  review",
    );
}

#[test]
fn the_summary_is_one_box_with_a_bar_for_each_grade() {
    let mut app = app_with(vec![]);
    app.screen = Screen::Done {
        reviewed: 40,
        elapsed: "6:12".into(),
        grades: [4, 6, 24, 6],
    };
    assert_screen(
        &screen(&mut app, 60, 10),
        "
┌─ Session complete ───────────────────────────────────────┐
│  40 cards      6:12      9s per card                     │
│                                                          │
│  Again  ━━──────────────────────────    4   10 %         │
│  Hard   ━━━━────────────────────────    6   15 %         │
│  Good   ━━━━━━━━━━━━━━━━────────────   24   60 %         │
│  Easy   ━━━━────────────────────────    6   15 %         │
└──────────────────────────────────────────────────────────┘

 esc  pick another deck   q  quit",
    );
    // One card is a card, and no cards have no average.
    app.screen = Screen::Done {
        reviewed: 1,
        elapsed: "0:07".into(),
        grades: [0, 0, 1, 0],
    };
    assert!(screen(&mut app, 60, 10).contains("│  1 card      0:07      7s per card "));
    app.screen = Screen::Done {
        reviewed: 0,
        elapsed: "0:00".into(),
        grades: [0; 4],
    };
    assert!(screen(&mut app, 60, 10).contains("│  0 cards      0:00       "));
}

#[test]
fn an_error_is_ankis_whole_message_in_a_red_box() {
    let mut app = app_with(vec![]);
    app.screen = Screen::Error {
        message: "AnkiConnect did not answer at http://127.0.0.1:8765: connection refused".into(),
    };
    assert_screen(
        &screen(&mut app, 60, 6),
        "
┌─ Error ──────────────────────────────────────────────────┐
│  AnkiConnect did not answer at http://127.0.0.1:8765:    │
│  connection refused                                      │
└──────────────────────────────────────────────────────────┘

 r  retry   q  quit",
    );
    let buffer = drawn(&mut app, 60, 6);
    for corner in [(0, 0), (59, 0), (0, 3), (59, 3)] {
        assert_eq!(buffer[corner].fg, app.theme().type_bad.fg.unwrap());
    }
    // Wrong answers are struck through; a title in the same red is not.
    assert!(!buffer[(3, 0)].modifier.contains(Modifier::CROSSED_OUT));
}

/// [`vocab_card`] on its front with `typed` in the input, then checked.
fn answered(typed: &str) -> App<FakeClient> {
    let mut app = reviewing(vocab_card());
    type_text(&mut app, typed);
    enter(&mut app);
    app
}

/// The rows of a 76-cell screen that `text` is on.
fn rows_with(screen: &str, text: &str) -> Vec<usize> {
    let rows = screen.lines().enumerate();
    rows.filter(|(_, row)| row.contains(text))
        .map(|(y, _)| y)
        .collect()
}

#[test]
fn you_type_under_the_sentence_and_the_result_takes_that_line() {
    let mut app = reviewing(vocab_card());
    type_text(&mut app, "put out");
    assert_screen(
        &screen(&mut app, 76, 16),
        "
 … › 2.2 - A Healthy Eating Plan                        new 29  lrn 6  due 0

┌─ Question ───────────────────────────────────────────────── Cloze Vocab ─┐
│  phr-v                                                                   │
│  I'm going away on holiday next week, happy to [...] my new image!       │
│  ❯ put out▌                                                              │
│                                                                          │
│                                                                          │
│                                                                          │
│                                                                          │
│                                                                          │
└─ 12/35 ━━━━━━━━━━━━━━━━━━━━─────────────────────────────────────── 3:20 ─┘

                             enter check answer

 ctrl+r  replay   ctrl+s  suspend   esc  decks   ctrl+c  quit",
    );
    enter(&mut app);
    assert_screen(
        &screen(&mut app, 76, 16),
        "
 … › 2.2 - A Healthy Eating Plan                        new 29  lrn 6  due 0

┌─ Answer ─────────────────────────────────────────────────── Cloze Vocab ─┐
│  phr-v                                                                   │
│  I'm going away on holiday next week, happy to show off my new image!    │
│  ✗ put out  →  show off                                                  │
│  ──────────────────────────────────────────────────────────────────────  │
│  show people something that you are proud of                             │
│                                                                          │
│                                                                          │
│                                                                          │
└─ 12/35 ━━━━━━━━━━━━━━━━━━━━─────────────────────────────────────── 3:20 ─┘

    1 Again <1m         2 Hard 6m         3 Good 10m          4 Easy 4d

 r  replay   u  undo   s  suspend   esc  decks   q  quit",
    );
}

#[test]
fn the_sentence_stays_on_its_row_in_every_layout() {
    for (width, height) in [(76, 16), (76, 12), (100, 40), (44, 30), (30, 15)] {
        for typed in ["", "show off", "put out"] {
            let mut app = reviewing(vocab_card());
            type_text(&mut app, typed);
            let front = screen(&mut app, width, height);
            enter(&mut app);
            let back = screen(&mut app, width, height);
            let row = rows_with(&front, "I'm going");
            assert_eq!(row.len(), 1, "{width}x{height}:\n{front}");
            assert_eq!(
                rows_with(&back, "I'm going"),
                row,
                "{width}x{height}:\n{back}"
            );
        }
    }
}

#[test]
fn a_right_answer_is_one_ticked_line() {
    let back = screen(&mut answered("show off"), 76, 16);
    assert!(back.contains("│  ✓ show off    "), "{back}");
    assert!(!back.contains('→') && !back.contains('✗'), "{back}");
}

#[test]
fn nothing_typed_shows_no_result() {
    for typed in ["", "  "] {
        let back = screen(&mut answered(typed), 76, 16);
        assert!(!back.contains(['✓', '✗', '→']), "{typed:?}:\n{back}");
        // Not a blank where it would be, either: the rule follows the sentence.
        let sentence = rows_with(&back, "I'm going")[0];
        assert!(back.lines().nth(sentence + 1).unwrap().contains("│  ───"));
    }
}

/// The modifiers and colour of each character of the row `row` is found on.
fn cells_of(buffer: &Buffer, row: &str) -> Vec<(char, Color, Modifier)> {
    let width = buffer.area.width as usize;
    for cells in buffer.content().chunks(width) {
        let text: String = cells.iter().map(|c| c.symbol()).collect();
        if let Some(at) = text.find(row) {
            let at = text[..at].chars().count();
            return cells[at..at + row.chars().count()]
                .iter()
                .map(|c| (c.symbol().chars().next().unwrap(), c.fg, c.modifier))
                .collect();
        }
    }
    panic!("{row:?} is not on the screen");
}

/// The characters of `cells` that carry `modifier`.
fn marked(cells: &[(char, Color, Modifier)], modifier: Modifier) -> String {
    let marked = cells.iter().filter(|(_, _, m)| m.contains(modifier));
    marked.map(|(c, _, _)| *c).collect()
}

#[test]
fn a_near_miss_strikes_out_what_is_wrong_and_underlines_what_is_missing() {
    let mut app = answered("shew of");
    let row = cells_of(&drawn(&mut app, 76, 16), "✗ shew of  →  show off");
    assert_eq!(marked(&row, Modifier::CROSSED_OUT), "e");
    assert_eq!(marked(&row, Modifier::UNDERLINED), "of");
}

#[test]
fn a_mostly_wrong_answer_is_struck_out_whole() {
    // `put out` and `show off` share an `o` and a space, which says nothing
    // about how close the answer was.
    let mut app = answered("put out");
    let row = cells_of(&drawn(&mut app, 76, 16), "✗ put out  →  show off");
    let theme = app.theme().clone();
    assert_eq!(marked(&row, Modifier::CROSSED_OUT), "put out");
    assert_eq!(marked(&row, Modifier::UNDERLINED), "");
    for (c, fg, _) in &row[2..9] {
        assert_eq!(Some(*fg), theme.type_bad.fg, "{c:?}");
    }
    for (c, fg, _) in &row[14..] {
        assert_eq!(Some(*fg), theme.type_good.fg, "{c:?}");
    }
}

#[test]
fn a_result_too_long_for_one_row_takes_two() {
    let mut app = answered("show my new holiday image off to the neighbours");
    assert_screen(
        &screen(&mut app, 44, 18)
            .lines()
            .skip(2)
            .take(9)
            .collect::<Vec<_>>()
            .join("\n"),
        "
┌─ Answer ─────────────────── Cloze Vocab ─┐
│  phr-v                                   │
│  I'm going away on holiday next week,    │
│  happy to show off my new image!         │
│  ✗ show my new holiday image off to the  │
│  neighbours                              │
│  → show off                              │
│  ──────────────────────────────────────  │
│  show people something that you are      │",
    );
}

#[test]
fn the_outline_says_whether_the_answer_was_right() {
    let edge = |app: &mut App<FakeClient>| {
        let buffer = drawn(app, 76, 16);
        let corners = [(0, 2), (75, 2), (0, 11), (75, 11)].map(|at| buffer[at].fg);
        assert!(corners.iter().all(|c| *c == corners[0]), "{corners:?}");
        // The word on it agrees.
        assert!(buffer[(3, 2)].modifier.contains(Modifier::BOLD));
        (corners[0], buffer[(3, 2)].fg)
    };
    let theme = app_with(vec![]).theme().clone();
    let [accent, right, wrong] =
        [theme.accent, theme.type_good, theme.wrong].map(|s| s.fg.unwrap());
    let mut front = reviewing(vocab_card());
    type_text(&mut front, "put out");
    assert_eq!(edge(&mut front).0, accent, "unchecked");
    assert_eq!(edge(&mut answered("show off")), (right, right));
    assert_eq!(edge(&mut answered("put out")), (wrong, wrong));
    assert_eq!(edge(&mut answered("")).0, accent, "nothing to check");
}

/// The back of a card that asks `question` and answers `answer`.
fn turned(question: &str, answer: &str) -> App<FakeClient> {
    let mut app = reviewing(CurrentCard {
        question: question.into(),
        answer: answer.into(),
        ..some_card(1).unwrap()
    });
    app.handle(Action::Reveal).unwrap();
    app
}

#[test]
fn a_question_the_back_repeats_is_not_shown_twice() {
    let cloze = |blank: &str| {
        format!(r#"<p>A <span class="cloze" data-cloze="fox">{blank}</span> ran.</p>"#)
    };
    let filled =
        r#"<div>The Forest &middot; p. 2</div><p>A <span class="cloze">fox</span> ran.</p>"#;
    // Blanked, blanked with a hint, and beside lines the back words otherwise.
    for front in [
        cloze("[...]"),
        cloze("[animal]"),
        format!("<div>The Forest</div>{}<p>Definition</p>", cloze("[...]")),
    ] {
        let back = screen(&mut turned(&front, filled), 76, 16);
        assert_screen(
            &back.lines().skip(3).take(3).collect::<Vec<_>>().join("\n"),
            "
│  The Forest · p. 2                                                       │
│  A fox ran.                                                              │
│                                                                          │",
        );
    }
}

#[test]
fn a_question_the_back_leaves_out_is_kept_above_the_answer() {
    for (question, answer) in [
        ("<p>[&#712;w&#596;&#720;t&#601;]</p>", "<p>water</p>"),
        (
            r#"<p>A <span class="cloze" data-cloze="fox">[...]</span> ran.</p>"#,
            "<p>fox</p>",
        ),
        (
            "<h1>Forest</h1><p>What ran?</p>",
            "<h1>Forest</h1><p>A fox.</p>",
        ),
    ] {
        let back = screen(&mut turned(question, answer), 76, 16);
        let rows: Vec<&str> = back.lines().collect();
        assert!(
            rows[4].contains("│  ───"),
            "no rule under the question:\n{back}"
        );
        assert!(
            ["[ˈwɔːtə]", "A [...] ran.", "What ran?"]
                .iter()
                .any(|q| rows[3].contains(q)),
            "{back}"
        );
    }
}

#[test]
fn typing_brings_the_input_into_view_on_a_long_card() {
    // Thirty lines of question over the input, in a card 8 rows tall.
    let lines: String = (1..=30).map(|n| format!("<p>line {n}</p>")).collect();
    let mut card = vocab_card();
    card.question = format!("{lines}[[type:cloze:Text]]<p>after</p>");
    let mut app = reviewing(card);
    // It opens at its first line.
    assert!(screen(&mut app, 76, 16).contains("│  line 1  "));
    type_text(&mut app, "sho");
    let typing = screen(&mut app, 76, 16);
    assert!(typing.contains("│  ❯ sho▌  "), "{typing}");
    assert!(typing.contains("│  line 30  "), "{typing}");
    // Scrolling away to reread the question holds until the next letter.
    for _ in 0..12 {
        app.type_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE))
            .unwrap();
    }
    let reading = screen(&mut app, 76, 16);
    assert!(
        !reading.contains('❯') && reading.contains("line 12"),
        "{reading}"
    );
    app.type_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE))
        .unwrap();
    assert!(screen(&mut app, 76, 16).contains("│  ❯ sh▌  "));
}

#[test]
fn a_long_typed_answer_wraps_and_its_end_stays_in_view() {
    let mut app = reviewing(vocab_card());
    type_text(&mut app, &"word ".repeat(90));
    type_text(&mut app, "end");
    let typing = screen(&mut app, 76, 16);
    assert!(typing.contains("end▌"), "{typing}");
}

#[test]
fn the_result_goes_last_when_the_template_has_no_place_for_it() {
    let mut card = vocab_card();
    card.answer = "<p>show off</p><p>last line</p>".into();
    let mut app = reviewing(card);
    type_text(&mut app, "show off");
    enter(&mut app);
    let back = screen(&mut app, 76, 16);
    let (last, result) = (
        rows_with(&back, "last line"),
        rows_with(&back, "✓ show off"),
    );
    assert_eq!(result, [last[0] + 1], "{back}");
}

#[test]
fn a_place_for_the_answer_inside_code_or_a_table_is_not_drawn_raw() {
    for front in [
        "<pre>x = [[type:cloze:Text]]</pre>",
        "<table><tr><td>x</td><td>[[type:cloze:Text]]</td></tr></table>",
        r#"<div class="hidden-audio">[[type:cloze:Text]]</div>"#,
    ] {
        let mut card = vocab_card();
        card.question = front.into();
        let front = screen(&mut reviewing(card), 76, 16);
        assert_eq!(rows_with(&front, "❯ ▌").len(), 1, "{front}");
        assert!(
            !front.contains("tanki-type") && !front.contains("[[type"),
            "{front}"
        );
    }
}

#[test]
fn a_card_that_cannot_be_checked_says_why_in_its_place() {
    let mut card = vocab_card();
    card.question = "<p>Spell it:</p>[[type:Nope]]<p>after</p>".into();
    let front = screen(&mut reviewing(card), 76, 16);
    assert_screen(
        &front.lines().skip(3).take(3).collect::<Vec<_>>().join("\n"),
        "
│  Spell it:                                                               │
│  type field 'Nope' not found                                             │
│  after                                                                   │",
    );
    assert!(front.contains("space show answer"), "{front}");
}

const RED: Color = Color::Rgb(255, 0, 0);

/// [`plain_vocab_card`] on its back with a red square of `side` pixels for a
/// picture, drawn in half blocks, which land in the test's buffer like any
/// other cell.
fn with_picture(side: u32) -> App<FakeClient> {
    let mut app = reviewing(plain_vocab_card());
    app.handle(Action::Reveal).unwrap();
    let picker = ratatui_image::picker::Picker::halfblocks();
    let square = image::RgbImage::from_pixel(side, side, image::Rgb([255, 0, 0]));
    app.image = Some(picker.new_resize_protocol(image::DynamicImage::ImageRgb8(square)));
    app.picker = Some(picker);
    app
}

#[test]
fn a_picture_sits_inside_the_card_on_the_right() {
    for (width, height) in [(130, 30), (90, 20), (90, 12)] {
        let mut app = with_picture(400);
        let buffer = drawn(&mut app, width, height);
        let text = screen(&mut app, width, height);
        // One outline and no words but the card's own.
        assert!(!text.contains(['╭', '╮', '╰', '╯']), "{text}");
        assert!(
            !text.to_lowercase().contains("image\n") && !text.contains("halfblocks"),
            "{text}"
        );
        assert_eq!(
            text.matches('┌').count(),
            usize::from(height >= 16),
            "{text}"
        );

        let red: Vec<(u16, u16)> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .filter(|at| buffer[*at].fg == RED || buffer[*at].bg == RED)
            .collect();
        assert!(!red.is_empty(), "no picture at {width}x{height}");
        let sentence = rows_with(&text, "I'm going")[0];
        let row = text.lines().nth(sentence).unwrap();
        let left = red.iter().map(|(x, _)| *x).min().unwrap();
        // It starts level with the text, and clear of it.
        let top = red.iter().map(|(_, y)| *y).min().unwrap();
        assert_eq!(top as usize, rows_with(&text, "phr-v")[0], "{text}");
        for (_, y) in &red {
            for x in left - 2..left {
                assert_eq!(buffer[(x, *y)].symbol(), " ", "{x},{y}:\n{text}");
            }
        }
        if height >= 16 {
            let right = red.iter().map(|(x, _)| *x).max().unwrap();
            let edge = row.chars().position(|c| c == '│').unwrap() as u16;
            let far = row
                .chars()
                .collect::<Vec<_>>()
                .iter()
                .rposition(|c| *c == '│')
                .unwrap() as u16;
            assert!(
                edge < left && right + 2 < far,
                "outside the outline:\n{text}"
            );
        }
    }
}

#[test]
fn a_short_terminal_drops_the_outline_and_keeps_the_card() {
    let mut app = answered("put out");
    assert_screen(
        &screen(&mut app, 76, 15),
        "
 Answer  … › 2.2 - A Healthy Eati  ·  Cloze Vocab  ·  12/35  ▰▰▱▱▱▱▱▱  3:20
   phr-v
   I'm going away on holiday next week, happy to show off my new image!
   ✗ put out  →  show off
   ────────────────────────────────────────────────────────────────────────
   show people something that you are proud of







 ──────────────────────────────────────────────────────────────────────────
  1 Again <1m   2 Hard 6m   3 Good 10m   4 Easy 4d     esc  decks   u  undo",
    );
    // With no outline to colour, the word says whether the answer was right.
    let word = drawn(&mut app, 76, 15)[(1, 0)].fg;
    assert_eq!(Some(word), app.theme().wrong.fg);

    let front = screen(&mut reviewing(vocab_card()), 76, 15);
    assert!(front.starts_with(" Question  "), "{front}");
    assert!(front.contains("   ❯ ▌"), "{front}");
    assert!(
        front.contains(" enter  check answer   ctrl+r  replay "),
        "{front}"
    );
}

/// The numbers on the row of `screen` that has the grades, with their words.
fn grade_row(screen: &str) -> String {
    let mut rows = screen.lines().rev();
    rows.find(|r| r.contains("1 Again") || r.trim_start().starts_with("1 "))
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[test]
fn grades_give_up_their_times_and_then_their_words_but_are_never_cut() {
    let mut app = answered("show off");
    for height in [12, 20] {
        for width in 18..=100 {
            let row = grade_row(&screen(&mut app, width, height));
            let row = row.split("esc").next().unwrap();
            let words: Vec<&str> = row.split_whitespace().collect();
            let full = "1 Again <1m 2 Hard 6m 3 Good 10m 4 Easy 4d";
            let forms = [full, "1 Again 2 Hard 3 Good 4 Easy", "1 2 3 4"];
            assert!(
                forms.iter().any(|f| f.split(' ').eq(words.iter().copied())),
                "{width}x{height}: {row:?}"
            );
            if width >= 56 {
                assert!(row.contains("10m"), "times dropped at {width}: {row:?}");
            }
        }
    }
}

#[test]
fn only_the_grades_a_card_offers_are_drawn() {
    let mut card = plain_vocab_card();
    card.buttons = vec![1, 2, 3];
    card.next_reviews.clear();
    let mut app = reviewing(card);
    app.handle(Action::Reveal).unwrap();
    for height in [12, 20] {
        let back = screen(&mut app, 76, height);
        assert!(back.contains("3 Good") && !back.contains("Easy"), "{back}");
    }
}

#[test]
fn a_title_is_whole_or_absent_at_any_width() {
    let mut apps = [answered("show off"), picking(), long_back(40)];
    for width in 1..=100 {
        for app in &mut apps {
            let screen = screen(app, width, 20);
            for (part, whole) in [
                ("Ans", "Answer"),
                ("Clo", "Cloze Vocab"),
                ("12/", "12/35"),
                ("3:", "3:20"),
                ("Dec", "Decks"),
                ("5 d", "5 decks"),
                ("↓", "↓ 28 more"),
                ("new 2", "new 29  lrn 6  due 0"),
                ("new   l", "new   lrn   due ─"),
            ] {
                assert!(
                    !screen.contains(part) || screen.contains(whole),
                    "{part:?} without {whole:?} at {width}:\n{screen}"
                );
            }
        }
    }
}

/// Everything there is to draw, for the guards that sweep sizes.
fn every_screen() -> Vec<(&'static str, App<FakeClient>)> {
    let mut plain_back = reviewing(plain_vocab_card());
    plain_back.handle(Action::Reveal).unwrap();
    let mut typing = reviewing(vocab_card());
    type_text(&mut typing, "show");
    let mut hint = reviewing(hinted(vocab_card()));
    plain_key(&mut hint, KeyCode::Tab);
    let mut sections = full_vocab_card();
    sections.answer.push_str(EXAMPLES);
    let mut sections = reviewing(sections);
    enter(&mut sections);
    let mut done = app_with(vec![]);
    done.screen = Screen::Done {
        reviewed: 40,
        elapsed: "6:12".into(),
        grades: [4, 6, 24, 6],
    };
    let mut error = app_with(vec![]);
    error.screen = Screen::Error {
        message: "AnkiConnect did not answer: connection refused".into(),
    };
    vec![
        ("picker", picking()),
        ("front", reviewing(plain_vocab_card())),
        ("back", plain_back),
        ("typing", typing),
        ("typed back", answered("put out")),
        ("hint", hint),
        ("sections", sections),
        ("long", long_back(30)),
        // Small, because these guards draw it at every size.
        ("picture", with_picture(60)),
        ("done", done),
        ("error", error),
    ]
}

/// The layout code is a stack of `width - n` and `height - n` sums; a terminal
/// smaller than any of them must degrade, not underflow.
#[test]
fn no_screen_panics_on_any_small_terminal() {
    // Every size below the largest fixed sum the layouts make, those around
    // where a layout switches mode, and a roomy one.
    let widths: Vec<u16> = (1..=36).chain([49, 50, 51, 88]).collect();
    let heights: Vec<u16> = (1..=17).chain([30]).collect();
    // Several thousand frames, so each screen gets a thread.
    std::thread::scope(|threads| {
        for (name, mut app) in every_screen() {
            let (widths, heights) = (&widths, &heights);
            threads.spawn(move || {
                for (&width, &height) in widths
                    .iter()
                    .flat_map(|w| heights.iter().map(move |h| (w, h)))
                {
                    Terminal::new(TestBackend::new(width, height))
                        .unwrap()
                        .draw(|f| draw(f, &mut app))
                        .unwrap_or_else(|e| panic!("{name} at {width}x{height}: {e}"));
                }
            });
        }
    });
}

/// What replaced the filled panels: the only tints left are the buttons, the
/// keys and the selected deck.
#[test]
fn nothing_but_buttons_keys_and_the_selected_deck_is_tinted() {
    for (name, mut app) in every_screen() {
        for height in [12, 30] {
            let buffer = drawn(&mut app, 76, height);
            let theme = app.theme();
            let [button, selected] = [theme.raised, theme.selected].map(|s| s.bg.unwrap());
            for y in 0..height {
                for x in 0..76 {
                    let cell = &buffer[(x, y)];
                    let bg = cell.bg;
                    let allowed = bg == Color::Reset
                        || (bg == button && y >= height - 3)
                        || (bg == button && matches!(name, "picker" | "done" | "error"))
                        || (bg == selected && name == "picker")
                        || (name == "picture" && (bg == RED || cell.symbol() == "▀"));
                    assert!(allowed, "{name} at {x},{y} of 76x{height}: {bg:?}");
                }
            }
            let text = screen(&mut app, 76, height);
            assert!(!text.contains('▎'), "a rail on {name}:\n{text}");
        }
    }
}

/// The keys row of a screen: the last one with anything on it.
fn keys_row(screen: &str) -> &str {
    screen.lines().rfind(|l| !l.trim().is_empty()).unwrap()
}

#[test]
fn every_key_offered_while_typing_does_what_it_says() {
    let typing = || {
        let mut app = reviewing(vocab_card());
        type_text(&mut app, "sho");
        app
    };
    assert_eq!(
        keys_row(&screen(&mut typing(), 76, 16)),
        " ctrl+r  replay   ctrl+s  suspend   esc  decks   ctrl+c  quit"
    );

    // Replaying leaves the card and the answer so far alone.
    let mut app = typing();
    ctrl(&mut app, 'r');
    assert_eq!(*app.client().replays.borrow(), 1);
    assert!(screen(&mut app, 76, 16).contains("❯ sho▌"));

    let mut app = typing();
    ctrl(&mut app, 's');
    assert_eq!(*app.client().suspended.borrow(), [1]);
    assert!(app.client().answered.borrow().is_empty());
    assert!(matches!(app.screen, Screen::Done { .. }));

    let mut app = typing();
    ctrl(&mut app, 'c');
    assert!(app.should_quit());

    let mut app = typing();
    plain_key(&mut app, KeyCode::Esc);
    assert!(matches!(app.screen, Screen::Picker { .. }));
}

#[test]
fn letters_are_typed_and_other_chords_are_not() {
    let mut app = reviewing(vocab_card());
    for letter in ['r', 's', 'q', 'u', ' ', '3'] {
        plain_key(&mut app, KeyCode::Char(letter));
    }
    key(&mut app, KeyCode::Char('R'), KeyModifiers::SHIFT);
    for letter in ['a', 'w', 'q'] {
        ctrl(&mut app, letter);
        key(&mut app, KeyCode::Char(letter), KeyModifiers::ALT);
    }
    let front = screen(&mut app, 76, 16);
    assert!(front.contains("❯ rsqu 3R▌"), "{front}");
    assert!(app.client().suspended.borrow().is_empty());
}

#[test]
fn a_front_with_nothing_to_type_offers_the_plain_keys() {
    let front = screen(&mut reviewing(plain_vocab_card()), 76, 16);
    assert_eq!(
        keys_row(&front),
        " r  replay   s  suspend   esc  decks   q  quit"
    );
}

/// `card` with a `{{hint:Definition}}` under its sentence, as Anki writes one.
fn hinted(mut card: CurrentCard) -> CurrentCard {
    let hint = r##"<div class="hint-row">
<a class=hint href="#"
onclick="this.style.display='none';
document.getElementById('hint1').style.display='block';
return false;" draggable=false>
Definition</a>
<div id="hint1" class=hint style="display: none">show <b>people</b> something</div>
</div>"##;
    let input = r#"<div class="prompt-row">"#;
    card.question = card.question.replace(input, &format!("{hint}{input}"));
    card
}

/// Rows 3 to 6 of a screen: the card's first four lines.
fn first_lines(screen: &str) -> String {
    let rows: Vec<&str> = screen.lines().skip(3).take(4).collect();
    rows.join("\n")
}

#[test]
fn tab_opens_the_hint_in_place_while_typing() {
    let mut app = reviewing(hinted(vocab_card()));
    type_text(&mut app, "sho");
    let closed = screen(&mut app, 76, 16);
    assert_screen(
        &first_lines(&closed),
        "
│  phr-v                                                                   │
│  I'm going away on holiday next week, happy to [...] my new image!       │
│  ▸ Definition                                                            │
│  ❯ sho▌                                                                  │",
    );
    assert!(
        keys_row(&closed).starts_with(" tab  hint   ctrl+r  replay "),
        "{closed}"
    );
    plain_key(&mut app, KeyCode::Tab);
    assert_screen(
        &first_lines(&screen(&mut app, 76, 16)),
        "
│  phr-v                                                                   │
│  I'm going away on holiday next week, happy to [...] my new image!       │
│  ▾ show people something                                                 │
│  ❯ sho▌                                                                  │",
    );
    plain_key(&mut app, KeyCode::Tab);
    assert_eq!(screen(&mut app, 76, 16), closed, "tab closes it again");

    // Using it is not an answer: the check and the grade are the same.
    plain_key(&mut app, KeyCode::Tab);
    type_text(&mut app, "w off");
    enter(&mut app);
    assert!(app.client().answered.borrow().is_empty());
    assert!(screen(&mut app, 76, 16).contains("✓ show off"));
    plain_key(&mut app, KeyCode::Char(' '));
    assert_eq!(*app.client().answered.borrow(), [3]);
}

#[test]
fn tab_opens_the_hint_on_a_front_with_nothing_to_type() {
    let mut app = reviewing(hinted(plain_vocab_card()));
    let closed = screen(&mut app, 76, 16);
    assert!(
        closed.contains("│  ▸ Definition  ") && !closed.contains("people"),
        "{closed}"
    );
    assert_eq!(
        keys_row(&closed),
        " tab  hint   r  replay   s  suspend   esc  decks   q  quit"
    );
    plain_key(&mut app, KeyCode::Tab);
    let open = screen(&mut app, 76, 16);
    assert!(
        open.contains("│  ▾ show people something  ") && !open.contains("Definition"),
        "{open}"
    );
    assert!(open.contains("┌─ Question "), "still the front:\n{open}");
}

#[test]
fn the_next_card_starts_with_its_hint_closed() {
    let mut app = app_with(vec![
        Some(hinted(plain_vocab_card())),
        Some(hinted(plain_vocab_card())),
    ]);
    app.handle(Action::Reveal).unwrap();
    plain_key(&mut app, KeyCode::Tab);
    for code in [' ', ' '] {
        plain_key(&mut app, KeyCode::Char(code));
    }
    let next = screen(&mut app, 76, 16);
    assert!(
        next.contains("┌─ Question ") && next.contains("▸ Definition"),
        "{next}"
    );
}

#[test]
fn a_card_without_a_hint_does_not_offer_one() {
    for card in [vocab_card(), plain_vocab_card()] {
        let mut app = reviewing(card);
        let before = screen(&mut app, 76, 16);
        assert!(!before.contains("hint"), "{before}");
        plain_key(&mut app, KeyCode::Tab);
        assert_eq!(screen(&mut app, 76, 16), before);
    }
}

#[test]
fn a_hint_on_the_back_is_already_open() {
    // `{{FrontSide}}` brings it along, and the answer is out anyway.
    let mut card = hinted(plain_vocab_card());
    card.answer = format!("{}<hr>{}", card.question, "<p>show off</p>");
    let mut app = reviewing(card);
    app.handle(Action::Reveal).unwrap();
    let back = screen(&mut app, 76, 16);
    assert!(back.contains("▾ show people something"), "{back}");
    assert!(
        !back.contains("▸") && !keys_row(&back).contains("tab"),
        "{back}"
    );
}

#[test]
fn a_hint_is_never_the_question_an_answer_is_headed_with() {
    let hint = hinted(plain_vocab_card()).question;
    let hint = &hint[hint.find(r#"<div class="hint-row">"#).unwrap()..];
    let back = screen(
        &mut turned(
            &format!("<h1>Forest</h1>{hint}"),
            "<h1>Forest</h1><p>A fox.</p>",
        ),
        76,
        16,
    );
    assert!(
        !back.contains("Definition") && !back.contains("───  │"),
        "{back}"
    );
}

/// The back of a card with `n` numbered lines, 8 of which fit at 76 by 16.
fn long_back(n: usize) -> App<FakeClient> {
    let lines: String = (1..=n).map(|n| format!("<p>line {n}</p>")).collect();
    let mut app = turned("<p>line 1</p>", &lines);
    if let Screen::Review { card, .. } = &mut app.screen {
        card.deck_name = "Spanish".into();
    }
    app
}

/// The numbers of the first and last line of [`long_back`] on screen.
fn lines_shown(screen: &str) -> (usize, usize) {
    let shown: Vec<usize> = screen
        .lines()
        .filter_map(|row| row.split("line ").nth(1)?.split(' ').next()?.parse().ok())
        .collect();
    (shown[0], shown[shown.len() - 1])
}

#[test]
fn the_outline_says_how_much_of_a_long_card_is_below() {
    let mut app = long_back(30);
    let top = screen(&mut app, 76, 16);
    assert_eq!(lines_shown(&top), (1, 8));
    assert!(
        top.contains(
            "└─ 12/35 ━━━━━━━━━━━━━━━━─────────────────────────────── ↓ 22 more ─ 3:20 ─┘"
        ),
        "{top}"
    );
    plain_key(&mut app, KeyCode::Down);
    assert!(screen(&mut app, 76, 16).contains(" ↓ 21 more "));
    // A card that fits has nothing to say.
    assert!(!screen(&mut long_back(8), 76, 16).contains('↓'));
    assert!(screen(&mut long_back(9), 76, 16).contains(" ↓ 1 more "));
}

#[test]
fn scrolling_stops_with_the_last_line_at_the_bottom() {
    let mut app = long_back(30);
    for _ in 0..100 {
        plain_key(&mut app, KeyCode::Char('j'));
    }
    let end = screen(&mut app, 76, 16);
    assert_eq!(lines_shown(&end), (23, 30));
    assert!(!end.contains('↓'), "{end}");
    // The presses past the end are not owed back.
    plain_key(&mut app, KeyCode::Char('k'));
    assert_eq!(lines_shown(&screen(&mut app, 76, 16)), (22, 29));
    // Nor is there a gap at the end of a card on a terminal that grows.
    plain_key(&mut app, KeyCode::Char('j'));
    assert_eq!(lines_shown(&screen(&mut app, 76, 28)), (11, 30));
    // Blank lines a field ends with are not more to read.
    let full = format!("<p>q</p>{}", "<p>line</p>".repeat(7));
    let mut app = turned("<p>q</p>", &format!("{full}<br><br>&nbsp;<br><p> </p>"));
    let back = screen(&mut app, 76, 16);
    assert_eq!(rows_with(&back, "│  line  ").len(), 7, "{back}");
    assert!(!back.contains('↓'), "{back}");
}

#[test]
fn a_line_that_wraps_counts_as_the_rows_it_takes() {
    let mut app = turned(
        "<p>q</p>",
        &format!("<p>q</p><p>{}end</p>", "word ".repeat(200)),
    );
    for _ in 0..100 {
        plain_key(&mut app, KeyCode::Char('j'));
    }
    let end = screen(&mut app, 76, 16);
    let last = end.lines().nth(10).unwrap();
    assert!(last.contains(" end ") && !end.contains('↓'), "{end}");
}

#[test]
fn page_keys_move_half_a_page_on_either_side() {
    let mut app = long_back(30);
    screen(&mut app, 76, 16);
    plain_key(&mut app, KeyCode::PageDown);
    assert_eq!(lines_shown(&screen(&mut app, 76, 16)), (5, 12));
    plain_key(&mut app, KeyCode::PageDown);
    assert_eq!(lines_shown(&screen(&mut app, 76, 16)), (9, 16));
    plain_key(&mut app, KeyCode::PageUp);
    assert_eq!(lines_shown(&screen(&mut app, 76, 16)), (5, 12));

    // While typing too, and there it holds until the next letter.
    let lines: String = (1..=30).map(|n| format!("<p>line {n}</p>")).collect();
    let mut card = vocab_card();
    card.question = format!("[[type:cloze:Text]]{lines}");
    let mut app = reviewing(card);
    type_text(&mut app, "sh");
    screen(&mut app, 76, 16);
    plain_key(&mut app, KeyCode::PageDown);
    assert_eq!(lines_shown(&screen(&mut app, 76, 16)), (4, 11));
    plain_key(&mut app, KeyCode::PageUp);
    assert!(screen(&mut app, 76, 16).contains("❯ sh▌"));
}

#[test]
fn space_still_grades_good_with_more_to_read() {
    let mut app = long_back(30);
    assert!(screen(&mut app, 76, 16).contains("more"));
    plain_key(&mut app, KeyCode::Char(' '));
    assert_eq!(*app.client().answered.borrow(), [3]);
}

#[test]
fn a_short_terminal_says_how_much_is_below_on_its_rule() {
    let mut app = long_back(30);
    let top = screen(&mut app, 76, 12);
    assert_eq!(lines_shown(&top), (1, 9));
    let rule = " ────────────────────────────────────────────────────────────── ↓ 21 more ─";
    assert_eq!(top.lines().nth(10).unwrap(), rule, "{top}");
}

/// The table a DSA card's examples come in.
const EXAMPLES: &str = "<table><thead><tr><th>Input</th><th>Output</th><th>Explanation</th></tr></thead>
    <tbody><tr><td><code>nums = [-5, -2, 3, 4, 6]</code><br><code>target = 7</code></td>
    <td><code>[2, 3]</code></td><td><code>nums[2] + nums[3] = 3 + 4 = 7</code></td></tr>
    <tr><td><code>nums = [1, 1, 1]</code><br><code>target = 2</code></td><td><code>[0, 1]</code></td>
    <td>other valid outputs: <code>[1, 0]</code>, <code>[0, 2]</code> and
    <code>[2, 0]</code></td></tr></tbody></table>";

/// The card's own rows of a roomy screen, without the outline or blank rows.
fn card_rows(screen: &str) -> Vec<String> {
    let rows = screen.lines().skip(3).map(str::trim_start);
    let rows = rows.take_while(|r| r.starts_with('│'));
    rows.map(|r| r[3..].trim_start_matches("  "))
        .map(|r| r.trim_end_matches('│').trim_end().to_string())
        .filter(|r| !r.is_empty())
        .collect()
}

#[test]
fn a_wide_table_wraps_inside_its_cells() {
    let mut app = turned("<p>q</p>", &format!("<p>q</p>{EXAMPLES}"));
    assert_screen(
        &card_rows(&screen(&mut app, 76, 30)).join("\n"),
        "
q
┌──────────────────────────┬────────┬────────────────────────────────┐
│ Input                    ┆ Output ┆ Explanation                    │
╞══════════════════════════╪════════╪════════════════════════════════╡
│ nums = [-5, -2, 3, 4, 6] ┆ [2, 3] ┆ nums[2] + nums[3] = 3 + 4 = 7  │
│ target = 7               ┆        ┆                                │
├╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┤
│ nums = [1, 1, 1]         ┆ [0, 1] ┆ other valid outputs: [1, 0],   │
│ target = 2               ┆        ┆ [0, 2] and [2, 0]              │
└──────────────────────────┴────────┴────────────────────────────────┘",
    );
}

#[test]
fn a_table_with_no_room_for_its_columns_becomes_lines() {
    let mut app = turned("<p>q</p>", &format!("<p>q</p>{EXAMPLES}<p>after</p>"));
    let narrow = screen(&mut app, 40, 30);
    let rows: Vec<&str> = narrow.lines().skip(3).take(14).collect();
    assert_screen(
        &rows.join("\n"),
        "
│  q                                   │
│  Input: nums = [-5, -2, 3, 4, 6]     │
│    target = 7                        │
│  Output: [2, 3]                      │
│  Explanation: nums[2] + nums[3] = 3  │
│  + 4 = 7                             │
│                                      │
│  Input: nums = [1, 1, 1]             │
│    target = 2                        │
│  Output: [0, 1]                      │
│  Explanation: other valid outputs:   │
│  [1, 0], [0, 2] and [2, 0]           │
│  after                               │
│                                      │",
    );
}

#[test]
fn a_table_never_breaks_a_row_or_a_word_at_any_width() {
    let words = "Input Output Explanation nums[2] nums[3] [-5, target other valid outputs:";
    let mut app = turned("<p>q</p>", &format!("<p>q</p>{EXAMPLES}"));
    let (mut grids, mut lists) = (0, 0);
    for width in 24..=100 {
        let screen = screen(&mut app, width, 60);
        for word in words.split(' ') {
            assert!(screen.contains(word), "{word} broken at {width}:\n{screen}");
        }
        let rows = card_rows(&screen);
        if !rows[1].starts_with('┌') {
            lists += 1;
            continue;
        }
        grids += 1;
        let across = rows[1].chars().count();
        for row in &rows[1..] {
            assert_eq!(row.chars().count(), across, "at {width}:\n{screen}");
        }
    }
    assert!(grids > 20 && lists > 10, "{grids} grids, {lists} lists");
}

#[test]
fn a_long_word_keeps_its_column_open() {
    // An even share of the width would be too little for the first column.
    let prose = "plenty of ordinary words that can wrap wherever they need to";
    let table = format!(
        "<table><tr><th>Name</th><th>One</th><th>Two</th></tr>
        <tr><td>getBoundingClientRect</td><td>{prose}</td><td>{prose}</td></tr></table>"
    );
    let mut app = turned("<p>q</p>", &format!("<p>q</p>{table}"));
    for width in 62..=88 {
        let screen = screen(&mut app, width, 40);
        assert!(
            screen.contains("│ getBoundingClientRect ┆"),
            "broken at {width}:\n{screen}"
        );
    }
}

#[test]
fn a_table_without_headers_lists_its_cells_when_narrow() {
    let table =
        "<table><tr><td>a considerable amount of text</td><td>another long passage</td></tr>
        <tr><td>second row begins here</td><td></td></tr></table>";
    let mut app = turned("<p>q</p>", &format!("<p>q</p>{table}"));
    assert_eq!(
        card_rows(&screen(&mut app, 30, 30)),
        [
            "q",
            "a considerable amount of",
            "text",
            "another long passage",
            "second row begins here",
        ]
    );
}

#[test]
fn what_follows_a_table_is_where_it_should_be() {
    // The typed answer is placed, and followed, by line; a table is one line
    // until it is drawn.
    let mut card = vocab_card();
    card.question = format!("{EXAMPLES}{EXAMPLES}[[type:cloze:Text]]<p>after</p>");
    let mut app = reviewing(card);
    type_text(&mut app, "sh");
    let typing = screen(&mut app, 76, 16);
    assert!(typing.contains("❯ sh▌"), "{typing}");
}

/// [`vocab_card`] with everything the template can put under the rule.
fn full_vocab_card() -> CurrentCard {
    let mut card = vocab_card();
    card.answer = card.answer.replace(
        r#"<div class="definition">show people something that you are proud of</div>"#,
        r#"
    <div class="headword-row">
        <span class="headword">show sth off</span>
    </div>

    <div class="definition">show people something that you are proud of</div>

    <div class="syn-row"><span class="syn-label">SYN</span> flaunt</div>

    <div class="book-section word-focus">
        <div class="section-label">Word Focus</div>
        <div class="section-body"></div>
    </div>

    <div class="book-tip">
        <div class="section-label">Note</div>
        <div class="section-body">Separable: <i>show off my image</i>.<br><br></div>
    </div>

    <div class="book-see-also">See also: show up</div>

    <!-- No whitespace inside. -->
    <div class="provenance"><span>2.2</span><span>A healthy eating plan</span><span>Phrasal Verbs and Idioms</span></div>
"#,
    );
    card
}

#[test]
fn the_back_is_set_out_in_sections_with_its_source_last() {
    let mut app = reviewing(full_vocab_card());
    type_text(&mut app, "show off");
    enter(&mut app);
    let back = screen(&mut app, 76, 30);
    let card: Vec<&str> = back.lines().skip(3).take(18).collect();
    assert_screen(
        &card.join("\n"),
        "
│  phr-v                                                                   │
│  I'm going away on holiday next week, happy to show off my new image!    │
│  ✓ show off                                                              │
│  ──────────────────────────────────────────────────────────────────────  │
│  show sth off                                                            │
│  show people something that you are proud of                             │
│  SYN flaunt                                                              │
│                                                                          │
│  WORD FOCUS                                                              │
│                                                                          │
│  NOTE                                                                    │
│  Separable: show off my image.                                           │
│                                                                          │
│  See also: show up                                                       │
│                                                                          │
│  2.2 · A healthy eating plan · Phrasal Verbs and Idioms                  │
│                                                                          │
│                                                                          │",
    );
    let buffer = drawn(&mut app, 76, 30);
    let theme = app.theme().clone();
    for (_, fg, modifier) in cells_of(&buffer, "show sth off") {
        assert_eq!(Some(fg), theme.label.fg);
        assert!(modifier.contains(Modifier::BOLD));
    }
    for (_, fg, _) in cells_of(&buffer, "2.2 · A healthy eating plan · Phrasal") {
        assert_eq!(Some(fg), theme.dim.fg);
    }
}

#[test]
fn the_first_section_follows_the_rule_directly() {
    let answer = r#"<div class="cloze-text">A fox.</div><hr class="divider" />
        <div class="book-section"><div class="section-label">Rule</div><div class="rule">One.</div></div>
        <div class="book-section"><div class="section-label">Examples</div><div class="examples">Two.</div></div>
        <div class="book-tip"></div><div class="definition">Three.</div>
        <div class="provenance"></div>"#;
    let back = screen(
        &mut turned(r#"<div class="cloze-text">A fox.</div>"#, answer),
        76,
        20,
    );
    let rows: Vec<&str> = back
        .lines()
        .skip(3)
        .take(8)
        .map(|r| r[3..].trim())
        .collect();
    let rows: Vec<&str> = rows
        .iter()
        .map(|r| r.trim_end_matches('│').trim())
        .collect();
    assert_eq!(rows[0], "A fox.");
    assert!(rows[1].starts_with("───"));
    assert_eq!(
        rows[2..],
        ["RULE", "One.", "", "EXAMPLES", "Two.", "Three."],
        "{back}"
    );
}

#[test]
fn a_title_stays_beside_its_mark() {
    let breadcrumb = |class: &str, title: &str| {
        format!(
            r#"<div class="{class}">
                <span class="breadcrumb-mark">&rsaquo;</span>
                <div class="breadcrumb-text">
                    {title}
                </div>
            </div>
            <div class="cloze-text">A fox.</div>"#
        )
    };
    let shown = |html: String| {
        let mut app = reviewing(CurrentCard {
            question: html,
            ..some_card(1).unwrap()
        });
        card_rows(&screen(&mut app, 76, 20))
    };
    let js = r#"<div class="question-text">What is hoisting?</div>
        <div class="subtitle-text">Scope</div>"#;
    assert_eq!(
        shown(breadcrumb("question-breadcrumb", js)),
        ["› What is hoisting?", "Scope", "A fox."]
    );
    // A field may bring blocks of its own.
    let dsa = r#"<div class="question-text"><div><p>Two Sum</p></div></div>"#;
    assert_eq!(
        shown(breadcrumb("question-breadcrumb", dsa)),
        ["› Two Sum", "A fox."]
    );
    assert_eq!(
        shown(breadcrumb("entry-breadcrumb", "Control and Choice")),
        ["› Control and Choice", "A fox."]
    );
    // With nothing to mark it goes, rather than marking what comes next.
    let picture = r#"<div class="question-text"><img src="x.png"></div>"#;
    assert_eq!(
        shown(breadcrumb("question-breadcrumb", picture)),
        ["A fox."]
    );
}

#[test]
fn a_card_with_audio_does_not_promise_a_key_that_types() {
    let mut card = vocab_card();
    card.question = card.question.replace(
        r#"<div class="prompt-row">"#,
        r#"<div class="audio-row"><span class="audio-link">play</span></div><div class="prompt-row">"#,
    );
    let front = screen(&mut reviewing(card), 76, 16);
    assert!(front.contains("│  ♪ audio  "), "{front}");
}

#[test]
fn an_open_hint_keeps_its_mark_whatever_its_field_is_made_of() {
    let mut card = hinted(plain_vocab_card());
    card.question = card.question.replace(
        "show <b>people</b> something",
        "<div>show people</div><div>something</div>",
    );
    let mut app = reviewing(card);
    plain_key(&mut app, KeyCode::Tab);
    let open = screen(&mut app, 76, 16);
    assert!(open.contains("│  ▾ show people  "), "{open}");
    assert!(open.contains("│  something  "), "{open}");
}

#[test]
fn a_table_of_headers_alone_is_still_shown_when_narrow() {
    let table = "<table><tr><th>present perfect</th><th>past continuous</th></tr></table>";
    let mut app = turned("<p>q</p>", &format!("<p>q</p>{table}"));
    let rows = card_rows(&screen(&mut app, 30, 30));
    assert_eq!(rows, ["q", "present perfect", "past continuous"]);
}
