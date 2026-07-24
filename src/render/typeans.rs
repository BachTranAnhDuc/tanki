//! Type-in-the-answer detection, extraction, and diffing.

use similar::{ChangeTag, TextDiff};

use regex::Regex;
use scraper::Html;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeField {
    pub name: String,
    pub cloze: bool,
}

fn type_token_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\[type:(?:(cloze):)?([^\]]+)\]\]").unwrap())
}

fn sound_ref_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[sound:[^\]]*\]").unwrap())
}

/// Detects the first `[[type:Field]]` / `[[type:cloze:Field]]` token Anki
/// embeds in rendered card HTML. Returns the field plus the HTML with that
/// token removed, or `None` when the card is not a type-answer card.
pub fn parse_type_field(html: &str) -> Option<(TypeField, String)> {
    let caps = type_token_re().captures(html)?;
    let cloze = caps.get(1).is_some();
    let name = caps.get(2)?.as_str().trim().to_string();
    let m = caps.get(0)?;
    let mut stripped = String::with_capacity(html.len());
    stripped.push_str(&html[..m.start()]);
    stripped.push_str(&html[m.end()..]);
    Some((TypeField { name, cloze }, stripped))
}

/// Reduces a note field's raw value to the plain text Anki compares against:
/// media refs removed, HTML tags stripped, entities decoded, trimmed.
pub fn expected_answer(field_value: &str) -> String {
    let no_sound = sound_ref_re().replace_all(field_value, "");
    let frag = Html::parse_fragment(&no_sound);
    let text: String = frag.root_element().text().collect::<Vec<_>>().join("");
    text.trim().to_string()
}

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
    spans.push(DiffSpan {
        kind,
        text: ch.to_string(),
    });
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
    TypeComparison {
        provided,
        correct,
        exact,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_is_all_good() {
        let c = compare("paris", "paris", CompareOpts::default());
        assert!(c.exact);
        assert_eq!(
            c.provided,
            vec![DiffSpan {
                kind: DiffKind::Good,
                text: "paris".into()
            }]
        );
        assert_eq!(
            c.correct,
            vec![DiffSpan {
                kind: DiffKind::Good,
                text: "paris".into()
            }]
        );
    }

    #[test]
    fn extra_char_is_bad_on_provided() {
        let c = compare("pariss", "paris", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(
            c.provided,
            vec![
                DiffSpan {
                    kind: DiffKind::Good,
                    text: "paris".into()
                },
                DiffSpan {
                    kind: DiffKind::Bad,
                    text: "s".into()
                },
            ]
        );
        assert_eq!(
            c.correct,
            vec![DiffSpan {
                kind: DiffKind::Good,
                text: "paris".into()
            }]
        );
    }

    #[test]
    fn missing_char_is_missed_on_correct() {
        let c = compare("algoritm", "algorithm", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(
            c.provided,
            vec![DiffSpan {
                kind: DiffKind::Good,
                text: "algoritm".into()
            }]
        );
        assert_eq!(
            c.correct,
            vec![
                DiffSpan {
                    kind: DiffKind::Good,
                    text: "algorit".into()
                },
                DiffSpan {
                    kind: DiffKind::Missed,
                    text: "h".into()
                },
                DiffSpan {
                    kind: DiffKind::Good,
                    text: "m".into()
                },
            ]
        );
    }

    #[test]
    fn wrong_char_is_bad_and_missed() {
        let c = compare("cat", "car", CompareOpts::default());
        assert!(!c.exact);
        assert_eq!(
            c.provided,
            vec![
                DiffSpan {
                    kind: DiffKind::Good,
                    text: "ca".into()
                },
                DiffSpan {
                    kind: DiffKind::Bad,
                    text: "t".into()
                },
            ]
        );
        assert_eq!(
            c.correct,
            vec![
                DiffSpan {
                    kind: DiffKind::Good,
                    text: "ca".into()
                },
                DiffSpan {
                    kind: DiffKind::Missed,
                    text: "r".into()
                },
            ]
        );
    }

    #[test]
    fn empty_input_is_all_missed() {
        let c = compare("", "paris", CompareOpts::default());
        assert!(!c.exact);
        assert!(c.provided.is_empty());
        assert_eq!(
            c.correct,
            vec![DiffSpan {
                kind: DiffKind::Missed,
                text: "paris".into()
            }]
        );
    }

    #[test]
    fn ignore_case_makes_it_exact() {
        assert!(!compare("Paris", "paris", CompareOpts::default()).exact);
        let opts = CompareOpts {
            ignore_case: true,
            ignore_whitespace: false,
        };
        assert!(compare("Paris", "paris", opts).exact);
    }

    #[test]
    fn ignore_whitespace_trims_and_collapses() {
        let opts = CompareOpts {
            ignore_case: false,
            ignore_whitespace: true,
        };
        assert!(compare("  hi  ", "hi", opts).exact);
    }

    #[test]
    fn parse_plain_type_token() {
        let (tf, stripped) = parse_type_field("<p>Spell: [[type:Answer]]</p>").unwrap();
        assert_eq!(tf.name, "Answer");
        assert!(!tf.cloze);
        assert_eq!(stripped, "<p>Spell: </p>");
    }

    #[test]
    fn parse_cloze_type_token() {
        let (tf, _) = parse_type_field("[[type:cloze:Text]]").unwrap();
        assert_eq!(tf.name, "Text");
        assert!(tf.cloze);
    }

    #[test]
    fn parse_returns_none_without_token() {
        assert!(parse_type_field("<p>no token here</p>").is_none());
    }

    #[test]
    fn parse_token_at_start_of_string() {
        let (tf, stripped) = parse_type_field("[[type:Answer]]<p>rest</p>").unwrap();
        assert_eq!(tf.name, "Answer");
        assert_eq!(stripped, "<p>rest</p>");
    }

    #[test]
    fn parse_token_at_end_of_string() {
        let (tf, stripped) = parse_type_field("<p>Spell: </p>[[type:Answer]]").unwrap();
        assert_eq!(tf.name, "Answer");
        assert_eq!(stripped, "<p>Spell: </p>");
    }

    #[test]
    fn parse_multiple_tokens_first_wins() {
        let (tf, _) = parse_type_field("[[type:First]] ... [[type:Second]]").unwrap();
        assert_eq!(tf.name, "First");
    }

    #[test]
    fn parse_trims_whitespace_inside_token() {
        let (tf, _) = parse_type_field("<p>[[type: Answer ]]</p>").unwrap();
        assert_eq!(tf.name, "Answer");
    }

    #[test]
    fn expected_answer_strips_html_tags() {
        assert_eq!(expected_answer("<b>Paris</b>"), "Paris");
    }

    #[test]
    fn expected_answer_strips_sound_refs() {
        assert_eq!(expected_answer("Bonjour[sound:b.mp3]"), "Bonjour");
    }

    #[test]
    fn expected_answer_decodes_entities() {
        assert_eq!(expected_answer("A &amp; B"), "A & B");
    }
}
