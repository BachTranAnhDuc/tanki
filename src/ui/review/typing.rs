//! The type-in-the-answer strip: the input row on the front, the character
//! diff on the back.

use crate::app::{Side, TypeAnswerState};
use crate::render::{DiffKind, DiffSpan, Theme};
use ratatui::text::{Line, Span};

/// Builds the input line (front) or the provided/correct diff (back) for a
/// type card. Everything is owned, so the lines carry a `'static` lifetime.
///
/// The back's diff shares one row when it fits `width` and stacks onto two
/// rows when it does not: a sentence-length cloze answer is exactly the text
/// the reviewer came for, so it must never be the thing that gets truncated.
pub(super) fn type_strip_lines(
    ta: &TypeAnswerState,
    side: &Side,
    theme: &Theme,
    width: u16,
) -> Vec<Line<'static>> {
    if let Some(note) = &ta.unsupported {
        return vec![Line::from(Span::styled(note.clone(), theme.dim))];
    }
    match side {
        Side::Front => vec![Line::from(vec![
            Span::raw("   "),
            Span::styled("\u{276f} ", theme.key),
            Span::raw(ta.input.clone()),
            Span::styled("\u{258c}", theme.accent),
        ])],
        Side::Back => match &ta.comparison {
            Some(cmp) => {
                let you = diff_spans("you", &cmp.provided, theme);
                let ans = diff_spans("ans", &cmp.correct, theme);
                let run_w =
                    |run: &[Span<'static>]| -> usize { run.iter().map(|s| s.width()).sum() };
                // 3 cells of indent, 5 between the two runs.
                let one_row: usize = 3 + run_w(&you) + 5 + run_w(&ans);
                if one_row <= width as usize {
                    let mut spans = vec![Span::raw("   ")];
                    spans.extend(you);
                    spans.push(Span::raw("     "));
                    spans.extend(ans);
                    return vec![Line::from(spans)];
                }
                let row = |run: Vec<Span<'static>>| {
                    let mut spans = vec![Span::raw("   ")];
                    spans.extend(run);
                    Line::from(spans)
                };
                vec![row(you), row(ans)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fake::{app_with, some_missing_field_card, some_type_card};
    use crate::config::Action;
    use crate::render::TypeComparison;
    use crate::ui::draw::draw;
    use crate::ui::testsupport::buffer_text;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn supported_type_front_header_and_footer_show_enter_check() {
        let mut a = app_with(vec![some_type_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> type front
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        // The keycap is ` enter ` and its word follows after a space.
        assert!(
            text.contains(" enter  check"),
            "no enter-check hint:\n{text}"
        );
        assert!(!text.contains("[[type:"));
    }

    #[test]
    fn unsupported_type_front_does_not_show_enter_check() {
        let mut a = app_with(vec![some_missing_field_card(1)]);
        a.handle(Action::ScrollDown).unwrap();
        a.handle(Action::Reveal).unwrap(); // select deck -> unsupported front
        let mut term = Terminal::new(TestBackend::new(80, 18)).unwrap();
        term.draw(|f| draw(f, &mut a)).unwrap();
        let text = buffer_text(&term);
        assert!(
            !text.contains(" enter "),
            "enter keycap on a card that cannot check:\n{text}"
        );
    }

    #[test]
    fn type_front_shows_input_strip_not_raw_token() {
        let mut a = app_with(vec![some_type_card(1)]);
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
        let mut a = app_with(vec![some_type_card(1)]);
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
            text.contains("\u{276f} algo\u{258c}"),
            "no prompt+input+thin cursor:\n{text}"
        );
        assert!(
            !text.contains("> algo"),
            "old ASCII prompt survives:\n{text}"
        );
    }

    #[test]
    fn type_back_labels_the_diff_you_and_ans_on_one_row() {
        let mut a = app_with(vec![some_type_card(1)]);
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

    #[test]
    fn type_back_stacks_the_diff_when_one_row_cannot_hold_it() {
        // A sentence-length answer cannot share a row with what was typed, and
        // truncating it would drop exactly the text the reviewer needs.
        let theme = Theme::default();
        let long = "the receptors for taste are found in the taste buds".to_string();
        let ta = TypeAnswerState {
            field: "Text".into(),
            expected: long.clone(),
            input: long.clone(),
            comparison: Some(TypeComparison {
                provided: vec![DiffSpan {
                    kind: DiffKind::Good,
                    text: long.clone(),
                }],
                correct: vec![DiffSpan {
                    kind: DiffKind::Good,
                    text: long.clone(),
                }],
                exact: true,
            }),
            unsupported: None,
        };
        let lines = type_strip_lines(&ta, &Side::Back, &theme, 80);
        assert_eq!(lines.len(), 2, "diff must stack when it cannot share a row");
        let rendered: Vec<String> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        assert!(rendered[0].contains("you"), "typed row lost: {rendered:?}");
        assert!(
            rendered[1].contains(&long),
            "expected answer truncated: {rendered:?}"
        );
        for row in &rendered {
            assert!(row.chars().count() <= 80, "row overflows 80: {row:?}");
        }
    }
}
