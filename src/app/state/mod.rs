//! The reviewer's state: the data model (`Side`, `TypeAnswerState`,
//! `Screen`, `App`), its construction, and the `handle` dispatch that sends
//! an action to the screen currently showing.
//!
//! The three handler files are children of this module rather than siblings
//! under `app/` because Rust visibility extends to descendants: `App`'s 11
//! private fields stay private to `state` while `picker`, `review` and
//! `typing` mutate them freely. As siblings they would have had to open
//! those fields to `deck_tree` and `fake` as well.

use crate::anki::{AnkiClient, CurrentCard};
use crate::app::deck_tree::DeckTree;
use crate::config::{Action, Config};
use crate::error::Result;
use crate::render::typeans::TypeComparison;
use crate::render::{ClassMap, Highlighter, RenderedSide, Theme, ThemeSource};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;

mod picker;
mod review;
mod typing;

#[derive(Debug, Clone, PartialEq)]
pub enum Side {
    Front,
    Back,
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

impl TypeAnswerState {
    /// Whether the typed answer was right. `None` when there is nothing to
    /// say: the card is unanswered, cannot be checked, or was turned over
    /// without typing anything.
    pub fn matched(&self) -> Option<bool> {
        let checked = self.unsupported.is_none() && !self.input.trim().is_empty();
        let comparison = self.comparison.as_ref().filter(|_| checked)?;
        Some(comparison.exact)
    }
}

// `Review`'s payload (CurrentCard + rendered sides) is legitimately larger
// than the other variants; that's the fixed interface shape later tasks bind
// to, so we accept the size difference rather than add Box indirection here.
#[allow(clippy::large_enum_variant)]
pub enum Screen {
    Picker {
        tree: DeckTree,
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
        elapsed: String,
        grades: [u32; 4],
    },
    Error {
        message: String,
    },
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Screen::Picker { tree, selected } => {
                write!(
                    f,
                    "Picker({} rows, sel={selected})",
                    tree.visible_rows().len()
                )
            }
            Screen::Review { card, side, .. } => {
                write!(f, "Review(card={}, {side:?})", card.card_id)
            }
            Screen::Done { reviewed, .. } => write!(f, "Done({reviewed})"),
            Screen::Error { message } => write!(f, "Error({message})"),
        }
    }
}

pub struct App<C: AnkiClient> {
    client: C,
    config: Config,
    media_dir: PathBuf,
    theme: Theme,
    /// Where `theme` came from, and what to ask when Omarchy may have moved on.
    theme_source: ThemeSource,
    highlighter: Highlighter,
    classes: ClassMap,
    deck_queue: Vec<String>,
    quit: bool,
    pub screen: Screen,
    pub reviewed: u32,
    /// Cards due in the chosen subtree when the session started, from the
    /// `DeckStat` rows the picker already fetched. `0` means unknown (the
    /// synthetic "All due" row across a rebuilt tree), and the UI must then
    /// show `reviewed` alone rather than `n/0`.
    pub session_total: u32,
    /// The chosen subtree's new / learning / review split at entry, from the
    /// same `DeckStat` rows `session_total` is summed from. Shown in the
    /// review status bar so the queue mix stays visible while grading.
    pub queue_new: u32,
    pub queue_learn: u32,
    pub queue_review: u32,
    pub started: std::time::Instant,
    /// Grade tallies indexed `ease - 1`, for the session summary.
    pub grades: [u32; 4],
    /// Ease of the grade this session recorded last, so `u` can take it back
    /// out of the tally. `None` once there is nothing of ours left to undo:
    /// `guiUndo` reaches Anki's whole history, so a stray `u` may undo
    /// something we never counted, and decrementing then would report a
    /// session shorter than it was.
    last_ease: Option<u8>,
    /// Rows of the card scrolled past. The drawing brings it back when it goes
    /// beyond the end, which only the drawing knows.
    pub scroll: u16,
    /// Rows a page key moves: half of what the card shows, as last drawn.
    pub half_page: u16,
    /// Set by typing and cleared by scrolling: the next frame moves `scroll`
    /// just far enough to show the input, which sits in the card's text and
    /// can be below what fits. Only the drawing knows where that is.
    pub follow_input: bool,
    /// Whether the hint on this card's front is open.
    hint_open: bool,
    /// Tree shape and selection to restore when returning to the picker: the
    /// expanded paths plus the selected row index.
    saved_picker: Option<(Vec<String>, usize)>,
    pub image: Option<ratatui_image::protocol::StatefulProtocol>,
    pub picker: Option<ratatui_image::picker::Picker>,
}

