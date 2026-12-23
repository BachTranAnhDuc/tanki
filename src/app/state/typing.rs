//! Type-in-the-answer: detecting the token on a card, and routing raw keys
//! into the input buffer while the front is showing.

use crate::anki::{AnkiClient, CurrentCard};
use crate::app::state::{App, Screen, Side, TypeAnswerState};
use crate::config::Action;
use crate::error::Result;
use crate::render::typeans;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl<C: AnkiClient> App<C> {
    /// True while the reviewer should be typing an answer: the front of a
    /// supported type-answer card.
    pub fn is_typing(&self) -> bool {
        matches!(
            &self.screen,
            Screen::Review { side: Side::Front, type_answer: Some(ta), .. }
                if ta.unsupported.is_none()
        )
    }

    /// Routes a raw key while the reviewer is typing an answer. Printable
    /// characters (including space and digits) are literal text, so the
    /// configured keymap does not apply here and these keys are fixed:
    /// `enter` reveals, `esc` leaves for the picker, the arrows and page keys
    /// scroll, `tab` opens the hint, `ctrl-r` replays and `ctrl-s` suspends.
    /// Any other chord is ignored rather than typed as its letter.
    pub fn type_key(&mut self, key: KeyEvent) -> Result<()> {
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return match key.code {
                KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => {
                    self.handle_review(Action::Replay)
                }
                KeyCode::Char('s') if key.modifiers == KeyModifiers::CONTROL => {
                    self.handle_review(Action::Suspend)
                }
                _ => Ok(()),
            };
        }
        match key.code {
            KeyCode::Char(c) => {
                if let Screen::Review {
                    type_answer: Some(ta),
                    ..
                } = &mut self.screen
                {
                    ta.input.push(c);
                    self.follow_input = true;
                }
            }
            KeyCode::Backspace => {
                if let Screen::Review {
                    type_answer: Some(ta),
                    ..
                } = &mut self.screen
                {
                    ta.input.pop();
                    self.follow_input = true;
                }
            }
            KeyCode::Enter => self.reveal()?,
            KeyCode::Up => self.handle_review(Action::ScrollUp)?,
            KeyCode::Down => self.handle_review(Action::ScrollDown)?,
            KeyCode::PageUp => self.handle_review(Action::PageUp)?,
            KeyCode::PageDown => self.handle_review(Action::PageDown)?,
            KeyCode::Esc => self.return_to_picker()?,
            KeyCode::Tab => self.toggle_hint(),
            _ => {}
        }
        Ok(())
    }
}

