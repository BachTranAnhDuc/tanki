use crate::anki::AnkiClient;
use crate::app::{App, Screen, Side, TypeAnswerState};
use crate::render::{DiffKind, DiffSpan, Theme, RULE_SENTINEL};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

/// Splits a review body area into `(text_area, image_area)` when an image
/// pane should be shown. Kept as a standalone helper so layout math is
/// testable independent of `App` state.
pub fn image_area_and_body(area: Rect) -> (Rect, Rect) {
    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);
    (split[0], split[1])
}

/// Fits `" {deck}  —  reviewed {n}   [{hint}]"` into `width`, truncating the
/// deck path from the LEFT with a leading `…`. Deep paths like
/// `Word Skills::02 - SENSES::2.2 - Taste` otherwise push the hint off the
/// right edge, and the deepest segment is the informative one.
fn header_line(deck: &str, reviewed: u32, hint: &str, width: u16) -> String {
    let tail = format!("  \u{2014}  reviewed {reviewed}   [{hint}]");
    let budget = (width as usize).saturating_sub(tail.chars().count() + 1);
    let deck_len = deck.chars().count();
    if deck_len <= budget {
        return format!(" {deck}{tail}");
    }
    // One cell of the budget pays for the leading ellipsis.
    let keep = budget.saturating_sub(1);
    let cut: String = deck.chars().skip(deck_len - keep).collect();
    format!(" \u{2026}{cut}{tail}")
}

/// Splits a `::`-qualified deck path into breadcrumb segments, flagging the
/// last one as the current deck. When the joined form would exceed `width`,
/// leading segments are dropped and replaced by a single `…` segment: the
/// deepest name is the informative one, so truncation eats ancestors first.
pub fn breadcrumb(deck: &str, width: usize) -> Vec<(bool, String)> {
    let parts: Vec<&str> = deck.split("::").collect();
    let sep = 3; // " › "
    let joined = |from: usize| -> usize {
        parts[from..]
            .iter()
            .map(|p| p.chars().count())
            .sum::<usize>()
            + sep * (parts.len() - from).saturating_sub(1)
    };
    let mut from = 0;
    // Keep dropping ancestors while the rest still does not fit, but never
    // drop the deepest segment: an over-long leaf is shown in full and the
    // caller's fill absorbs it.
    while from + 1 < parts.len() && joined(from) + if from > 0 { 1 + sep } else { 0 } > width {
        from += 1;
    }
    let mut out: Vec<(bool, String)> = Vec::with_capacity(parts.len() - from + 1);
    if from > 0 {
        out.push((false, "\u{2026}".to_string()));
    }
    let last = parts.len() - 1;
    for (i, part) in parts.iter().enumerate().skip(from) {
        out.push((i == last, (*part).to_string()));
    }
    out
}

/// Splits a progress track into `(filled, remaining)` cells. `total == 0`
/// means the session total is unknown, which shows as an empty track rather
/// than a full or panicking one.
pub fn progress_cells(done: u32, total: u32, width: u16) -> (u16, u16) {
    if total == 0 {
        return (0, width);
    }
    let done = done.min(total) as u64;
    let filled = ((done * width as u64) / total as u64) as u16;
    (filled, width - filled)
}

/// One row of grade choices: underlined key, coloured label, dim interval.
/// Draws exactly `buttons` entries — Anki's v3 scheduler is usually 4, but a
/// card may offer fewer, and answering a button that does not exist is an
/// error.
pub fn grade_row(buttons: usize, intervals: &[String], theme: &Theme) -> Line<'static> {
    const LABELS: [&str; 4] = ["again", "hard", "good", "easy"];
    let mut spans = vec![Span::raw("  ")];
    for (i, label) in LABELS.iter().take(buttons.min(4)).enumerate() {
        if i > 0 {
            spans.push(Span::raw("    "));
        }
        spans.push(Span::styled(
            (i + 1).to_string(),
            theme.grades[i].add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        ));
        spans.push(Span::raw(" "));
        spans.push(Span::styled((*label).to_string(), theme.grades[i]));
        if let Some(interval) = intervals.get(i) {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(interval.clone(), theme.dim));
        }
    }
    Line::from(spans)
}

