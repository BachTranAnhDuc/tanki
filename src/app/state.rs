use crate::anki::{AnkiClient, CurrentCard};
use crate::app::deck_tree::{parent_path, DeckRow, DeckTree};
use crate::config::{Action, Config};
use crate::error::Result;
use crate::media::AudioPlayer;
use crate::render::typeans::{self, CompareOpts, TypeComparison};
use crate::render::{render_side, ClassMap, Highlighter, RenderedSide, Theme};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Side {
    Front,
    Back,
}

/// Picker rows are the tree's visible rows offset by one: index 0 is the
/// synthetic "All due" entry, which belongs to no deck.
fn row_at(rows: &[DeckRow], selected: usize) -> Option<&DeckRow> {
    selected.checked_sub(1).and_then(|i| rows.get(i))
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
    highlighter: Highlighter,
    classes: ClassMap,
    audio: AudioPlayer,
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
    pub scroll: u16,
    /// Tree shape and selection to restore when returning to the picker: the
    /// expanded paths plus the selected row index.
    saved_picker: Option<(Vec<String>, usize)>,
    pub image: Option<ratatui_image::protocol::StatefulProtocol>,
    /// Protocol and pixel size of the image currently held in `image`, for the
    /// image pane's frame. Kept in lockstep with `image`: a label without an
    /// image would render a claim about a picture that is not there.
    pub image_label: Option<String>,
    pub picker: Option<ratatui_image::picker::Picker>,
}

impl<C: AnkiClient> App<C> {
    /// Fails when `[styles.*]` in the config names a colour that cannot be
    /// parsed: a mis-typed theme colour must be loud at startup rather than
    /// silently ignored on every card.
    pub fn new(client: C, config: Config, media_dir: PathBuf) -> Result<App<C>> {
        let highlighter = Highlighter::new(&config.default_code_language);
        let theme = Theme::default();
        let classes = ClassMap::new(&theme, &config.styles)?;
        Ok(App {
            client,
            config,
            media_dir,
            theme,
            highlighter,
            classes,
            audio: AudioPlayer::new(),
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
            saved_picker: None,
            image: None,
            image_label: None,
            picker: None,
        })
    }

