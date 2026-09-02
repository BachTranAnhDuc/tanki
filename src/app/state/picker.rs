//! Picker navigation and the deck-queue transitions into and out of a
//! session.

use crate::anki::AnkiClient;
use crate::app::deck_tree::{parent_path, DeckRow, DeckTree};
use crate::app::state::{App, Screen};
use crate::config::Action;
use crate::error::Result;

/// Picker rows are the tree's visible rows offset by one: index 0 is the
/// synthetic "All due" entry, which belongs to no deck.
fn row_at(rows: &[DeckRow], selected: usize) -> Option<&DeckRow> {
    selected.checked_sub(1).and_then(|i| rows.get(i))
}

impl<C: AnkiClient> App<C> {
    pub(super) fn handle_picker(&mut self, action: Action) -> Result<()> {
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

    /// Abandons the current card and rebuilds the picker. Counts are refetched,
    /// because grading has changed them, but the tree's expanded shape and
    /// selection are restored so the reviewer keeps their place in a 100-deck
    /// hierarchy.
    pub(super) fn return_to_picker(&mut self) -> Result<()> {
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
    pub(super) fn advance_deck_or_finish(&mut self) -> Result<()> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{app_with, app_with_decks, deck, picker_rows, some_card, FakeClient};
    use crate::config::Config;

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