impl<C: AnkiClient> App<C> {
    /// An app whose `omarchy` theme has no Omarchy to follow, so it is
    /// catppuccin: the same on every machine, which is what tests need.
    /// `run` uses [`App::with_omarchy`].
    ///
    /// Fails when `theme` names no built-in theme, or when `[styles.*]` in the
    /// config names a colour that cannot be parsed: a mis-typed theme or
    /// colour must be loud at startup rather than silently ignored on every
    /// card.
    pub fn new(client: C, config: Config, media_dir: PathBuf) -> Result<App<C>> {
        App::with_omarchy(client, config, media_dir, None, true)
    }

    /// [`App::new`] with `theme = "omarchy"` following the theme Omarchy has
    /// selected in `omarchy_dir` (see `render::omarchy::current_dir`), on a
    /// terminal that shows 24-bit colour when `truecolor`.
    pub fn with_omarchy(
        client: C,
        config: Config,
        media_dir: PathBuf,
        omarchy_dir: Option<PathBuf>,
        truecolor: bool,
    ) -> Result<App<C>> {
        let (theme_source, theme) = ThemeSource::new(&config.theme, truecolor, omarchy_dir)?;
        let highlighter = Highlighter::new(&config.default_code_language, &theme);
        let classes = ClassMap::new(&theme, &config.styles)?;
        Ok(App {
            client,
            config,
            media_dir,
            theme,
            theme_source,
            highlighter,
            classes,
            deck_queue: Vec::new(),
            quit: false,
            screen: Screen::Done {
                reviewed: 0,
                elapsed: String::new(),
                grades: [0; 4],
            }, // replaced by start()
            reviewed: 0,
            session_total: 0,
            queue_new: 0,
            queue_learn: 0,
            queue_review: 0,
            started: std::time::Instant::now(),
            grades: [0; 4],
            last_ease: None,
            scroll: 0,
            half_page: 1,
            follow_input: false,
            hint_open: false,
            saved_picker: None,
            image: None,
            picker: None,
        })
    }

    pub fn should_quit(&self) -> bool {
        self.quit
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Re-tints the app when `theme = "omarchy"` and Omarchy has switched to
    /// another theme since the last call; true when it did. The highlighter,
    /// the class map and the card on screen are all built from the theme, so
    /// they are rebuilt with it.
    ///
    /// Fails only if `[styles.*]` stops building, which it cannot after it
    /// built at startup; the caller shows that like any other error.
    pub fn refresh_theme(&mut self) -> Result<bool> {
        let Some(theme) = self.theme_source.poll() else {
            return Ok(false);
        };
        self.classes = ClassMap::new(&theme, &self.config.styles)?;
        self.highlighter = Highlighter::new(&self.config.default_code_language, &theme);
        self.theme = theme;
        self.recolour_card();
        Ok(true)
    }

    /// Config's share of the card for a picture, for `ui::review`'s horizontal
    /// split.
    /// `draw` has no `Config`, and the clamp lives with the layout code that
    /// knows what a usable pane is.
    pub fn image_width_percent(&self) -> u16 {
        self.config.image_width_percent
    }

    /// The fake a test scripted, to see what was asked of it.
    #[cfg(test)]
    pub fn client(&self) -> &C {
        &self.client
    }

    /// Everything a key press can do. `ctrl-c` quits from anywhere, even
    /// where every printable key is an answer being typed; the configured
    /// keymap applies everywhere else.
    pub fn on_key(&mut self, key: KeyEvent) -> Result<()> {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.handle(Action::Quit)
        } else if self.is_typing() {
            self.type_key(key)
        } else if let Some(action) = self.config.keys.action_for(key) {
            self.handle(action)
        } else {
            Ok(())
        }
    }