/// Replaces each [`RULE_SENTINEL`] line with a rule of the real inner width.
/// `render_side` emits the sentinel because it cannot know how wide the body
/// will be drawn, and the width changes on every terminal resize.
fn expand_rules(text: Text<'static>, width: u16) -> Text<'static> {
    let lines = text
        .lines
        .into_iter()
        .map(|line| {
            let is_rule = line.spans.len() == 1 && line.spans[0].content == RULE_SENTINEL;
            if !is_rule {
                return line;
            }
            let style = line.spans[0].style;
            Line::from(Span::styled("\u{2500}".repeat(width as usize), style))
        })
        .collect::<Vec<_>>();
    Text::from(lines)
}

/// Builds the input line (front) or the single-row diff (back) for a type
/// card. Everything is owned, so the lines carry a `'static` lifetime.
fn type_strip_lines(ta: &TypeAnswerState, side: &Side, theme: &Theme) -> Vec<Line<'static>> {
    if let Some(note) = &ta.unsupported {
        return vec![Line::from(Span::styled(note.clone(), theme.dim))];
    }
    match side {
        Side::Front => vec![Line::from(vec![
            Span::raw("   "),
            Span::styled("\u{276f} ", theme.cloze),
            Span::raw(ta.input.clone()),
            Span::styled("\u{258f}", theme.bold),
        ])],
        Side::Back => match &ta.comparison {
            Some(cmp) => {
                let mut spans = vec![Span::raw("   ")];
                spans.extend(diff_spans("you", &cmp.provided, theme));
                spans.push(Span::raw("     "));
                spans.extend(diff_spans("ans", &cmp.correct, theme));
                vec![Line::from(spans)]
            }
            None => vec![Line::from(String::new())],
        },
    }
}

fn diff_spans(label: &str, spans: &[DiffSpan], theme: &Theme) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = vec![Span::styled(format!("{label}  "), theme.dim)];
    for s in spans {
        let style = match s.kind {
            DiffKind::Good => theme.type_good,
            DiffKind::Bad => theme.type_bad,
            DiffKind::Missed => theme.type_missed,
        };
        out.push(Span::styled(s.text.clone(), style));
    }
    out
}

pub fn draw<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>) {
    let area = frame.area();
    match &app.screen {
        Screen::Picker { .. } => draw_picker(frame, app, area),
        Screen::Review { .. } => draw_review(frame, app, area),
        Screen::Done { reviewed, .. } => {
            let msg = format!(
                "Done — {reviewed} cards reviewed.\n\nPress esc to pick another deck, or q to exit."
            );
            frame.render_widget(Paragraph::new(msg).block(bordered("tanki")), area);
        }
        Screen::Error { message } => {
            let p = Paragraph::new(message.clone())
                .wrap(Wrap { trim: false })
                .block(bordered("Error"));
            frame.render_widget(p, area);
        }
    }
}

fn bordered(title: &str) -> Block<'_> {
    Block::default()
        .borders(Borders::ALL)
        .title(title.to_string())
}

fn draw_picker<C: AnkiClient>(frame: &mut Frame, app: &App<C>, area: Rect) {
    if let Screen::Picker { tree, selected } = &app.screen {
        let mut items: Vec<ListItem> = vec![ListItem::new("All due")];
        for row in tree.visible_rows() {
            let marker = if !row.has_children {
                " "
            } else if row.expanded {
                "\u{25be}"
            } else {
                "\u{25b8}"
            };
            items.push(ListItem::new(format!(
                "{}{marker} {}  ({} due)",
                "  ".repeat(row.depth),
                row.leaf,
                row.due
            )));
        }
        // A visible "▶ " marker is the reliable selection cue: reverse-video
        // alone renders invisibly on some terminals (e.g. alongside kitty
        // graphics), which hides which deck is highlighted.
        let list = List::new(items)
            .block(bordered(
                "Pick a deck  (j/k move \u{b7} l/h expand \u{b7} space select \u{b7} q quit)",
            ))
            .highlight_symbol("\u{25b6} ")
            .highlight_style(Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED));
        let mut state = ListState::default();
        state.select(Some(*selected));
        frame.render_stateful_widget(list, area, &mut state);
    }
}

