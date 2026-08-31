use crate::anki::{AnkiClient, CurrentCard, DeckStat};
use crate::config::{Action, Config};
use crate::error::Result;
use crate::media::AudioPlayer;
use crate::render::typeans::{self, CompareOpts, TypeComparison};
use crate::render::{render_side, Highlighter, RenderedSide, Theme};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Side {
    Front,
    Back,
}

#[derive(Debug, Clone)]
pub struct PickerEntry {
    pub label: String,
    pub decks: Vec<String>,
}

/// Per-card type-in-the-answer state. Present only for cards whose HTML
/// carries a `[[type:Field]]` token. `unsupported` is `Some(note)` for
/// cloze type-in or a missing field — those show the note and fall back to
/// a normal reveal instead of an input box.
pub struct TypeAnswerState {
    pub field: String,
    pub expected: String,
    pub input: String,
    pub comparison: Option<TypeComparison>,
    pub unsupported: Option<String>,
}

// `Review`'s payload (CurrentCard + rendered sides) is legitimately larger
// than the other variants; that's the fixed interface shape later tasks bind
// to, so we accept the size difference rather than add Box indirection here.
#[allow(clippy::large_enum_variant)]
pub enum Screen {
    Picker {
        entries: Vec<PickerEntry>,
        selected: usize,
    },
    Review {
        card: CurrentCard,
        side: Side,
        front: RenderedSide,
        back: Option<RenderedSide>,
        type_answer: Option<TypeAnswerState>,
    },
    Done {
        reviewed: u32,
    },
    Error {
        message: String,
    },
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Screen::Picker { entries, selected } => {
                write!(f, "Picker({} entries, sel={selected})", entries.len())
            }
            Screen::Review { card, side, .. } => {
                write!(f, "Review(card={}, {side:?})", card.card_id)
            }
            Screen::Done { reviewed } => write!(f, "Done({reviewed})"),
            Screen::Error { message } => write!(f, "Error({message})"),
        }
    }
}

pub struct App<C: AnkiClient> {
    client: C,
    config: Config,
    media_dir: PathBuf,
    theme: Theme,
    highlighter: Highlighter,
    audio: AudioPlayer,
    deck_queue: Vec<String>,
    quit: bool,
    pub screen: Screen,
    pub reviewed: u32,
    pub scroll: u16,
    pub image: Option<ratatui_image::protocol::StatefulProtocol>,
    pub picker: Option<ratatui_image::picker::Picker>,
}

impl<C: AnkiClient> App<C> {
    pub fn new(client: C, config: Config, media_dir: PathBuf) -> App<C> {
        let highlighter = Highlighter::new(&config.default_code_language);
        App {
            client,
            config,
            media_dir,
            theme: Theme::default(),
            highlighter,
            audio: AudioPlayer::new(),
            deck_queue: Vec::new(),
            quit: false,
            screen: Screen::Done { reviewed: 0 }, // replaced by start()
            reviewed: 0,
            scroll: 0,
            image: None,
            picker: None,
        }
    }

    pub fn should_quit(&self) -> bool {
        self.quit
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn config_keymap_action(&self, key: crossterm::event::KeyEvent) -> Option<Action> {
        self.config.keys.action_for(key)
    }

    pub fn start(&mut self) -> Result<()> {
        let stats = self.client.deck_stats()?;
        let mut top: Vec<&DeckStat> = stats
            .iter()
            .filter(|d| !d.name.contains("::") && d.total() > 0)
            .collect();
        top.sort_by(|a, b| a.name.cmp(&b.name));

        let mut entries = Vec::new();
        let all_due: Vec<String> = top.iter().map(|d| d.name.clone()).collect();
        if !all_due.is_empty() {
            entries.push(PickerEntry {
                label: "All due".to_string(),
                decks: all_due,
            });
        }
        for d in top {
            entries.push(PickerEntry {
                label: format!("{}  ({} due)", d.name, d.total()),
                decks: vec![d.name.clone()],
            });
        }
        if entries.is_empty() {
            // Nothing due anywhere: an empty Picker has no valid selection
            // to act on (`Reveal` would panic on `entries[selected]`), so
            // land directly on a coherent terminal state instead.
            self.screen = Screen::Done { reviewed: 0 };
            return Ok(());
        }
        self.screen = Screen::Picker {
            entries,
            selected: 0,
        };
        Ok(())
    }

    pub fn handle(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Quit => self.quit = true,
            _ => match &self.screen {
                Screen::Picker { .. } => self.handle_picker(action)?,
                Screen::Review { .. } => self.handle_review(action)?,
                Screen::Done { .. } | Screen::Error { .. } => {
                    if matches!(action, Action::Reveal) {
                        self.quit = true;
                    }
                }
            },
        }
        Ok(())
    }

