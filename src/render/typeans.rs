//! Type-in-the-answer detection, extraction, and diffing.

use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Good,
    Bad,
    Missed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffSpan {
    pub kind: DiffKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeComparison {
    /// The reviewer's typed line: `Good` matches and `Bad` extra characters.
    pub provided: Vec<DiffSpan>,
    /// The expected line: `Good` matches and `Missed` characters not typed.
    pub correct: Vec<DiffSpan>,
    pub exact: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompareOpts {
    pub ignore_case: bool,
    pub ignore_whitespace: bool,
}

/// Appends `ch` to `spans`, coalescing runs of the same `kind` into one span.
fn push_span(spans: &mut Vec<DiffSpan>, kind: DiffKind, ch: &str) {
    if let Some(last) = spans.last_mut() {
        if last.kind == kind {
            last.text.push_str(ch);
            return;
        }
    }
    spans.push(DiffSpan { kind, text: ch.to_string() });
}

/// Character-level diff of the typed answer against the expected answer,
/// mirroring Anki's SequenceMatcher mapping: equal -> Good on both lines,
/// deleted (extra typed) -> Bad on `provided`, inserted (missed) -> Missed
/// on `correct`.
pub fn compare(typed: &str, expected: &str, opts: CompareOpts) -> TypeComparison {
    let normalize = |s: &str| -> String {
        let mut out = s.to_string();
        if opts.ignore_whitespace {
            out = out.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        if opts.ignore_case {
            out = out.to_lowercase();
        }
        out
    };
    let a = normalize(typed);
    let b = normalize(expected);

    let diff = TextDiff::from_chars(&a, &b);
    let mut provided = Vec::new();
    let mut correct = Vec::new();
    let mut exact = true;
    for change in diff.iter_all_changes() {
        let ch = change.value();
        match change.tag() {
            ChangeTag::Equal => {
                push_span(&mut provided, DiffKind::Good, ch);
                push_span(&mut correct, DiffKind::Good, ch);
            }
            ChangeTag::Delete => {
                exact = false;
                push_span(&mut provided, DiffKind::Bad, ch);
            }
            ChangeTag::Insert => {
                exact = false;
                push_span(&mut correct, DiffKind::Missed, ch);
            }
        }
    }
    TypeComparison { provided, correct, exact }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_is_all_good() {
        let c = compare("paris", "paris", CompareOpts::default());
        assert!(c.exact);
        assert_eq!(c.provided, vec![DiffSpan { kind: DiffKind::Good, text: "paris".into() }]);
        assert_eq!(c.correct, vec![DiffSpan { kind: DiffKind::Good, text: "paris".into() }]);
    }

    #[test]
    fn extra_char_is_bad_on_provided() {
        let c = compare("pariss", "paris", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(c.provided, vec![
            DiffSpan { kind: DiffKind::Good, text: "paris".into() },
            DiffSpan { kind: DiffKind::Bad, text: "s".into() },
        ]);
        assert_eq!(c.correct, vec![DiffSpan { kind: DiffKind::Good, text: "paris".into() }]);
    }

    #[test]
    fn missing_char_is_missed_on_correct() {
        let c = compare("algoritm", "algorithm", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(c.provided, vec![DiffSpan { kind: DiffKind::Good, text: "algoritm".into() }]);
        assert_eq!(c.correct, vec![
            DiffSpan { kind: DiffKind::Good, text: "algorit".into() },
            DiffSpan { kind: DiffKind::Missed, text: "h".into() },
            DiffSpan { kind: DiffKind::Good, text: "m".into() },
        ]);
    }

    #[test]
    fn wrong_char_is_bad_and_missed() {
        let c = compare("cat", "car", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(c.provided, vec![
            DiffSpan { kind: DiffKind::Good, text: "ca".into() },
            DiffSpan { kind: DiffKind::Bad, text: "t".into() },
        ]);
        assert_eq!(c.correct, vec![
            DiffSpan { kind: DiffKind::Good, text: "ca".into() },
            DiffSpan { kind: DiffKind::Missed, text: "r".into() },
        ]);
    }

    #[test]
    fn empty_input_is_all_missed() {
        let c = compare("", "paris", CompareOpts::default());
        assert!(!c.exact);
        assert!(c.provided.is_empty());
        assert_eq!(c.correct, vec![DiffSpan { kind: DiffKind::Missed, text: "paris".into() }]);
    }

    #[test]
    fn ignore_case_makes_it_exact() {
        assert!(!compare("Paris", "paris", CompareOpts::default()).exact);
        let opts = CompareOpts { ignore_case: true, ignore_whitespace: false };
        assert!(compare("Paris", "paris", opts).exact);
    }

    #[test]
    fn ignore_whitespace_trims_and_collapses() {
        let opts = CompareOpts { ignore_case: false, ignore_whitespace: true };
        assert!(compare("  hi  ", "hi", opts).exact);
    }
}