    pub fn start(&mut self) -> Result<()> {
        let stats = self.client.deck_stats()?;
        let tree = DeckTree::build(&stats);
        if tree.is_empty() {
            // Nothing due anywhere: an empty picker has no row to act on, so
            // land directly on a coherent terminal state instead.
            self.screen = self.done_screen();
            return Ok(());
        }
        self.screen = Screen::Picker { tree, selected: 0 };
        Ok(())
    }

    pub fn handle(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Quit => self.quit = true,
            _ => match &self.screen {
                Screen::Picker { .. } => self.handle_picker(action)?,
                Screen::Review { .. } => self.handle_review(action)?,
                Screen::Done { .. } | Screen::Error { .. } => match action {
                    // Finishing a deck should not be a dead end: `esc` goes
                    // back to the picker to choose another.
                    Action::Back => self.return_to_picker()?,
                    // `r` re-asks Anki: the fix for a failed action is
                    // usually on the Anki side, and a finished session's
                    // counts are stale the moment another client grades.
                    // The card being abandoned is torn down first, exactly as
                    // `esc` does -- an error can be raised mid-review, with a
                    // clip playing and Anki parked in its own reviewer, and a
                    // retry must not carry either of them onto the next
                    // screen. Unlike `esc` it rebuilds the tree from scratch:
                    // the saved shape belongs to the session being abandoned.
                    // A retry that fails again propagates, and the event
                    // loop turns that into a fresh `Error` with the new
                    // message -- the reviewer stays here and can press `r`
                    // again.
                    Action::Replay => {
                        self.leave_card();
                        // The session ends here, so its counters and its
                        // clock end with it. `start()` can land straight back
                        // on `Screen::Done` when nothing is due, and
                        // `done_screen()` reads a clock that has been running
                        // behind the finished screen the whole time: without
                        // this, finishing at 6:12 and pressing `r` ten
                        // minutes later reports the same cards at 16:12.
                        self.reviewed = 0;
                        self.grades = [0; 4];
                        self.last_ease = None;
                        self.started = std::time::Instant::now();
                        // The saved tree shape belongs to that session too,
                        // so a later `esc` must not restore it.
                        self.saved_picker = None;
                        self.start()?
                    }
                    Action::Reveal => self.quit = true,
                    _ => {}
                },
            },
        }
        Ok(())
    }

    pub fn elapsed(&self) -> String {
        format_elapsed(self.started.elapsed().as_secs())
    }

    /// One construction site for the terminal screen, so every path into Done
    /// carries the same session summary.
    fn done_screen(&self) -> Screen {
        Screen::Done {
            reviewed: self.reviewed,
            elapsed: self.elapsed(),
            grades: self.grades,
        }
    }
}