/// Inspects a card's question for a `[[type:Field]]` token and builds the
/// type state; `None` for a card without one.
///
/// `ord` is evaluated lazily and only for `[[type:cloze:Field]]` cards: it
/// costs an AnkiConnect `cardsInfo` round-trip, which non-cloze cards must
/// not pay. `None` from it means the ordinal could not be resolved, which
/// degrades this one card to a plain reveal rather than failing the session.
pub(super) fn build_type_answer(
    card: &CurrentCard,
    ord: impl FnOnce() -> Option<u32>,
) -> Option<TypeAnswerState> {
    let (tf, _) = typeans::parse_type_field(&card.question)?;
    let unsupported = |note: String| TypeAnswerState {
        field: tf.name.clone(),
        expected: String::new(),
        input: String::new(),
        comparison: None,
        unsupported: Some(note),
    };
    let supported = |expected: String| TypeAnswerState {
        field: tf.name.clone(),
        expected,
        input: String::new(),
        comparison: None,
        unsupported: None,
    };
    let Some(fv) = card.fields.get(&tf.name) else {
        let note = format!("type field '{}' not found", tf.name);
        return Some(unsupported(note));
    };
    let state = if tf.cloze {
        match ord() {
            None => unsupported("cloze ordinal unavailable".into()),
            Some(ord) => match typeans::cloze_expected(&fv.value, ord) {
                Some(expected) => supported(expected),
                None => unsupported(format!("no c{} deletion in '{}'", ord + 1, tf.name)),
            },
        }
    } else {
        supported(typeans::expected_answer(&fv.value))
    };
    Some(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{app_with, enter_type_front, press, some_card, some_type_card};
    use crate::config::Action;

    #[test]
    fn entering_a_type_card_enables_typing() {
        let mut app = app_with(vec![some_type_card(1)]);
        app.handle(Action::ScrollDown).unwrap(); // select the Spanish entry
        app.handle(Action::Reveal).unwrap(); // select deck -> front
        assert!(app.is_typing());
        // The raw token must never reach the rendered front.
        if let Screen::Review {
            front, type_answer, ..
        } = &app.screen
        {
            let rendered: String = format!("{:?}", front.text);
            assert!(!rendered.contains("[[type:"));
            let ta = type_answer.as_ref().unwrap();
            assert_eq!(ta.field, "Answer");
            assert_eq!(ta.expected, "algorithm");
            assert!(ta.unsupported.is_none());
        } else {
            panic!("expected review front");
        }
    }

    #[test]
    fn entering_a_regular_card_does_not_enable_typing() {
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap();
        assert!(!app.is_typing());
        if let Screen::Review { type_answer, .. } = &app.screen {
            assert!(type_answer.is_none());
        } else {
            panic!("expected review front");
        }
    }

    #[test]
    fn type_key_appends_and_backspaces() {
        let mut app = enter_type_front(vec![some_type_card(1)]);
        for c in "algo".chars() {
            app.type_key(press(c)).unwrap();
        }
        app.type_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE))
            .unwrap();
        if let Screen::Review {
            type_answer: Some(ta),
            ..
        } = &app.screen
        {
            assert_eq!(ta.input, "alg");
        } else {
            panic!("expected typing front");
        }
    }

    #[test]
    fn space_is_literal_while_typing() {
        let mut app = enter_type_front(vec![some_type_card(1)]);
        app.type_key(press(' ')).unwrap();
        // Still on the front — space did NOT reveal.
        assert!(matches!(
            app.screen,
            Screen::Review {
                side: Side::Front,
                ..
            }
        ));
        if let Screen::Review {
            type_answer: Some(ta),
            ..
        } = &app.screen
        {
            assert_eq!(ta.input, " ");
        }
    }

    #[test]
    fn enter_reveals_and_computes_exact_match() {
        let mut app = enter_type_front(vec![some_type_card(1)]);
        for c in "algorithm".chars() {
            app.type_key(press(c)).unwrap();
        }
        app.type_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .unwrap();
        if let Screen::Review {
            side,
            type_answer: Some(ta),
            ..
        } = &app.screen
        {
            assert_eq!(*side, Side::Back);
            let cmp = ta.comparison.as_ref().unwrap();
            assert!(cmp.exact);
        } else {
            panic!("expected back with comparison");
        }
    }

    #[test]
    fn enter_computes_diff_for_wrong_answer() {
        let mut app = enter_type_front(vec![some_type_card(1)]);
        for c in "algoritm".chars() {
            app.type_key(press(c)).unwrap();
        }
        app.type_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .unwrap();
        if let Screen::Review {
            type_answer: Some(ta),
            ..
        } = &app.screen
        {
            assert!(!ta.comparison.as_ref().unwrap().exact);
        } else {
            panic!("expected comparison");
        }
    }

    #[test]
    fn cloze_type_card_resolves_expected_from_ordinal() {
        let mut app = app_with(vec![crate::app::fake::some_cloze_card(1)]);
        app.client.ord = 0; // ord 0 selects {{c1::weak}}
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap();
        assert!(app.is_typing());
        if let Screen::Review {
            type_answer: Some(ta),
            front,
            ..
        } = &app.screen
        {
            assert_eq!(ta.field, "Text");
            assert_eq!(ta.expected, "weak");
            assert!(ta.unsupported.is_none());
            assert!(!format!("{:?}", front.text).contains("[[type:"));
        } else {
            panic!("expected typing front");
        }
    }

    #[test]
    fn cloze_type_card_with_wrong_ordinal_falls_back_to_reveal() {
        let mut app = app_with(vec![crate::app::fake::some_cloze_card(1)]);
        app.client.ord = 4; // no {{c5::…}} in the field
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap();
        assert!(!app.is_typing());
        if let Screen::Review {
            type_answer: Some(ta),
            ..
        } = &app.screen
        {
            assert_eq!(ta.unsupported.as_deref(), Some("no c5 deletion in 'Text'"));
        } else {
            panic!("expected unsupported type state");
        }
    }

    #[test]
    fn cards_info_failure_degrades_one_card_not_the_session() {
        let mut app = app_with(vec![crate::app::fake::some_cloze_card(1)]);
        app.client.fail_cards_info = true;
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap();
        assert!(!app.is_typing());
        match &app.screen {
            Screen::Review {
                type_answer: Some(ta),
                ..
            } => assert_eq!(ta.unsupported.as_deref(), Some("cloze ordinal unavailable")),
            other => panic!("expected review, got {other:?}"),
        }
        // A plain reveal must still work on the degraded card.
        app.handle(Action::Reveal).unwrap();
        assert!(matches!(
            app.screen,
            Screen::Review {
                side: Side::Back,
                ..
            }
        ));
    }

    #[test]
    fn missing_type_field_is_unsupported() {
        let mut app = app_with(vec![crate::app::fake::some_missing_field_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap();
        assert!(!app.is_typing());
        if let Screen::Review {
            type_answer: Some(ta),
            ..
        } = &app.screen
        {
            assert_eq!(
                ta.unsupported.as_deref(),
                Some("type field 'Nope' not found")
            );
        } else {
            panic!("expected unsupported type state");
        }
    }

    #[test]
    fn esc_while_typing_returns_to_the_picker() {
        // Every printable key is literal text while typing, so `esc` is the
        // only way out and must not be swallowed by the input buffer.
        let mut app = app_with(vec![crate::app::fake::some_cloze_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap();
        assert!(app.is_typing());
        app.type_key(press('w')).unwrap();
        app.type_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
            .unwrap();
        assert!(matches!(app.screen, Screen::Picker { .. }));
    }
}
