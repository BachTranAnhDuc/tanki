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

 r  replay   s  suspend   esc  decks   q  quit",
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
        front.contains(" enter  check answer   r  replay "),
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
    let mut apps = [answered("show off"), picking()];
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
