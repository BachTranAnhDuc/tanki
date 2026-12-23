// This module is only ever compiled under test: `src/app/mod.rs` declares it
// as `#[cfg(test)] mod fake;`. (An inner `#![cfg(test)]` here too would just
// duplicate that gate and trip clippy::duplicated_attributes.)
use crate::anki::{AnkiClient, CardInfo, CurrentCard, DeckStat, FieldValue};
use crate::app::{App, DeckRow, Screen};
use crate::config::{Action, Config};
use crate::error::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::cell::RefCell;
use std::path::PathBuf;

/// Scripted fake: `queue` holds the sequence guiCurrentCard should return.
pub struct FakeClient {
    pub decks: Vec<DeckStat>,
    pub queue: RefCell<Vec<Option<CurrentCard>>>,
    pub answered: RefCell<Vec<u8>>,
    pub reviews_started: RefCell<Vec<String>>,
    /// When set, `gui_undo` returns an error (simulates AnkiConnect's
    /// "nothing to undo") so tests can exercise the tolerant-Undo path.
    pub fail_undo: bool,
    /// Ordinal `cards_info` reports; `0` selects `{{c1::…}}` on a cloze card.
    pub ord: u32,
    /// When set, `cards_info` fails, so a cloze type card must degrade to a
    /// plain reveal rather than ending the session.
    pub fail_cards_info: bool,
    /// Counts `gui_deck_browser` calls, so returning to the picker can be
    /// asserted to also leave Anki's reviewer.
    pub deck_browser_calls: RefCell<u32>,
    /// Counts `gui_play_audio` calls: replay is Anki's to do, so asking for it
    /// is all there is to observe.
    pub replays: RefCell<u32>,
    /// When set, `gui_play_audio` fails, as it does on an AnkiConnect too old
    /// to know the action.
    pub fail_replay: bool,
}

impl FakeClient {
    pub fn new(decks: Vec<DeckStat>, queue: Vec<Option<CurrentCard>>) -> Self {
        FakeClient {
            decks,
            queue: RefCell::new(queue),
            answered: RefCell::new(vec![]),
            reviews_started: RefCell::new(vec![]),
            fail_undo: false,
            ord: 0,
            deck_browser_calls: RefCell::new(0),
            replays: RefCell::new(0),
            fail_replay: false,
            fail_cards_info: false,
        }
    }
}

fn card(id: i64) -> CurrentCard {
    CurrentCard {
        card_id: id,
        question: format!("<p>Q{id}</p>"),
        answer: format!("<p>A{id}</p>"),
        deck_name: "Deck".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
        fields: std::collections::BTreeMap::new(),
        model_name: "Basic".into(),
    }
}

pub fn some_card(id: i64) -> Option<CurrentCard> {
    Some(card(id))
}

pub fn some_type_card(id: i64) -> Option<CurrentCard> {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "Answer".to_string(),
        crate::anki::FieldValue {
            value: "algorithm".into(),
            order: 1,
        },
    );
    Some(CurrentCard {
        card_id: id,
        question: "<p>Spell it: [[type:Answer]]</p>".into(),
        answer: "<p>algorithm [[type:Answer]]</p>".into(),
        deck_name: "Deck".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
        fields,
        model_name: "Typing".into(),
    })
}

/// A supported `{{type:cloze:Text}}` card, mirroring a real Word Skills note:
/// the expected answer is the `c1` deletion, so `FakeClient::ord == 0` resolves
/// it to "weak".
pub fn some_cloze_card(id: i64) -> Option<CurrentCard> {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "Text".to_string(),
        crate::anki::FieldValue {
            value: "And the coffee afterwards was a bit {{c1::weak}}.".into(),
            order: 0,
        },
    );
    Some(CurrentCard {
        card_id: id,
        question: "<p>And the coffee afterwards was a bit [...] [[type:cloze:Text]]</p>".into(),
        answer: "<p>And the coffee afterwards was a bit weak. [[type:cloze:Text]]</p>".into(),
        deck_name: "Word Skills::02 - SENSES::2.2 - Taste".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
        fields,
        model_name: "Cloze Vocab".into(),
    })
}

/// An unsupported type card: the token names a field the note does not carry,
/// which `build_type_answer` flags so the card falls back to a normal reveal.
pub fn some_missing_field_card(id: i64) -> Option<CurrentCard> {
    Some(CurrentCard {
        card_id: id,
        question: "<p>Spell it: [[type:Nope]]</p>".into(),
        answer: "<p>algorithm</p>".into(),
        deck_name: "Deck".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
        fields: std::collections::BTreeMap::new(),
        model_name: "Typing".into(),
    })
}

