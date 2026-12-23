//! Type-in-the-answer detection, extraction, and diffing.

use similar::{ChangeTag, TextDiff};

use regex::Regex;
use scraper::Html;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeField {
    pub name: String,
    pub cloze: bool,
}

/// Stands in rendered card text, as a line of its own, for where the template
/// puts the typed answer; `draw_review` puts the input or the result there.
pub const TYPE_SENTINEL: &str = "\u{1}tanki-type\u{1}";

static TYPE_TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[type:(?:(cloze):)?([^\]]+)\]\]").unwrap());

static SOUND_REF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[sound:[^\]]*\]").unwrap());

/// Every cloze deletion in a note field, with its number and body. One regex
/// for all ordinals — compiled once — because a per-ord pattern would rebuild
/// the DFA on every card. `(?s)` lets a body span newlines; `(.+?)` is lazy so
/// adjacent clozes stay separate matches.
static CLOZE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\{\{c(\d+)::(.+?)\}\}").unwrap());

/// Detects the first `[[type:Field]]` / `[[type:cloze:Field]]` token Anki
/// embeds in rendered card HTML. Returns the field plus the HTML with a
/// [`TYPE_SENTINEL`] for that token, or `None` when the card is not a
/// type-answer card.
pub fn parse_type_field(html: &str) -> Option<(TypeField, String)> {
    let caps = TYPE_TOKEN_RE.captures(html)?;
    let cloze = caps.get(1).is_some();
    let name = caps.get(2)?.as_str().trim().to_string();
    let m = caps.get(0)?;
    let marked = [&html[..m.start()], TYPE_SENTINEL, &html[m.end()..]].concat();
    Some((TypeField { name, cloze }, marked))
}

/// Reduces a note field's raw value to the plain text Anki compares against:
/// media refs removed, HTML tags stripped, entities decoded, trimmed.
pub fn expected_answer(field_value: &str) -> String {
    let no_sound = SOUND_REF_RE.replace_all(field_value, "");
    let frag = Html::parse_fragment(&no_sound);
    let text: String = frag.root_element().text().collect::<Vec<_>>().join("");
    text.trim().to_string()
}

/// The text Anki compares a typed answer against on a `{{type:cloze:Field}}`
/// card: every cloze deletion in `field_value` whose ordinal matches this
/// card, joined with ", ".
///
/// `ord` is the zero-based card ordinal from `cardsInfo`, so it selects the
/// cloze numbered `ord + 1`. `None` means there is nothing to compare against
/// — no cloze carries that ordinal, or the deletions are blank — and the
/// caller falls back to a plain reveal.
pub fn cloze_expected(field_value: &str, ord: u32) -> Option<String> {
    let want = ord.checked_add(1)?;
    let mut joined = String::new();
    for caps in CLOZE_RE.captures_iter(field_value) {
        // A number too large for u32 cannot be this card's ordinal; skip it
        // rather than abandoning deletions already collected.
        let Some(num) = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) else {
            continue;
        };
        if num != want {
            continue;
        }
        // Anki shows only the text before the first `::`; the rest is the hint.
        let body = caps.get(2).map_or("", |m| m.as_str());
        let deletion = body.split_once("::").map_or(body, |(text, _)| text);
        if !joined.is_empty() {
            joined.push_str(", ");
        }
        joined.push_str(deletion);
    }
    let expected = expected_answer(&joined);
    if expected.is_empty() {
        None
    } else {
        Some(expected)
    }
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
        let (tf, marked) = parse_type_field("<p>Spell: [[type:Answer]]</p>").unwrap();
        assert_eq!(tf.name, "Answer");
        assert!(!tf.cloze);
        assert_eq!(marked, format!("<p>Spell: {TYPE_SENTINEL}</p>"));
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
        let (tf, marked) = parse_type_field("[[type:Answer]]<p>rest</p>").unwrap();
        assert_eq!(tf.name, "Answer");
        assert_eq!(marked, format!("{TYPE_SENTINEL}<p>rest</p>"));
    }

    #[test]
    fn parse_token_at_end_of_string() {
        let (tf, marked) = parse_type_field("<p>Spell: </p>[[type:Answer]]").unwrap();
        assert_eq!(tf.name, "Answer");
        assert_eq!(marked, format!("<p>Spell: </p>{TYPE_SENTINEL}"));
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

    #[test]
    fn cloze_expected_single_deletion() {
        let field = "And the coffee afterwards was a bit {{c1::weak}}.";
        assert_eq!(cloze_expected(field, 0).as_deref(), Some("weak"));
    }

    #[test]
    fn cloze_expected_joins_same_ordinal_and_skips_others() {
        let field = "{{c1::alpha}} and {{c2::beta}} and {{c1::gamma}}";
        assert_eq!(cloze_expected(field, 0).as_deref(), Some("alpha, gamma"));
        assert_eq!(cloze_expected(field, 1).as_deref(), Some("beta"));
    }

    #[test]
    fn cloze_expected_drops_hint() {
        assert_eq!(
            cloze_expected("a bit {{c1::weak::adjective}}.", 0).as_deref(),
            Some("weak")
        );
    }

    #[test]
    fn cloze_expected_strips_sound_ref_in_body() {
        assert_eq!(
            cloze_expected("{{c1::weak[sound:x.mp3]}}", 0).as_deref(),
            Some("weak")
        );
    }

    #[test]
    fn cloze_expected_strips_html_in_body() {
        assert_eq!(
            cloze_expected("{{c1::<b>weak</b>}}", 0).as_deref(),
            Some("weak")
        );
    }

    #[test]
    fn cloze_expected_missing_ordinal_is_none() {
        assert_eq!(cloze_expected("a bit {{c1::weak}}.", 2), None);
    }

    #[test]
    fn cloze_expected_blank_body_is_none() {
        assert_eq!(cloze_expected("{{c1:: }}", 0), None);
        assert_eq!(cloze_expected("{{c1::}}", 0), None);
    }

    #[test]
    fn cloze_expected_matches_multiline_body() {
        assert_eq!(
            cloze_expected("{{c1::first\nsecond}}", 0).as_deref(),
            Some("first\nsecond")
        );
    }
}
