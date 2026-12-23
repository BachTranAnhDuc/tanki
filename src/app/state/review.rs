//! The card lifecycle: entering a front, revealing the back, grading,
//! suspending and undoing.

use crate::anki::{AnkiClient, CurrentCard};
use crate::app::state::typing::build_type_answer;
use crate::app::state::{App, Screen, Side};
use crate::config::Action;
use crate::error::Result;
use crate::render::typeans::{self, CompareOpts};
use crate::render::{render_side, RenderedSide};

impl<C: AnkiClient> App<C> {
    /// Drops everything the card on screen owns: its image, the rest of the
    /// deck queue, and Anki's own reviewer. Both ways out of a session go
    /// through here -- `esc` back to the picker and `r` to retry -- so neither
    /// can leave the desktop UI parked on a card nobody is looking at.
    pub(super) fn leave_card(&mut self) {
        self.image = None;
        self.scroll = 0;
        self.deck_queue.clear();
        // Best-effort: leaving Anki's own reviewer keeps the desktop UI in step,
        // but failing to is no reason to trap the reviewer on this card.
        let _ = self.client.gui_deck_browser();
    }

    /// One side of a card as styled text in the current theme. A type card's
    /// `[[type:…]]` token leaves a mark, where the input or the result goes.
    /// The back has nothing left to spoil, so any hint on it is open.
    fn render(&self, html: &str, side: Side) -> RenderedSide {
        let marked = typeans::parse_type_field(html).map(|(_, marked)| marked);
        let html = marked.as_deref().unwrap_or(html);
        let hints_open = side == Side::Back || self.hint_open;
        render_side(
            html,
            hints_open,
            &self.theme,
            &self.highlighter,
            &self.classes,
        )
    }

    /// Moves the card by `rows`, and leaves it there: reading takes over from
    /// keeping the input in view until the next letter.
    pub(super) fn scroll_by(&mut self, rows: i32) {
        let to = i32::from(self.scroll).saturating_add(rows);
        self.scroll = to.clamp(0, i32::from(u16::MAX)) as u16;
        self.follow_input = false;
    }

    /// Opens the hint on the front, or shuts it again. Not something Anki is
    /// told about: a hint has no say in the grade.
    pub(super) fn toggle_hint(&mut self) {
        let Screen::Review {
            card,
            side: Side::Front,
            front,
            ..
        } = &self.screen
        else {
            return;
        };
        if front.hints.is_empty() {
            return;
        }
        self.hint_open = !self.hint_open;
        let toggled = self.render(&card.question, Side::Front);
        if let Screen::Review { front, .. } = &mut self.screen {
            *front = toggled;
        }
    }

    /// Renders the card on screen again, for a theme that has changed under
    /// it. Only its text carries colours, so the side, the scroll, the typed
    /// answer and the image all stay as they are.
    pub(super) fn recolour_card(&mut self) {
        let Screen::Review { card, back, .. } = &self.screen else {
            return;
        };
        let new_front = self.render(&card.question, Side::Front);
        let new_back = back
            .is_some()
            .then(|| self.render(&card.answer, Side::Back));
        if let Screen::Review { front, back, .. } = &mut self.screen {
            *front = new_front;
            *back = new_back;
        }
    }