impl AnkiClient for FakeClient {
    fn version(&self) -> Result<u32> {
        Ok(6)
    }
    fn deck_stats(&self) -> Result<Vec<DeckStat>> {
        Ok(self.decks.clone())
    }
    fn gui_deck_review(&self, name: &str) -> Result<bool> {
        self.reviews_started.borrow_mut().push(name.to_string());
        Ok(true)
    }
    fn gui_current_card(&self) -> Result<Option<CurrentCard>> {
        let mut q = self.queue.borrow_mut();
        if q.is_empty() {
            Ok(None)
        } else {
            Ok(q.remove(0))
        }
    }
    fn wait_for_current_card(&self) -> Result<Option<CurrentCard>> {
        // The scripted queue is deterministic, so there is nothing to wait
        // for: consume exactly one entry, like a single `gui_current_card`.
        self.gui_current_card()
    }
    fn gui_show_answer(&self) -> Result<bool> {
        Ok(true)
    }
    fn gui_answer_card(&self, ease: u8) -> Result<bool> {
        self.answered.borrow_mut().push(ease);
        Ok(true)
    }
    fn gui_undo(&self) -> Result<bool> {
        if self.fail_undo {
            Err(crate::error::Error::AnkiConnect("nothing to undo".into()))
        } else {
            Ok(true)
        }
    }
    fn gui_play_audio(&self) -> Result<bool> {
        *self.replays.borrow_mut() += 1;
        if self.fail_replay {
            Err(crate::error::Error::AnkiConnect(
                "unsupported action".into(),
            ))
        } else {
            Ok(true)
        }
    }
    fn cards_info(&self, card_ids: &[i64]) -> Result<Vec<CardInfo>> {
        if self.fail_cards_info {
            return Err(crate::error::Error::AnkiConnect(
                "card was not found".into(),
            ));
        }
        Ok(card_ids
            .iter()
            .map(|_| CardInfo { ord: self.ord })
            .collect())
    }
    fn gui_deck_browser(&self) -> Result<bool> {
        *self.deck_browser_calls.borrow_mut() += 1;
        Ok(true)
    }
    fn suspend(&self, _card_ids: &[i64]) -> Result<bool> {
        Ok(true)
    }
    fn media_dir(&self) -> Result<PathBuf> {
        Ok(PathBuf::from("/tmp"))
    }
}

/// A `DeckStat` with everything in the review queue, which is the shape
/// almost every test wants: a deck with cards due and no new/learning split
/// to reason about.
pub fn deck(name: &str, review: u32) -> DeckStat {
    DeckStat {
        deck_id: 0,
        name: name.into(),
        new_count: 0,
        learn_count: 0,
        review_count: review,
    }
}

/// An app started over an arbitrary deck list and card queue.
pub fn app_with_decks(decks: Vec<DeckStat>, queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
    let client = FakeClient::new(decks, queue);
    let mut app = App::new(client, Config::default(), PathBuf::from("/tmp"))
        .expect("default config has no style overrides to reject");
    app.start().unwrap();
    app
}

/// `app_with` with an explicit `Config`, for tests whose claim is arithmetic
/// about a geometry config controls -- the image pane's width share. Those
/// tests must pin it rather than move whenever the default is retuned.
pub fn app_with_config(queue: Vec<Option<CurrentCard>>, config: Config) -> App<FakeClient> {
    let client = FakeClient::new(vec![deck("Spanish", 3)], queue);
    let mut app = App::new(client, config, PathBuf::from("/tmp"))
        .expect("default config has no style overrides to reject");
    app.start().unwrap();
    app
}

/// `app_with`, following the Omarchy theme selected in `omarchy`.
pub fn app_on_omarchy(
    omarchy: &crate::render::omarchy::fixture::Current,
    truecolor: bool,
    queue: Vec<Option<CurrentCard>>,
) -> App<FakeClient> {
    // Two decks, so the picker has a row in every queue colour besides the
    // selected one.
    let busy = DeckStat {
        new_count: 12,
        learn_count: 5,
        ..deck("French", 7)
    };
    let client = FakeClient::new(vec![busy, deck("Spanish", 3)], queue);
    let dir = Some(omarchy.path().to_path_buf());
    let mut app = App::with_omarchy(
        client,
        Config::default(),
        PathBuf::from("/tmp"),
        dir,
        truecolor,
    )
    .expect("default config has no style overrides to reject");
    app.start().unwrap();
    app
}

/// The default app: one `Spanish` deck with three cards due, parked on the
/// picker, over `queue`.
pub fn app_with(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
    app_with_config(queue, Config::default())
}

/// An app parked on the picker over an arbitrary deck list, with no cards
/// queued -- for tests about the tree rather than about reviewing.
pub fn picker_app(decks: Vec<DeckStat>) -> App<FakeClient> {
    app_with_decks(decks, vec![])
}

/// The picker's currently visible rows. Panics off the picker, because a test
/// that asked for rows and got another screen has already failed.
pub fn picker_rows(app: &App<FakeClient>) -> Vec<DeckRow> {
    match &app.screen {
        Screen::Picker { tree, .. } => tree.visible_rows(),
        other => panic!("expected picker, got {other:?}"),
    }
}

pub fn press(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

/// Drives the app to the front of a type-answer card: select the deck, then
/// reveal-select it.
pub fn enter_type_front(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
    let mut app = app_with(queue);
    app.handle(Action::ScrollDown).unwrap();
    app.handle(Action::Reveal).unwrap(); // select deck -> type-card front
    app
}

/// A type card whose answer is far too long to share the strip's one row
/// with what was typed.
pub fn some_long_type_card(id: i64) -> Option<CurrentCard> {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "Answer".to_string(),
        FieldValue {
            value: LONG_ANSWER.into(),
            order: 1,
        },
    );
    Some(CurrentCard {
        card_id: id,
        question: "<p>Recite: [[type:Answer]]</p>".into(),
        answer: format!("<p>{LONG_ANSWER} [[type:Answer]]</p>"),
        deck_name: "Deck".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
        fields,
        model_name: "Typing".into(),
    })
}

pub const LONG_ANSWER: &str = "the receptors for taste are found in the taste buds";