    pub fn should_quit(&self) -> bool {
        self.quit
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Config's image-pane width share, for `ui::draw`'s horizontal split.
    /// `draw` has no `Config`, and the clamp lives with the layout code that
    /// knows what a usable pane is.
    pub fn image_width_percent(&self) -> u16 {
        self.config.image_width_percent
    }

    pub fn config_keymap_action(&self, key: crossterm::event::KeyEvent) -> Option<Action> {
        self.config.keys.action_for(key)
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

    fn handle_picker(&mut self, action: Action) -> Result<()> {
        // The tree borrow must end before `advance_deck_or_finish` takes all of
        // `self`, so selection/expansion is resolved first and the deck queue
        // handed out as a value.
        let queue = {
            let Screen::Picker { tree, selected } = &mut self.screen else {
                return Ok(());
            };
            let rows = tree.visible_rows();
            match action {
                Action::ScrollDown => {
                    // `rows.len()` is the last index of the combined list: one
                    // synthetic "All due" row plus every visible deck row.
                    *selected = (*selected + 1).min(rows.len());
                    None
                }
                Action::ScrollUp => {
                    *selected = selected.saturating_sub(1);
                    None
                }
                Action::Expand => {
                    if let Some(row) = row_at(&rows, *selected) {
                        // Expanding only appends rows below the selection, so
                        // the selected index still names the same deck.
                        if row.has_children && !row.expanded {
                            tree.set_expanded(&row.path, true);
                        }
                    }
                    None
                }
                Action::Collapse => {
                    if let Some(row) = row_at(&rows, *selected) {
                        if row.expanded {
                            tree.set_expanded(&row.path, false);
                        } else if let Some(parent) = parent_path(&row.path) {
                            // Already closed (or a leaf): step up, re-anchoring
                            // by path because the row indices have shifted.
                            let parent = parent.to_string();
                            if let Some(i) =
                                tree.visible_rows().iter().position(|r| r.path == parent)
                            {
                                *selected = i + 1;
                            }
                        }
                    }
                    None
                }
                Action::Reveal => {
                    // Remember the shape so `Back` can restore it after the
                    // rebuild that refreshes due counts.
                    self.saved_picker = Some((tree.expanded_paths(), *selected));
                    let row = row_at(&rows, *selected);
                    // "All due" has no row of its own; sum the visible roots.
                    let roots = || rows.iter().filter(|r| r.depth == 0);
                    let total = match row {
                        Some(row) => row.due,
                        None => roots().map(|r| r.due).sum(),
                    };
                    let (qn, ql, qr) = match row {
                        Some(row) => (row.new, row.learn, row.review),
                        None => (
                            roots().map(|r| r.new).sum(),
                            roots().map(|r| r.learn).sum(),
                            roots().map(|r| r.review).sum(),
                        ),
                    };
                    let queue = Some(match row {
                        // Anki's `guiDeckReview` recurses into subdecks itself,
                        // so one qualified path covers the selected subtree.
                        Some(row) => vec![row.path.clone()],
                        None => tree.root_paths(),
                    });
                    self.session_total = total;
                    self.queue_new = qn;
                    self.queue_learn = ql;
                    self.queue_review = qr;
                    queue
                }
                _ => None,
            }
        };
        if let Some(mut queue) = queue {
            queue.reverse(); // popped from the back
            self.deck_queue = queue;
            self.started = std::time::Instant::now();
            self.reviewed = 0;
            self.grades = [0; 4];
            self.last_ease = None;
            self.advance_deck_or_finish()?;
        }
        Ok(())
    }

    /// Drops everything the card on screen owns: its audio, its image, the
    /// rest of the deck queue, and Anki's own reviewer. Both ways out of a
    /// session go through here -- `esc` back to the picker and `r` to retry --
    /// so neither can leave a clip playing behind the next screen or the
    /// desktop UI parked on a card nobody is looking at.
    fn leave_card(&mut self) {
        self.audio.stop();
        self.image = None;
        self.image_label = None;
        self.scroll = 0;
        self.deck_queue.clear();
        // Best-effort: leaving Anki's own reviewer keeps the desktop UI in step,
        // but failing to is no reason to trap the reviewer on this card.
        let _ = self.client.gui_deck_browser();
    }

    /// Abandons the current card and rebuilds the picker. Counts are refetched,
    /// because grading has changed them, but the tree's expanded shape and
    /// selection are restored so the reviewer keeps their place in a 100-deck
    /// hierarchy.
    fn return_to_picker(&mut self) -> Result<()> {
        self.leave_card();

        let stats = self.client.deck_stats()?;
        let mut tree = DeckTree::build(&stats);
        if tree.is_empty() {
            self.screen = self.done_screen();
            return Ok(());
        }
        let (expanded, selected) = self.saved_picker.take().unwrap_or_default();
        for path in expanded {
            tree.set_expanded(&path, true);
        }
        let selected = selected.min(tree.visible_rows().len());
        self.screen = Screen::Picker { tree, selected };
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
        self.screen = self.done_screen();
        Ok(())
    }

    fn enter_front(&mut self, card: CurrentCard) {
        // Fix B: always stop any clip from the previous card before this
        // one's audio (if any) starts -- `play_all` no-ops when the new
        // side has no audio, so without this a previous clip would keep
        // playing over a silent card.
        self.audio.stop();
        self.scroll = 0;
        let (front_html, type_answer) = build_type_answer(&card, || {
            self.client
                .cards_info(&[card.card_id])
                .ok()
                .and_then(|v| v.first().map(|c| c.ord))
        });
        let front = render_side(&front_html, &self.theme, &self.highlighter, &self.classes);
        if self.config.autoplay {
            self.audio.play_all(&self.media_dir, &front.audio);
        }
        self.image = None;
        self.image_label = None;
        if let (Some(picker), Some(file)) = (self.picker.as_mut(), front.images.first()) {
            if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                let label = image_pane_label(picker, &img);
                self.image = Some(picker.new_resize_protocol(img));
                self.image_label = Some(label);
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
            // Tree navigation belongs to the picker; a stray `l`/`h` mid-review
            // must do nothing rather than scroll or grade.
            Action::Expand | Action::Collapse => {}
            Action::Back => self.return_to_picker()?,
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

            let back = render_side(&answer_html, &self.theme, &self.highlighter, &self.classes);
            self.image = None;
            self.image_label = None;
            if let (Some(picker), Some(file)) = (self.picker.as_mut(), back.images.first()) {
                if let Ok(img) = crate::media::load_image(&self.media_dir, file) {
                    let label = image_pane_label(picker, &img);
                    self.image = Some(picker.new_resize_protocol(img));
                    self.image_label = Some(label);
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
        if let Some(slot) = self.grades.get_mut((ease as usize).saturating_sub(1)) {
            *slot += 1;
            // Remembered inside the same guard that booked the count, so `u`
            // can only ever take back a grade that was actually tallied.
            self.last_ease = Some(ease);
        }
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
    /// reveals; `up`/`down` scroll the body; `esc` leaves for the picker,
    /// since every configured binding is captured as text here.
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
            KeyCode::Esc => self.return_to_picker()?,
            _ => {}
        }
        Ok(())
    }
}

/// Inspects a card's question for a `[[type:Field]]` token and builds the
/// type state. Returns the HTML to render the front from (token stripped
/// for type cards, unchanged otherwise) and the optional state.
///
/// `ord` is evaluated lazily and only for `[[type:cloze:Field]]` cards: it
/// costs an AnkiConnect `cardsInfo` round-trip, which non-cloze cards must
/// not pay. `None` from it means the ordinal could not be resolved, which
/// degrades this one card to a plain reveal rather than failing the session.
fn build_type_answer(
    card: &CurrentCard,
    ord: impl FnOnce() -> Option<u32>,
) -> (String, Option<TypeAnswerState>) {
    let Some((tf, stripped)) = typeans::parse_type_field(&card.question) else {
        return (card.question.clone(), None);
    };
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
        return (stripped, Some(unsupported(note)));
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
    (stripped, Some(state))
}

/// `m:ss`. Sessions run minutes, not hours, so no hour field.
pub fn format_elapsed(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// `"kitty · 480×320"`: the graphics protocol in play plus the pixel size of
/// the decoded image, measured before the protocol resizes it for the cell
/// grid. For an SVG that is the size `media::images` rasterized it at, not
/// the `width`/`height` the file declares -- a vector file has no pixels of
/// its own, and the raster is what actually reaches the terminal.
/// `ProtocolType` has no `Display`, so its `Debug` name is lowercased.
fn image_pane_label(picker: &ratatui_image::picker::Picker, img: &image::DynamicImage) -> String {
    let protocol = format!("{:?}", picker.protocol_type()).to_lowercase();
    format!("{protocol} \u{b7} {}\u{d7}{}", img.width(), img.height())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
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

    #[test]
    fn image_pane_label_names_the_protocol_and_the_pixel_size() {
        let picker = ratatui_image::picker::Picker::halfblocks();
        let img = image::DynamicImage::new_rgb8(480, 320);
        assert_eq!(
            image_pane_label(&picker, &img),
            "halfblocks \u{b7} 480\u{d7}320"
        );
    }

    fn app_with(queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
        app_with_decks(vec![deck("Spanish", 3)], queue)
    }

    fn app_with_decks(decks: Vec<DeckStat>, queue: Vec<Option<CurrentCard>>) -> App<FakeClient> {
        let client = FakeClient::new(decks, queue);
        let mut app = App::new(client, Config::default(), std::path::PathBuf::from("/tmp"))
            .expect("default config has no style overrides to reject");
        app.start().unwrap();
        app
    }

    fn picker_rows(app: &App<FakeClient>) -> Vec<DeckRow> {
        match &app.screen {
            Screen::Picker { tree, .. } => tree.visible_rows(),
            other => panic!("expected picker, got {other:?}"),
        }
    }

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
    fn nested_decks_are_hidden_until_expanded() {
        let mut app = app_with_decks(vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)], vec![]);
        let rows = picker_rows(&app);
        assert_eq!(rows.len(), 1, "collapsed tree shows only the parent");
        assert!(rows[0].has_children);

        app.handle(Action::ScrollDown).unwrap(); // select "Spanish"
        app.handle(Action::Expand).unwrap();
        let rows = picker_rows(&app);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].path, "Spanish::Verbs");
        assert_eq!(rows[1].depth, 1);

        app.handle(Action::Collapse).unwrap();
        assert_eq!(picker_rows(&app).len(), 1, "collapse closes the subtree");
    }

    #[test]
    fn collapse_on_a_leaf_steps_up_to_its_parent() {
        let mut app = app_with_decks(vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)], vec![]);
        app.handle(Action::ScrollDown).unwrap(); // "Spanish" (row index 1)
        app.handle(Action::Expand).unwrap();
        app.handle(Action::ScrollDown).unwrap(); // "Spanish::Verbs" (index 2)
        assert!(matches!(app.screen, Screen::Picker { selected: 2, .. }));
        app.handle(Action::Collapse).unwrap();
        assert!(
            matches!(app.screen, Screen::Picker { selected: 1, .. }),
            "a leaf has nothing to close, so selection walks up"
        );
    }

    #[test]
    fn selecting_a_nested_deck_reviews_exactly_that_path() {
        let mut app = app_with_decks(
            vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)],
            vec![some_card(1)],
        );
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Expand).unwrap();
        app.handle(Action::ScrollDown).unwrap(); // the nested row
        app.handle(Action::Reveal).unwrap();
        // Anki recurses into subdecks itself, so exactly one qualified name
        // is handed to `guiDeckReview`.
        assert_eq!(
            *app.client.reviews_started.borrow(),
            vec!["Spanish::Verbs".to_string()]
        );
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
            Screen::Done { reviewed, .. } => assert_eq!(reviewed, 1),
            other => panic!("expected done, got {other:?}"),
        }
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
    fn back_from_review_returns_to_the_picker_and_leaves_ankis_reviewer() {
        let mut app = app_with_decks(
            vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)],
            vec![some_card(1), some_card(2)],
        );
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Expand).unwrap();
        app.handle(Action::ScrollDown).unwrap(); // "Spanish::Verbs"
        app.handle(Action::Reveal).unwrap();
        assert!(matches!(app.screen, Screen::Review { .. }));

        app.handle(Action::Back).unwrap();
        match &app.screen {
            Screen::Picker { tree, selected } => {
                // The expanded shape and the selected row both survive the
                // rebuild that refreshes due counts.
                assert_eq!(tree.expanded_paths(), vec!["Spanish".to_string()]);
                assert_eq!(*selected, 2);
            }
            other => panic!("expected picker, got {other:?}"),
        }
        assert_eq!(*app.client.deck_browser_calls.borrow(), 1);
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

    #[test]
    fn back_from_done_returns_to_the_picker() {
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap(); // front
        app.handle(Action::Reveal).unwrap(); // back
        app.handle(Action::Grade(3)).unwrap(); // queue exhausted -> Done
        assert!(matches!(app.screen, Screen::Done { .. }));
        app.handle(Action::Back).unwrap();
        assert!(matches!(app.screen, Screen::Picker { .. }));
    }

    #[test]
    fn back_with_nothing_left_due_lands_on_done() {
        let mut app = app_with(vec![some_card(1)]);
        app.handle(Action::ScrollDown).unwrap();
        app.handle(Action::Reveal).unwrap();
        // Emptying the deck stats mimics finishing everything while reviewing.
        app.client.decks.clear();
        app.handle(Action::Back).unwrap();
        assert!(matches!(app.screen, Screen::Done { .. }));
    }

    #[test]
    fn session_total_is_captured_from_the_selected_row() {
        // Two roots with different counts: if the selected-row arm and the
        // "All due" sum arm were swapped, `session_total` would read 12 and
        // the queue split (3, 4, 5) instead of Spanish's own numbers.
        let decks = vec![
            DeckStat {
                deck_id: 1,
                name: "Spanish".into(),
                new_count: 1,
                learn_count: 1,
                review_count: 1,
            },
            DeckStat {
                deck_id: 2,
                name: "Zulu".into(),
                new_count: 2,
                learn_count: 3,
                review_count: 4,
            },
        ];
        let mut a = App::new(
            FakeClient::new(decks, vec![some_card(1)]),
            Config::default(),
            std::path::PathBuf::from("/tmp"),
        )
        .unwrap();
        a.start().unwrap();
        a.handle(Action::ScrollDown).unwrap(); // move off "All due" onto Spanish
        a.handle(Action::Reveal).unwrap(); // enter the deck
        assert_eq!(a.session_total, 3, "3 due in Spanish at entry");
        assert_eq!((a.queue_new, a.queue_learn, a.queue_review), (1, 1, 1));
    }

    #[test]
    fn session_total_survives_a_trip_back_to_the_picker() {
        // design.md:129 asks for both halves: captured on entry *and* it
        // survives `esc`. `return_to_picker` refetches the deck stats and
        // rebuilds the tree, so a rebuild that also cleared the entry
        // snapshot would leave the very next card's progress row reading
        // `0` with no denominator and its queue split all zeroes.
        let mut a = app_with_decks(
            vec![deck("Spanish", 3), deck("Zulu", 9)],
            vec![some_card(1), some_card(2)],
        );
        a.handle(Action::ScrollDown).unwrap(); // off "All due" onto Spanish
        a.handle(Action::Reveal).unwrap();
        assert_eq!(a.session_total, 3, "3 due in Spanish at entry");
        assert_eq!((a.queue_new, a.queue_learn, a.queue_review), (0, 0, 3));

        a.handle(Action::Back).unwrap();
        assert!(
            matches!(a.screen, Screen::Picker { .. }),
            "esc must reach the picker"
        );
        assert_eq!(a.session_total, 3, "entry snapshot lost on the way back");
        assert_eq!(
            (a.queue_new, a.queue_learn, a.queue_review),
            (0, 0, 3),
            "entry queue split lost on the way back"
        );
    }

    #[test]
    fn all_due_sums_the_session_total_and_queue_split() {
        let decks = vec![
            DeckStat {
                deck_id: 1,
                name: "Spanish".into(),
                new_count: 1,
                learn_count: 1,
                review_count: 1,
            },
            DeckStat {
                deck_id: 2,
                name: "Zulu".into(),
                new_count: 2,
                learn_count: 3,
                review_count: 4,
            },
        ];
        let mut a = App::new(
            FakeClient::new(decks, vec![some_card(1)]),
            Config::default(),
            std::path::PathBuf::from("/tmp"),
        )
        .unwrap();
        a.start().unwrap();
        a.handle(Action::Reveal).unwrap(); // "All due" is row 0
        assert_eq!(a.session_total, 12, "3 + 9 due across both roots");
        assert_eq!((a.queue_new, a.queue_learn, a.queue_review), (3, 4, 5));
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
    /// abandoning a card: the clip must stop, the image pane must go, and
    /// Anki's own reviewer must be left behind -- the same teardown `esc`
    /// does.
    #[test]
    fn replay_tears_down_the_abandoned_card() {
        let mut a = app_with(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // enter review
        a.image_label = Some("halfblocks \u{b7} 8\u{d7}8".into());
        a.screen = Screen::Error {
            message: "boom".into(),
        };
        let browsed = *a.client.deck_browser_calls.borrow();
        a.handle(Action::Replay).unwrap();
        assert!(
            matches!(a.screen, Screen::Picker { .. }),
            "retry must reach the picker"
        );
        assert!(a.image_label.is_none(), "image pane survived the retry");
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

    #[test]
    fn retry_drops_the_abandoned_session_tree_shape() {
        // `esc` restores the shape it left, but `r` abandons the session that
        // shape belongs to. A retry that finds nothing due stays on Done, and
        // if the saved shape outlived it the next `esc` would reopen and
        // re-select around a session that ended two screens ago.
        let mut a = app_with_decks(
            vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)],
            vec![some_card(1)],
        );
        a.handle(Action::ScrollDown).unwrap(); // "Spanish"
        a.handle(Action::Expand).unwrap();
        a.handle(Action::ScrollDown).unwrap(); // "Spanish::Verbs"
        a.handle(Action::Reveal).unwrap(); // enter -> saves (expanded, 2)
        a.screen = Screen::Error {
            message: "boom".into(),
        };
        a.client.decks.clear();
        a.handle(Action::Replay).unwrap();
        assert!(matches!(a.screen, Screen::Done { .. }));

        a.client.decks = vec![deck("Spanish", 3), deck("Spanish::Verbs", 2)];
        a.handle(Action::Back).unwrap();
        match &a.screen {
            Screen::Picker { tree, selected } => {
                assert_eq!(
                    tree.visible_rows().len(),
                    1,
                    "the abandoned session's expansion was restored"
                );
                assert_eq!(
                    *selected, 0,
                    "the abandoned session's selection was restored"
                );
            }
            other => panic!("expected picker, got {other:?}"),
        }
    }
}