    pub(super) fn enter_front(&mut self, card: CurrentCard) {
        self.scroll = 0;
        self.follow_input = false;
        let type_answer = build_type_answer(&card, || {
            self.client
                .cards_info(&[card.card_id])
                .ok()
                .and_then(|v| v.first().map(|c| c.ord))
        });
        self.hint_open = false;
        let front = self.render(&card.question, Side::Front);
        self.image = None;
        if let (Some(picker), Some(file)) = (self.picker.as_mut(), front.images.first()) {
            if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                self.image = Some(picker.new_resize_protocol(img));
            }
        }
        self.screen = Screen::Review {
            card,
            side: Side::Front,
            front,
            back: None,
            type_answer,
        };
    }

    pub(super) fn handle_review(&mut self, action: Action) -> Result<()> {
        match action {
            Action::ScrollDown => self.scroll_by(1),
            Action::ScrollUp => self.scroll_by(-1),
            Action::PageDown => self.scroll_by(i32::from(self.half_page)),
            Action::PageUp => self.scroll_by(-i32::from(self.half_page)),
            // Tree navigation belongs to the picker; a stray `l`/`h` mid-review
            // must do nothing rather than scroll or grade.
            Action::Expand | Action::Collapse => {}
            Action::Hint => self.toggle_hint(),
            Action::Back => self.return_to_picker()?,
            Action::Replay => {
                // Anki is on the same side of the same card, and its autoplay
                // may already be playing it. Best-effort: silence is no reason
                // to end the session.
                let _ = self.client.gui_play_audio();
            }
            // Fix A: the spec keybinding table says space/enter reveals the
            // answer, then (once already on the Back) grades Good. Without
            // this branch, `reveal()` no-ops on `Side::Back` and the key
            // does nothing.
            Action::Reveal => {
                if let Screen::Review {
                    side: Side::Back,
                    card,
                    ..
                } = &self.screen
                {
                    // Anki's ease numbering shifts with button count: Good
                    // is the second-to-last button (3 on a 4-button card,
                    // 2 on a 3-button card), except on a 2-button card
                    // where there is no "Hard" and Good is button 2, and a
                    // degenerate 1-button card where it's button 1.
                    let n = card.buttons.len();
                    let good = if n >= 3 {
                        (n - 1) as u8
                    } else {
                        n.max(1) as u8
                    };
                    self.grade(good)?;
                } else {
                    self.reveal()?;
                }
            }
            Action::Grade(ease) => self.grade(ease)?,
            Action::Suspend => {
                if let Screen::Review { card, .. } = &self.screen {
                    let id = card.card_id;
                    // Fix E: tolerate a suspend error the same way Undo
                    // does -- don't let it become a terminal Screen::Error,
                    // but keep the advance-on-success behavior.
                    if self.client.suspend(&[id]).is_ok() {
                        // A suspend books no grade, so there is nothing of
                        // ours left for `u` to take off the tally.
                        self.last_ease = None;
                        self.grade_advance()?;
                    }
                }
            }
            Action::Undo => {
                // Fix E: AnkiConnect's `guiUndo` errors when there's
                // nothing to undo. A stray `u` must not propagate that
                // error up through `handle()` into `Screen::Error` --
                // best-effort: ignore failure and stay on the current
                // card; only refetch/enter_front on success.
                if self.client.gui_undo().is_ok() {
                    // The answer comes back off the tally with the card:
                    // leaving it on reports two answers for one card once the
                    // reviewer grades again. `take()` is what makes a second
                    // `u` -- or a `u` with nothing of ours behind it -- a
                    // no-op on both counters rather than a silent
                    // undercount.
                    if let Some(ease) = self.last_ease.take() {
                        if let Some(slot) = self.grades.get_mut((ease as usize).saturating_sub(1)) {
                            *slot = slot.saturating_sub(1);
                        }
                        self.reviewed = self.reviewed.saturating_sub(1);
                    }
                    if let Some(card) = self.client.gui_current_card()? {
                        self.enter_front(card);
                    }
                }
            }
            // `handle()` intercepts `Action::Quit` globally before ever
            // dispatching into `handle_review`, so this arm only exists to
            // keep the match exhaustive against future `Action` variants.
            Action::Quit => unreachable!("Action::Quit is handled in App::handle before dispatch"),
        }
        Ok(())
    }

    pub(super) fn reveal(&mut self) -> Result<()> {
        if let Screen::Review {
            side: Side::Front, ..
        } = &self.screen
        {
            self.client.gui_show_answer()?;
            // The card fetched on entry already carries both `question` and
            // `answer` HTML, so the back side is rendered from data already
            // in hand rather than re-querying `gui_current_card` (which would
            // hand back the *next* queued card, not the current one).
            let answer_html = if let Screen::Review { card, .. } = &self.screen {
                card.answer.clone()
            } else {
                unreachable!("guarded by the outer if let")
            };

            // Type-answer cards: compute the diff from what was typed.
            let opts = CompareOpts {
                ignore_case: self.config.type_cfg.ignore_case,
                ignore_whitespace: self.config.type_cfg.ignore_whitespace,
            };
            if let Screen::Review {
                type_answer: Some(ta),
                ..
            } = &mut self.screen
            {
                if ta.unsupported.is_none() {
                    ta.comparison = Some(typeans::compare(&ta.input, &ta.expected, opts));
                }
            }

            let back = self.render(&answer_html, Side::Back);
            self.image = None;
            if let (Some(picker), Some(file)) = (self.picker.as_mut(), back.images.first()) {
                if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                    self.image = Some(picker.new_resize_protocol(img));
                }
            }
            if let Screen::Review { side, back: b, .. } = &mut self.screen {
                *side = Side::Back;
                *b = Some(back);
            }
            // Fix H: a scrolled front must not carry its offset onto the
            // answer side.
            self.scroll = 0;
            self.follow_input = false;
        }
        Ok(())
    }

    pub(super) fn grade(&mut self, ease: u8) -> Result<()> {
        // Fix D: `card.buttons` reflects how many grade buttons this
        // specific card actually has (v3 scheduler is usually 4, but not
        // guaranteed). Ignore an out-of-range ease rather than answering
        // with a button that doesn't exist.
        let buttons_len = match &self.screen {
            Screen::Review {
                side: Side::Back,
                card,
                ..
            } => card.buttons.len(),
            _ => return Ok(()),
        };
        if (ease as usize) > buttons_len {
            return Ok(());
        }
        self.client.gui_answer_card(ease)?;
        if let Some(slot) = self.grades.get_mut((ease as usize).saturating_sub(1)) {
            *slot += 1;
            // Remembered inside the same guard that booked the count, so `u`
            // can only ever take back a grade that was actually tallied.
            self.last_ease = Some(ease);
        }
        self.grade_advance()?;
        Ok(())
    }

    pub(super) fn grade_advance(&mut self) -> Result<()> {
        self.reviewed += 1;
        // After answering, Anki fetches the next card asynchronously too, so
        // wait for it rather than mistaking the load window for a finished deck.
        if let Some(card) = self.client.wait_for_current_card()? {
            self.enter_front(card);
        } else {
            self.advance_deck_or_finish()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{app_with, app_with_decks, deck, some_card, FakeClient};
    use crate::config::Config;

    #[test]
    fn selecting_a_deck_enters_review_front() {
        let mut app = app_with(vec![some_card(1)]);
        // move selection to the Spanish entry (index 1) and reveal-select
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // Reveal acts as "select" on the picker
        match &app.screen {
            Screen::Review { side, card, .. } => {
                assert_eq!(*side, Side::Front);
                assert_eq!(card.card_id, 1);
            }
            other => panic!("expected review, got {other:?}"),
        }
    }

    // Fix H: a scrolled front must not carry its scroll offset onto the
    // answer side once revealed. Not explicitly required by the fix list's
    // test plan, but cheap to cover directly.
    #[test]
    fn reveal_resets_scroll() {
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap(); // select deck -> front
        app.handle(Action::Reveal).unwrap();
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::ScrollDown).unwrap();
        assert!(app.scroll > 0);
        app.handle(Action::Reveal).unwrap(); // reveal -> back, resets scroll
        assert_eq!(app.scroll, 0);
    }

    #[test]
    fn reveal_then_grade_advances_and_counts() {
        let mut app = app_with(vec![some_card(1), some_card(2)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck
        app.handle(Action::Reveal).unwrap(); // reveal answer
        assert!(matches!(
            app.screen,
            Screen::Review {
                side: Side::Back,
                ..
            }
        ));
        app.handle(Action::Grade(3)).unwrap(); // grade Good -> next card
        match &app.screen {
            Screen::Review { card, side, .. } => {
                assert_eq!(card.card_id, 2);
                assert_eq!(*side, Side::Front);
            }
            other => panic!("expected next card, got {other:?}"),
        }
        assert_eq!(app.reviewed, 1);
    }

    #[test]
    fn grading_last_card_goes_to_done() {
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select
        app.handle(Action::Reveal).unwrap(); // reveal
        app.handle(Action::Grade(4)).unwrap(); // grade -> no more cards
        match app.screen {
            Screen::Done { reviewed, .. } => assert_eq!(reviewed, 1),
            other => panic!("expected done, got {other:?}"),
        }
    }

    // Fix A: space/enter on the Back side must grade Good (spec-required),
    // not no-op. On the default 4-button card, Good is ease 3.
    #[test]
    fn space_on_back_grades_good() {
        let mut app = app_with(vec![some_card(1), some_card(2)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck -> front of card 1
        app.handle(Action::Reveal).unwrap(); // reveal -> back of card 1
        app.handle(Action::Reveal).unwrap(); // space on back -> grade Good -> advance
        match &app.screen {
            Screen::Review { card, side, .. } => {
                assert_eq!(*side, Side::Front);
                assert_eq!(card.card_id, 2);
            }
            other => panic!("expected review of next card, got {other:?}"),
        }
        assert_eq!(app.reviewed, 1);
        assert_eq!(*app.client.answered.borrow(), vec![3]);
    }

    // Follow-up to Fix A: Anki's ease numbering shifts with button count --
    // Good is ease 2 on a 3-button card (Again/Good/Easy), not 3. A
    // hardcoded `grade(3)` would silently grade "Easy" instead of "Good"
    // on such a card, corrupting scheduling.
    #[test]
    fn space_on_back_grades_good_three_button() {
        let three_button_card = CurrentCard {
            card_id: 1,
            question: "<p>Q1</p>".into(),
            answer: "<p>A1</p>".into(),
            deck_name: "Deck".into(),
            buttons: vec![1, 2, 3],
            next_reviews: vec!["<1m".into(), "1d".into(), "4d".into()],
            fields: std::collections::BTreeMap::new(),
            model_name: "Basic".into(),
        };
        let mut app = app_with(vec![Some(three_button_card)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck -> front
        app.handle(Action::Reveal).unwrap(); // reveal -> back
        app.handle(Action::Reveal).unwrap(); // space on back -> grade Good (ease 2) -> advance
        assert_eq!(app.reviewed, 1);
        assert_eq!(*app.client.answered.borrow(), vec![2]);
    }

    // Fix D: grading beyond `card.buttons.len()` must be ignored, not
    // treated as a valid ease.
    #[test]
    fn grade_beyond_button_count_is_ignored() {
        let three_button_card = CurrentCard {
            card_id: 1,
            question: "<p>Q1</p>".into(),
            answer: "<p>A1</p>".into(),
            deck_name: "Deck".into(),
            buttons: vec![1, 2, 3],
            next_reviews: vec!["<1m".into(), "<10m".into(), "1d".into()],
            fields: std::collections::BTreeMap::new(),
            model_name: "Basic".into(),
        };
        let mut app = app_with(vec![Some(three_button_card)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck -> front
        app.handle(Action::Reveal).unwrap(); // reveal -> back
        app.handle(Action::Grade(4)).unwrap(); // out of range for 3 buttons -> ignored
        match &app.screen {
            Screen::Review { card, side, .. } => {
                assert_eq!(*side, Side::Back);
                assert_eq!(card.card_id, 1);
            }
            other => panic!("expected still on same card, got {other:?}"),
        }
        assert_eq!(app.reviewed, 0);
    }

    // Fix E: a stray Undo when there's nothing to undo must not propagate
    // an error (which would otherwise turn into Screen::Error and end the
    // session) -- it should be a no-op that keeps the current card.
    #[test]
    fn undo_error_stays_in_review() {
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck -> front of card 1
        app.client.fail_undo = true;
        let result = app.handle(Action::Undo);
        assert!(result.is_ok());
        match &app.screen {
            Screen::Review { card, .. } => assert_eq!(card.card_id, 1),
            other => panic!("expected still in review, got {other:?}"),
        }
    }

    #[test]
    fn replay_has_anki_play_the_side_on_screen() {
        // Anki plays the clip, so a replay restarts the one its autoplay began
        // instead of sounding on top of it.
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck -> front
        app.handle(Action::Replay).unwrap();
        assert_eq!(*app.client.replays.borrow(), 1);
        app.handle(Action::Reveal).unwrap(); // reveal -> back
        assert_eq!(
            *app.client.replays.borrow(),
            1,
            "tanki starts no sound itself"
        );
        app.handle(Action::Replay).unwrap();
        assert_eq!(*app.client.replays.borrow(), 2);
    }

    #[test]
    fn a_failed_replay_stays_on_the_card() {
        // An AnkiConnect that predates the action refuses it. A silent card is
        // a smaller failure than a session that ends.
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck -> front
        app.client.fail_replay = true;
        assert!(app.handle(Action::Replay).is_ok());
        assert!(matches!(&app.screen, Screen::Review { card, .. } if card.card_id == 1));
    }

    #[test]
    fn undo_rolls_back_the_grade_it_took_back() {
        // `u` puts the card back in front of the reviewer, so the answer must
        // come back off the tally with it. Grade good, undo, grade hard: one
        // card was answered once, and the summary must say so rather than
        // report two answers and a `good` nobody stands behind.
        let mut a = app_with_decks(
            vec![deck("Spanish", 2)],
            vec![some_card(1), some_card(1), some_card(1)],
        );
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // front of card 1
        a.handle(Action::Reveal).unwrap(); // back
        a.handle(Action::Grade(3)).unwrap(); // good
        assert_eq!(a.grades, [0, 0, 1, 0]);
        assert_eq!(a.reviewed, 1);

        a.handle(Action::Undo).unwrap(); // card 1 comes back
        assert_eq!(a.grades, [0; 4], "undo left the good on the tally");
        assert_eq!(a.reviewed, 0, "undo left the card counted");

        a.handle(Action::Reveal).unwrap(); // back again
        a.handle(Action::Grade(2)).unwrap(); // hard
        assert_eq!(a.grades, [0, 1, 0, 0], "one card, two grades on the tally");
        assert_eq!(a.reviewed, 1, "one card counted twice");
    }

    #[test]
    fn undo_without_a_grade_of_ours_changes_no_counter() {
        // `guiUndo` reaches Anki's whole history, not just this session's
        // grades, so a `u` with nothing of ours behind it -- pressed on the
        // first card, or a second time after one rollback -- must leave both
        // counters exactly where they are.
        let mut a = app_with_decks(
            vec![deck("Spanish", 5)],
            (1..=5).map(some_card).collect::<Vec<_>>(),
        );
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // front of card 1
        a.handle(Action::Undo).unwrap();
        assert_eq!(a.grades, [0; 4], "undo before any grade booked one");
        assert_eq!(a.reviewed, 0, "undo before any grade moved the count");

        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Grade(1)).unwrap(); // again
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Grade(3)).unwrap(); // good
        assert_eq!(a.grades, [1, 0, 1, 0]);
        assert_eq!(a.reviewed, 2);

        a.handle(Action::Undo).unwrap(); // takes the good back
        a.handle(Action::Undo).unwrap(); // nothing of ours left
        assert_eq!(
            a.grades,
            [1, 0, 0, 0],
            "the second undo took a second grade"
        );
        assert_eq!(a.reviewed, 1, "the second undo dropped a card nobody undid");
    }

    #[test]
    fn undo_after_a_suspend_leaves_the_earlier_grade_on_the_tally() {
        // A suspend advances the card but books no grade, so the `u` that
        // takes the suspend back in Anki must not roll back the previous
        // card's answer -- Anki never un-answered it.
        let mut a = app_with_decks(
            vec![deck("Spanish", 3)],
            vec![some_card(1), some_card(2), some_card(3)],
        );
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // front of card 1
        a.handle(Action::Reveal).unwrap(); // back of card 1
        a.handle(Action::Grade(3)).unwrap(); // good -> front of card 2
        assert_eq!(a.grades, [0, 0, 1, 0]);

        a.handle(Action::Suspend).unwrap(); // no grade booked
        a.handle(Action::Undo).unwrap(); // takes the suspend back
        assert_eq!(
            a.grades,
            [0, 0, 1, 0],
            "undoing a suspend rolled back a grade Anki never un-answered"
        );
    }

    #[test]
    fn grading_tallies_by_ease_and_counts_reviewed() {
        let decks = vec![DeckStat {
            deck_id: 1,
            name: "Spanish".into(),
            new_count: 0,
            learn_count: 0,
            review_count: 2,
        }];
        let mut a = App::new(
            FakeClient::new(decks, vec![some_card(1), some_card(2)]),
            Config::default(),
            std::path::PathBuf::from("/tmp"),
        )
        .unwrap();
        a.start().unwrap();
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // front
        a.handle(Action::Reveal).unwrap(); // back
        a.handle(Action::Grade(1)).unwrap(); // again
        a.handle(Action::Reveal).unwrap(); // back of card 2
        a.handle(Action::Grade(3)).unwrap(); // good
        assert_eq!(a.grades, [1, 0, 1, 0]);
        assert_eq!(a.reviewed, 2);
    }

    #[test]
    fn replay_on_the_error_screen_restarts() {
        let decks = vec![DeckStat {
            deck_id: 1,
            name: "Spanish".into(),
            new_count: 0,
            learn_count: 0,
            review_count: 1,
        }];
        let mut a = App::new(
            FakeClient::new(decks, vec![some_card(1)]),
            Config::default(),
            std::path::PathBuf::from("/tmp"),
        )
        .unwrap();
        a.screen = Screen::Error {
            message: "boom".into(),
        };
        a.handle(Action::Replay).unwrap();
        assert!(
            matches!(a.screen, Screen::Picker { .. }),
            "retry must reach the picker"
        );
    }

    /// An error can be raised mid-review, so the retry that follows it is
    /// abandoning a card: the picture must go, and
    /// Anki's own reviewer must be left behind -- the same teardown `esc`
    /// does.
    #[test]
    fn replay_tears_down_the_abandoned_card() {
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // enter review
        let picker = ratatui_image::picker::Picker::halfblocks();
        a.image = Some(picker.new_resize_protocol(image::DynamicImage::new_rgb8(8, 8)));
        a.screen = Screen::Error {
            message: "boom".into(),
        };
        let browsed = *a.client.deck_browser_calls.borrow();
        a.handle(Action::Replay).unwrap();
        assert!(
            matches!(a.screen, Screen::Picker { .. }),
            "retry must reach the picker"
        );
        assert!(a.image.is_none(), "the picture survived the retry");
        assert_eq!(
            *a.client.deck_browser_calls.borrow(),
            browsed + 1,
            "retry left Anki parked in its reviewer"
        );
    }

    #[test]
    fn retry_resets_the_session_clock_and_counters() {
        // `start()` rebuilds `Screen::Done` when nothing is due, and
        // `done_screen()` reads a clock `leave_card()`/`start()` never touch.
        // Finish at 6:12, wait ten minutes in front of the summary, press
        // `r`, and the same one card used to report 16:12 -- and `avg`, read
        // back out of that string, drifted with it.
        let mut a = app_with_decks(vec![deck("Spanish", 1)], vec![some_card(1), None]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // front
        a.handle(Action::Reveal).unwrap(); // back
        a.handle(Action::Grade(3)).unwrap(); // good; the queue runs dry -> Done
        assert!(matches!(a.screen, Screen::Done { reviewed: 1, .. }));

        // Backdating the clock stands in for the wait in front of the screen.
        a.started = std::time::Instant::now() - std::time::Duration::from_secs(372);
        a.client.decks.clear(); // nothing due, so `start()` rebuilds Done
        a.handle(Action::Replay).unwrap();
        match &a.screen {
            Screen::Done {
                reviewed,
                elapsed,
                grades,
            } => {
                assert_eq!(*reviewed, 0, "retry carried the old session's count");
                assert_eq!(*grades, [0; 4], "retry carried the old session's tally");
                assert_eq!(elapsed, "0:00", "retry carried the old session's clock");
            }
            other => panic!("expected Done, got {other:?}"),
        }
        assert_eq!(a.reviewed, 0);
        assert_eq!(a.grades, [0; 4]);
    }
}
