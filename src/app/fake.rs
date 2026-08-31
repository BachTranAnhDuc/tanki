// This module is only ever compiled under test: `src/app/mod.rs` declares it
// as `#[cfg(test)] mod fake;`. (An inner `#![cfg(test)]` here too would just
// duplicate that gate and trip clippy::duplicated_attributes.)
use crate::anki::{AnkiClient, CurrentCard, DeckStat};
use crate::error::Result;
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
}

impl FakeClient {
    pub fn new(decks: Vec<DeckStat>, queue: Vec<Option<CurrentCard>>) -> Self {
        FakeClient {
            decks,
            queue: RefCell::new(queue),
            answered: RefCell::new(vec![]),
            reviews_started: RefCell::new(vec![]),
            fail_undo: false,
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

/// An "unsupported" type card: the question carries a `[[type:cloze:...]]`
/// token, which `build_type_answer` flags as unsupported (falls back to a
/// normal reveal instead of an input box).
pub fn some_cloze_card(id: i64) -> Option<CurrentCard> {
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
        question: "<p>[[type:cloze:Text]]</p>".into(),
        answer: "<p>algorithm [[type:Answer]]</p>".into(),
        deck_name: "Deck".into(),
        buttons: vec![1, 2, 3, 4],
        next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into(), "4d".into()],
        fields,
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
    fn suspend(&self, _card_ids: &[i64]) -> Result<bool> {
        Ok(true)
    }
    fn media_dir(&self) -> Result<PathBuf> {
        Ok(PathBuf::from("/tmp"))
    }
}
