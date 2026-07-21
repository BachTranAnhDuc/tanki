use crate::anki::{AnkiClient, CurrentCard, DeckStat};
use crate::config::{Action, Config};
use crate::error::Result;
use crate::media::AudioPlayer;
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
            if let Some(card) = self.client.gui_current_card()? {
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
        self.scroll = 0;
        let front = render_side(&card.question, &self.theme, &self.highlighter);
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
            Action::Reveal => self.reveal()?,
            Action::Grade(ease) => self.grade(ease)?,
            Action::Suspend => {
                if let Screen::Review { card, .. } = &self.screen {
                    let id = card.card_id;
                    self.client.suspend(&[id])?;
                    self.grade_advance()?;
                }
            }
            Action::Undo => {
                self.client.gui_undo()?;
                if let Some(card) = self.client.gui_current_card()? {
                    self.enter_front(card);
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
        }
        Ok(())
    }

    fn grade(&mut self, ease: u8) -> Result<()> {
        if let Screen::Review {
            side: Side::Back, ..
        } = &self.screen
        {
            self.client.gui_answer_card(ease)?;
            self.grade_advance()?;
        }
        Ok(())
    }

    fn grade_advance(&mut self) -> Result<()> {
        self.reviewed += 1;
        if let Some(card) = self.client.gui_current_card()? {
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
    use crate::app::fake::{some_card, FakeClient};
    use crate::config::{Action, Config};

    fn deck(name: &str, review: u32) -> DeckStat {
        DeckStat {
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
}