/// `m:ss`. Sessions run minutes, not hours, so no hour field.
pub fn format_elapsed(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{app_with, app_with_decks, deck, picker_rows, some_card, FakeClient};

    #[test]
    fn start_lands_on_picker_with_all_due_and_top_level_rows() {
        let app = app_with(vec![]);
        let rows = picker_rows(&app);
        // Row 0 of the drawn list is the synthetic "All due" entry, which is
        // not part of the tree; the tree itself starts at the top-level decks.
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].leaf, "Spanish");
        assert_eq!(rows[0].depth, 0);
        assert!(!rows[0].has_children);
    }

    #[test]
    fn a_misspelled_theme_aborts_startup_and_names_the_valid_ones() {
        let config = Config {
            theme: "solarised".into(),
            ..Config::default()
        };
        let client = FakeClient::new(vec![], vec![]);
        let err = match App::new(client, config, PathBuf::new()) {
            Ok(_) => panic!("a bad theme must not start the app"),
            Err(e) => e.to_string(),
        };
        assert!(
            err.contains("solarised") && err.contains("catppuccin") && err.contains("omarchy"),
            "{err}"
        );
    }

    #[test]
    fn switching_omarchy_themes_retints_the_theme_highlighter_and_classes_together() {
        use crate::render::omarchy::fixture::Current;
        use ratatui::style::Color;
        const KANAGAWA: &str = include_str!("../../render/palettes/kanagawa.toml");
        const TOKYO_NIGHT: &str = include_str!("../../render/palettes/tokyo-night.toml");

        let omarchy = Current::with_palette("kanagawa", KANAGAWA);
        omarchy.set_generation("1");
        let mut a = App::with_omarchy(
            FakeClient::new(vec![], vec![]),
            Config::default(), // theme = "omarchy"
            PathBuf::new(),
            Some(omarchy.path().to_path_buf()),
            true,
        )
        .unwrap();
        assert_eq!(a.theme().accent.fg, Some(Color::Rgb(0xdc, 0xd7, 0xba)));
        assert!(!a.refresh_theme().unwrap(), "nothing has switched yet");

        omarchy.set_generation("2");
        omarchy.set_palette(TOKYO_NIGHT);
        omarchy.select("tokyonight-walls");
        assert!(a.refresh_theme().unwrap());
        assert_eq!(a.theme().accent.fg, Some(Color::Rgb(0x7a, 0xa2, 0xf7)));
        assert!(!a.refresh_theme().unwrap(), "reported once");

        // The class map is built from the theme, so it moved with it.
        let cloze = a.classes.rule_for("cloze").expect("cloze has a rule");
        assert_eq!(cloze.style.fg, a.theme().cloze.fg);
    }

    #[test]
    fn a_theme_named_in_the_config_ignores_omarchy_switches() {
        use crate::render::omarchy::fixture::Current;

        let omarchy = Current::with_theme("kanagawa");
        omarchy.set_generation("1");
        let mut a = App::with_omarchy(
            FakeClient::new(vec![], vec![]),
            Config {
                theme: "catppuccin".into(),
                ..Config::default()
            },
            PathBuf::new(),
            Some(omarchy.path().to_path_buf()),
            true,
        )
        .unwrap();
        omarchy.set_generation("2");
        omarchy.select("tokyo-night");
        assert!(!a.refresh_theme().unwrap());
    }

    #[test]
    fn start_with_no_due_decks_goes_to_done() {
        // deck present but nothing due (all counts zero)
        let app = app_with_decks(vec![deck("Spanish", 0)], vec![]);
        match app.screen {
            Screen::Done { reviewed, .. } => assert_eq!(reviewed, 0),
            ref other => panic!("expected Done, got {other:?}"),
        }
    }

    #[test]
    fn elapsed_formats_as_minutes_and_padded_seconds() {
        assert_eq!(format_elapsed(0), "0:00");
        assert_eq!(format_elapsed(9), "0:09");
        assert_eq!(format_elapsed(59), "0:59");
        assert_eq!(format_elapsed(60), "1:00");
        assert_eq!(format_elapsed(671), "11:11");
    }

    #[test]
    fn done_screen_carries_the_session_summary() {
        let decks = vec![DeckStat {
            deck_id: 1,
            name: "Spanish".into(),
            new_count: 0,
            learn_count: 0,
            review_count: 1,
        }];
        let mut a = App::new(
            FakeClient::new(decks, vec![some_card(1), None]),
            Config::default(),
            std::path::PathBuf::from("/tmp"),
        )
        .unwrap();
        a.start().unwrap();
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Grade(4)).unwrap(); // easy; queue then runs dry -> Done
        match &a.screen {
            Screen::Done {
                reviewed, grades, ..
            } => {
                assert_eq!(*reviewed, 1);
                assert_eq!(*grades, [0, 0, 0, 1]);
            }
            other => panic!("expected Done, got {other:?}"),
        }
    }
}
