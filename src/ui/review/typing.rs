//! What the card shows where its template asks for a typed answer: the input
//! on the front, the result on the back.

use crate::app::{Side, TypeAnswerState};
use crate::render::{DiffKind, DiffSpan, Theme, TypeComparison};
use ratatui::text::{Line, Span};

/// The lines that stand in for a type card's `[[type:…]]` token. None on the
/// back of a card turned over without typing anything.
///
/// A miss shares one row, `✗ typed  →  answer`, when that fits `width`, and
/// gives each its own when it does not: a sentence-length answer is exactly
/// the text the reviewer came for, so its start must be easy to find.
pub(super) fn typed_lines(
    ta: &TypeAnswerState,
    side: &Side,
    theme: &Theme,
    width: u16,
) -> Vec<Line<'static>> {
    if let Some(note) = &ta.unsupported {
        return vec![Line::styled(note.clone(), theme.dim)];
    }
    if *side == Side::Front {
        return vec![Line::from(vec![
            Span::styled("\u{276f} ", theme.key),
            Span::raw(ta.input.clone()),
            Span::styled("\u{258c}", theme.accent),
        ])];
    }
    let (Some(matched), Some(comparison)) = (ta.matched(), &ta.comparison) else {
        return Vec::new();
    };
    if matched {
        let answer = format!("\u{2713} {}", ta.expected);
        return vec![Line::styled(answer, theme.type_good)];
    }
    let (typed, answer) = if mostly_wrong(comparison) {
        (
            vec![Span::styled(ta.input.clone(), theme.type_bad)],
            vec![Span::styled(ta.expected.clone(), theme.type_good)],
        )
    } else {
        (
            diff_spans(&comparison.provided, theme),
            diff_spans(&comparison.correct, theme),
        )
    };
    let mut typed_row = vec![Span::styled("\u{2717} ", theme.wrong)];
    typed_row.extend(typed);
    let mut one_row = typed_row.clone();
    one_row.push(Span::styled("  \u{2192}  ", theme.dim));
    one_row.extend(answer.clone());
    let one_row = Line::from(one_row);
    if one_row.width() <= width as usize {
        return vec![one_row];
    }
    let mut answer_row = vec![Span::styled("\u{2192} ", theme.dim)];
    answer_row.extend(answer);
    vec![Line::from(typed_row), Line::from(answer_row)]
}

/// Whether less than half of the longer of the two lines matches. Below that
/// the letters they share are chance, and marking them says nothing.
fn mostly_wrong(comparison: &TypeComparison) -> bool {
    let cells = |spans: &[DiffSpan], good_only: bool| -> usize {
        spans
            .iter()
            .filter(|s| !good_only || s.kind == DiffKind::Good)
            .map(|s| s.text.chars().count())
            .sum()
    };
    let good = cells(&comparison.provided, true);
    let longer = cells(&comparison.provided, false).max(cells(&comparison.correct, false));
    good * 2 < longer
}

fn diff_spans(spans: &[DiffSpan], theme: &Theme) -> Vec<Span<'static>> {
    spans
        .iter()
        .map(|s| {
            let style = match s.kind {
                DiffKind::Good => theme.type_good,
                DiffKind::Bad => theme.type_bad,
                DiffKind::Missed => theme.type_missed,
            };
            Span::styled(s.text.clone(), style)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::app::fake::{app_with, some_missing_field_card, some_type_card};
    use crate::config::Action;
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
        assert!(
            text.contains(" enter check"),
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
}