    fn handle_picker(&mut self, action: Action) -> Result<()> {
        if let Screen::Picker { entries, selected } = &mut self.screen {
            match action {
                Action::ScrollDown => {
                    *selected = (*selected + 1).min(entries.len().saturating_sub(1))
                }
                Action::ScrollUp => *selected = selected.saturating_sub(1),
                Action::Reveal => {
                    self.deck_queue = entries[*selected].decks.clone();
                    self.deck_queue.reverse(); // pop from the back
                    self.advance_deck_or_finish()?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Starts reviewing the next deck in the queue and loads its first card,
    /// or transitions to Done when the queue is exhausted.
    fn advance_deck_or_finish(&mut self) -> Result<()> {
        while let Some(deck) = self.deck_queue.pop() {
            self.client.gui_deck_review(&deck)?;
            if let Some(card) = self.client.wait_for_current_card()? {
                self.enter_front(card);
                return Ok(());
            }
        }
        self.audio.stop();
        self.screen = Screen::Done {
            reviewed: self.reviewed,
        };
        Ok(())
    }

    fn enter_front(&mut self, card: CurrentCard) {
        // Fix B: always stop any clip from the previous card before this
        // one's audio (if any) starts -- `play_all` no-ops when the new
        // side has no audio, so without this a previous clip would keep
        // playing over a silent card.
        self.audio.stop();
        self.scroll = 0;
        let (front_html, type_answer) = build_type_answer(&card);
        let front = render_side(&front_html, &self.theme, &self.highlighter);
        if self.config.autoplay {
            self.audio.play_all(&self.media_dir, &front.audio);
        }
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

    fn handle_review(&mut self, action: Action) -> Result<()> {
        match action {
            Action::ScrollDown => self.scroll = self.scroll.saturating_add(1),
            Action::ScrollUp => self.scroll = self.scroll.saturating_sub(1),
            Action::Replay => {
                if let Screen::Review {
                    side, front, back, ..
                } = &self.screen
                {
                    let files = match (side, back) {
                        (Side::Back, Some(b)) => &b.audio,
                        _ => &front.audio,
                    };
                    self.audio.play_all(&self.media_dir, &files.clone());
                }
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

    fn reveal(&mut self) -> Result<()> {
        if let Screen::Review {
            side: Side::Front, ..
        } = &self.screen
        {
            self.client.gui_show_answer()?;
            // The card fetched on entry already carries both `question` and
            // `answer` HTML, so the back side is rendered from data already
            // in hand rather than re-querying `gui_current_card` (which would
            // hand back the *next* queued card, not the current one).
            let (answer_html, front_audio) =
                if let Screen::Review { card, front, .. } = &self.screen {
                    (card.answer.clone(), front.audio.clone())
                } else {
                    unreachable!("guarded by the outer if let")
                };

            // Type-answer cards: compute the diff from what was typed, and
            // strip the `[[type:…]]` token so it never renders raw.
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
            let answer_html = match typeans::parse_type_field(&answer_html) {
                Some((_, stripped)) => stripped,
                None => answer_html,
            };

            let back = render_side(&answer_html, &self.theme, &self.highlighter);
            self.image = None;
            if let (Some(picker), Some(file)) = (self.picker.as_mut(), back.images.first()) {
                if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                    self.image = Some(picker.new_resize_protocol(img));
                }
            }
            let back_only: Vec<String> = back
                .audio
                .iter()
                .filter(|a| !front_audio.contains(a))
                .cloned()
                .collect();
            if self.config.autoplay && !back_only.is_empty() {
                self.audio.play_all(&self.media_dir, &back_only);
            }
            if let Screen::Review { side, back: b, .. } = &mut self.screen {
                *side = Side::Back;
                *b = Some(back);
            }
            // Fix H: a scrolled front must not carry its offset onto the
            // answer side.
            self.scroll = 0;
        }
        Ok(())
    }

    fn grade(&mut self, ease: u8) -> Result<()> {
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
        self.grade_advance()?;
        Ok(())
    }

    fn grade_advance(&mut self) -> Result<()> {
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
    /// characters (including space and digits) are literal text; `enter`
    /// reveals; `up`/`down` scroll the body.
    pub fn type_key(&mut self, key: crossterm::event::KeyEvent) -> Result<()> {
        use crossterm::event::KeyCode;
        match key.code {
            KeyCode::Char(c) => {
                if let Screen::Review {
                    type_answer: Some(ta),
                    ..
                } = &mut self.screen
                {
                    ta.input.push(c);
                }
            }
            KeyCode::Backspace => {
                if let Screen::Review {
                    type_answer: Some(ta),
                    ..
                } = &mut self.screen
                {
                    ta.input.pop();
                }
            }
            KeyCode::Enter => self.reveal()?,
            KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down => self.scroll = self.scroll.saturating_add(1),
            _ => {}
        }
        Ok(())
    }
}

/// Inspects a card's question for a `[[type:Field]]` token and builds the
/// type state. Returns the HTML to render the front from (token stripped
/// for type cards, unchanged otherwise) and the optional state.
fn build_type_answer(card: &CurrentCard) -> (String, Option<TypeAnswerState>) {
    let Some((tf, stripped)) = typeans::parse_type_field(&card.question) else {
        return (card.question.clone(), None);
    };
    let state = if tf.cloze {
        TypeAnswerState {
            field: tf.name,
            expected: String::new(),
            input: String::new(),
            comparison: None,
            unsupported: Some("cloze type-in not yet supported".into()),
        }
    } else if let Some(fv) = card.fields.get(&tf.name) {
        TypeAnswerState {
            field: tf.name,
            expected: typeans::expected_answer(&fv.value),
            input: String::new(),
            comparison: None,
            unsupported: None,
        }
    } else {
        let note = format!("type field '{}' not found", tf.name);
        TypeAnswerState {
            field: tf.name,
            expected: String::new(),
            input: String::new(),
            comparison: None,
            unsupported: Some(note),
        }
    };
    (stripped, Some(state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{some_card, FakeClient};
    use crate::config::{Action, Config};

    fn deck(name: &str, review: u32) -> DeckStat {
        DeckStat {
            deck_id: 0,
            name: name.into(),
            new_count: 0,
            learn_count: 0,
            review_count: review,
        }
    }

    fn app_with(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
        let client = FakeClient::new(vec![deck("Spanish", 3)], queue);
        let mut app = App::new(client, Config::default(), std::path::PathBuf::from("/tmp"));
        app.start().unwrap();
        app
    }

    #[test]
    fn start_lands_on_picker_with_all_due_entry() {
        let app = app_with(vec![]);
        match &app.screen {
            Screen::Picker { entries, .. } => {
                assert_eq!(entries[0].label, "All due");
                assert!(entries.iter().any(|e| e.label.contains("Spanish")));
            }
            other => panic!("expected picker, got {other:?}"),
        }
    }

    #[test]
    fn start_excludes_nested_decks_from_individual_entries() {
        // Regression: `deck_stats()` used to hand back only a subdeck's own
        // short name (e.g. "Verbs" for "Spanish::Verbs"), so this filter --
        // meant to keep individual entries to top-level decks -- was a
        // no-op, and `Reveal` on such an entry called `gui_deck_review` with
        // a name AnkiConnect can't resolve, silently failing to open the
        // deck. Once `deck_stats` returns qualified names, a nested deck
        // must be reachable only via its top-level ancestor / "All due".
        let client = FakeClient::new(vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)], vec![]);
        let mut app = App::new(client, Config::default(), std::path::PathBuf::from("/tmp"));
        app.start().unwrap();
        match &app.screen {
            Screen::Picker { entries, .. } => {
                assert!(
                    entries.iter().all(|e| e.label != "Spanish::Verbs  (2 due)"),
                    "nested deck must not get its own picker entry: {entries:?}"
                );
                assert!(entries.iter().any(|e| e.label.starts_with("Spanish  (")));
            }
            other => panic!("expected picker, got {other:?}"),
        }
    }

    #[test]
    fn down_arrow_and_j_move_the_picker_selection() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut app = app_with(vec![some_card(1)]); // entries: ["All due", "Spanish"]
        assert!(matches!(app.screen, Screen::Picker { selected: 0, .. }));

        // Full path: keymap resolves the key, then handle() dispatches it.
        let down = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(app.config_keymap_action(down), Some(Action::ScrollDown));
        app.handle(app.config_keymap_action(down).unwrap()).unwrap();
        assert!(matches!(app.screen, Screen::Picker { selected: 1, .. }));

        let up = KeyEvent::new(KeyCode::Up, KeyModifiers::NONE);
        assert_eq!(app.config_keymap_action(up), Some(Action::ScrollUp));
        app.handle(Action::ScrollUp).unwrap();
        assert!(matches!(app.screen, Screen::Picker { selected: 0, .. }));

        let j = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE);
        assert_eq!(app.config_keymap_action(j), Some(Action::ScrollDown));
    }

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
            Screen::Done { reviewed } => assert_eq!(reviewed, 1),
            other => panic!("expected done, got {other:?}"),
        }
    }

    #[test]
    fn start_with_no_due_decks_goes_to_done() {
        // deck present but nothing due (all counts zero)
        let client = FakeClient::new(vec![deck("Spanish", 0)], vec![]);
        let mut app = App::new(client, Config::default(), std::path::PathBuf::from("/tmp"));
        app.start().unwrap();
        match app.screen {
            Screen::Done { reviewed } => assert_eq!(reviewed, 0),
            ref other => panic!("expected Done, got {other:?}"),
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

    use crate::app::fake::some_type_card;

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

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }

    fn enter_type_front(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
        let mut app = app_with(queue);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // select deck -> type-card front
        app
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
}