fn draw_review<C: AnkiClient>(frame: &mut Frame, app: &mut App<C>, area: Rect) {
    let is_type = matches!(
        &app.screen,
        Screen::Review {
            type_answer: Some(_),
            ..
        }
    );
    // Only a *supported* type-answer front is actually in typing mode
    // (matches `App::is_typing`); cloze / missing-field cards fall back to
    // the normal reveal keymap, so their header/footer hints must not claim
    // "enter: check".
    let type_front = app.is_typing();
    let constraints = if is_type {
        vec![
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(4),
            Constraint::Length(3),
        ]
    } else {
        vec![
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(3),
        ]
    };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);
    let footer_area = chunks[chunks.len() - 1];

    // Header
    if let Screen::Review { card, side, .. } = &app.screen {
        let hint = match side {
            Side::Front if type_front => "type answer · enter: check",
            Side::Front => "space: reveal",
            Side::Back => "1 Again · 2 Hard · 3 Good · 4 Easy",
        };
        let header = Line::from(header_line(
            &card.deck_name,
            app.reviewed,
            hint,
            chunks[0].width,
        ));
        frame.render_widget(
            Paragraph::new(header).style(Style::default().reversed()),
            chunks[0],
        );
    }

    // Body: text on the left, image (if any) on the right.
    let body = chunks[1];
    let (text_area, image_area) = if app.image.is_some() {
        let (t, i) = image_area_and_body(body);
        (t, Some(i))
    } else {
        (body, None)
    };

    let text: Text = match &app.screen {
        Screen::Review {
            side: Side::Front,
            front,
            ..
        } => front.text.clone(),
        Screen::Review {
            side: Side::Back,
            back: Some(b),
            ..
        } => b.text.clone(),
        Screen::Review { front, .. } => front.text.clone(),
        _ => Text::default(),
    };
    let para = Paragraph::new(expand_rules(text, text_area.width.saturating_sub(2)))
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0))
        .block(bordered(""));
    frame.render_widget(para, text_area);

    if let (Some(img_area), Some(proto)) = (image_area, app.image.as_mut()) {
        let widget = ratatui_image::StatefulImage::new();
        frame.render_stateful_widget(widget, img_area, proto);
    }

    // Type-answer strip: input line (front) or provided/correct diff (back).
    if is_type {
        if let Screen::Review {
            side,
            type_answer: Some(ta),
            ..
        } = &app.screen
        {
            let lines = type_strip_lines(ta, side, app.theme());
            frame.render_widget(
                Paragraph::new(lines).block(bordered("type-answer")),
                chunks[2],
            );
        }
    }

    // Footer: grade buttons + next intervals (Back only).
    if let Screen::Review {
        side: Side::Back,
        card,
        ..
    } = &app.screen
    {
        let labels = ["Again", "Hard", "Good", "Easy"];
        // Only render as many grade buttons as this card actually has (usually
        // 4 on the v3 scheduler, but not guaranteed) — and render them on ONE
        // line: the footer is `Constraint::Length(3)`, so its inner height is
        // 1 and any button pushed onto a second `Line` is simply never drawn.
        let mut spans: Vec<Span> = Vec::new();
        for (i, label) in labels.iter().take(card.buttons.len()).enumerate() {
            let interval = card.next_reviews.get(i).cloned().unwrap_or_default();
            spans.push(Span::raw(format!(" [{}] {label} {interval} ", i + 1)));
        }
        spans.push(Span::styled(" \u{b7} esc: decks ", app.theme().dim));
        let footer = Paragraph::new(Line::from(spans)).block(bordered("grade"));
        frame.render_widget(footer, footer_area);
    } else {
        let label = if type_front {
            " enter: check answer "
        } else {
            " space: show answer "
        };
        let line = Line::from(vec![
            Span::raw(label),
            Span::styled("\u{b7} esc: decks ", app.theme().dim),
        ]);
        frame.render_widget(Paragraph::new(line).block(bordered("")), footer_area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anki::DeckStat;
    use crate::app::fake::{some_card, FakeClient};
    use crate::config::{Action, Config};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn buffer_text(t: &Terminal<TestBackend>) -> String {
        t.backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    fn app(queue: Vec<Option<crate::anki::CurrentCard>>) -> App<FakeClient> {
        let decks = vec![DeckStat {
            deck_id: 0,
            name: "Spanish".into(),
            new_count: 0,
            learn_count: 0,
            review_count: 3,
        }];
        let mut a = App::new(
            FakeClient::new(decks, queue),
            Config::default(),
            std::path::PathBuf::from("/tmp"),
        )
        .expect("default config has no style overrides to reject");
        a.start().unwrap();
        a
    }

    #[test]
    fn picker_lists_deck_names() {
        let mut a = app(vec![]);
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("All due"));
        assert!(text.contains("Spanish"));
    }

    #[test]
    fn picker_marks_selected_row_with_visible_arrow() {
        // Regression: reverse-video alone was invisible on some terminals, so
        // the selection appeared stuck. A "▶ " marker must show and move.
        let mut a = app(vec![some_card(1)]);
        let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("▶ All due"),
            "arrow should mark All due:\n{text}"
        );
        assert!(
            !text.contains("\u{25b6}   Spanish"),
            "the arrow must not mark Spanish yet"
        );

        a.handle(Action::ScrollDown).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        // Deck rows reserve two columns for the expand marker, which a leaf
        // leaves blank, so the arrow sits three cells from the leaf name.
        assert!(
            text.contains("\u{25b6}   Spanish"),
            "arrow should move to Spanish:\n{text}"
        );
        assert!(!text.contains("\u{25b6} All due"));
    }

    #[test]
    fn review_footer_shows_interval_labels() {
        let mut a = app(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck
        a.handle(Action::Reveal).unwrap(); // reveal answer
        let mut term = Terminal::new(TestBackend::new(80, 16)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("Again"));
        assert!(text.contains("Good"));
    }

    #[test]
    fn footer_shows_every_grade_button_on_one_line() {
        // Regression: one `Line` per button into a `Length(3)` footer (inner
        // height 1) drew only "[1] Again".
        let mut a = app(vec![some_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        a.handle(Action::Reveal).unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        for label in ["Again", "Hard", "Good", "Easy"] {
            assert!(text.contains(label), "missing {label}:\n{text}");
        }
    }

    #[test]
    fn deep_deck_path_keeps_the_header_hint() {
        let deck = "Word Skills::02 - SENSES::2.2 - Taste";
        let hint = "1 Again \u{b7} 2 Hard \u{b7} 3 Good \u{b7} 4 Easy";
        let line = header_line(deck, 3, hint, 80);
        assert!(line.chars().count() <= 80, "header overflows: {line:?}");
        assert!(line.contains(&format!("[{hint}]")), "hint lost: {line:?}");
        assert!(
            line.contains("2.2 - Taste"),
            "deepest segment lost: {line:?}"
        );
        assert!(
            line.starts_with(" \u{2026}"),
            "not left-truncated: {line:?}"
        );
    }

    #[test]
    fn short_deck_path_is_not_truncated() {
        let line = header_line("Spanish", 0, "space: reveal", 80);
        assert_eq!(line, " Spanish  \u{2014}  reviewed 0   [space: reveal]");
    }

    #[test]
    fn breadcrumb_keeps_the_deepest_segment_when_truncated() {
        let deck = "Word Skills::02 - SENSES::2.2 - Taste";
        let segs = breadcrumb(deck, 24);
        let rendered: String = segs
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join(" \u{203a} ");
        assert!(rendered.chars().count() <= 24, "overflows: {rendered:?}");
        assert!(
            rendered.contains("2.2 - Taste"),
            "deepest lost: {rendered:?}"
        );
        assert!(
            rendered.starts_with('\u{2026}'),
            "not left-truncated: {rendered:?}"
        );
        assert!(
            segs.last().unwrap().0,
            "last segment must be flagged current"
        );
    }

    #[test]
    fn breadcrumb_is_untouched_when_it_fits() {
        let segs = breadcrumb("Spanish::Verbs", 40);
        assert_eq!(
            segs,
            vec![(false, "Spanish".to_string()), (true, "Verbs".to_string())]
        );
    }

    #[test]
    fn breadcrumb_of_a_single_segment_is_current() {
        assert_eq!(
            breadcrumb("Spanish", 40),
            vec![(true, "Spanish".to_string())]
        );
    }

    #[test]
    fn progress_cells_split_the_track() {
        assert_eq!(progress_cells(0, 40, 20), (0, 20));
        assert_eq!(progress_cells(40, 40, 20), (20, 0));
        assert_eq!(progress_cells(12, 40, 20), (6, 14));
        // Unknown total must not divide by zero, and must not claim progress.
        assert_eq!(progress_cells(3, 0, 20), (0, 20));
        // More reviewed than the entry total (daily limits shift under us).
        assert_eq!(progress_cells(50, 40, 20), (20, 0));
    }

    #[test]
    fn grade_row_renders_one_entry_per_button() {
        let theme = Theme::default();
        let intervals: Vec<String> = ["10m", "1d", "3d", "6d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let line = grade_row(4, &intervals, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        for label in ["again", "hard", "good", "easy"] {
            assert!(text.contains(label), "missing {label}: {text:?}");
        }
        assert!(text.contains("10m") && text.contains("6d"));
        assert!(
            text.chars().count() <= 80,
            "grade row overflows 80: {text:?}"
        );
    }

    #[test]
    fn grade_row_honours_a_three_button_card() {
        let theme = Theme::default();
        let intervals: Vec<String> = ["1m", "10m", "1d"].iter().map(|s| s.to_string()).collect();
        let line = grade_row(3, &intervals, &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            !text.contains("easy"),
            "4th button drawn on a 3-button card: {text:?}"
        );
        assert!(text.contains("good"));
    }

    #[test]
    fn grade_row_tolerates_missing_intervals() {
        let theme = Theme::default();
        let line = grade_row(4, &[], &theme);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("again") && text.contains("easy"));
    }

    #[test]
    fn rule_sentinel_expands_to_the_body_width() {
        let text = Text::from(vec![
            Line::from("above"),
            Line::from(Span::raw(RULE_SENTINEL)),
            Line::from("below"),
        ]);
        let out = expand_rules(text, 10);
        assert_eq!(
            out.lines[1].spans[0].content.as_ref(),
            "\u{2500}".repeat(10)
        );
        assert_eq!(out.lines[0].spans[0].content.as_ref(), "above");
    }

    use crate::app::fake::{some_missing_field_card, some_type_card};

    #[test]
    fn supported_type_front_header_and_footer_show_enter_check() {
        let mut a = app(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> type front
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("enter: check"));
        assert!(!text.contains("[[type:"));
    }

    #[test]
    fn unsupported_type_front_does_not_show_enter_check() {
        let mut a = app(vec![some_missing_field_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> unsupported front
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(!text.contains("enter: check"));
    }

    #[test]
    fn type_front_shows_input_strip_not_raw_token() {
        let mut a = app(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> type front
        for c in "algo".chars() {
            a.type_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ))
            .unwrap();
        }
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("algo"));
        assert!(!text.contains("[[type:"));
    }

    #[test]
    fn type_front_uses_a_prompt_and_a_thin_cursor() {
        let mut a = app(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        for c in "algo".chars() {
            a.type_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ))
            .unwrap();
        }
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            text.contains("\u{276f} algo\u{258f}"),
            "no prompt+input+thin cursor:\n{text}"
        );
        assert!(
            !text.contains("> algo"),
            "old ASCII prompt survives:\n{text}"
        );
    }

    #[test]
    fn type_back_labels_the_diff_you_and_ans_on_one_row() {
        let mut a = app(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap();
        for c in "algoritm".chars() {
            a.type_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ))
            .unwrap();
        }
        a.type_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ))
        .unwrap();
        let mut term = Terminal::new(TestBackend::new(80, 30)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("you"), "no typed label:\n{text}");
        assert!(
            text.contains("you  algoritm     ans  algorithm"),
            "labels and diffs must share one row:\n{text}"
        );
        assert!(!text.contains("correct"), "old label survives:\n{text}");
    }
}
