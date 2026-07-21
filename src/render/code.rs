use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use syntect::easy::HighlightLines;
use syntect::highlighting::{Style as SynStyle, ThemeSet};
use syntect::parsing::SyntaxSet;

pub struct Highlighter {
    syntaxes: SyntaxSet,
    themes: ThemeSet,
    default_language: String,
}

impl Highlighter {
    pub fn new(default_language: &str) -> Highlighter {
        Highlighter {
            syntaxes: SyntaxSet::load_defaults_newlines(),
            themes: ThemeSet::load_defaults(),
            default_language: default_language.to_string(),
        }
    }

    pub fn highlight(&self, code: &str, language: Option<&str>) -> Vec<Line<'static>> {
        let syntax = language
            .and_then(|l| self.syntaxes.find_syntax_by_token(l))
            .or_else(|| self.syntaxes.find_syntax_by_name(&self.default_language))
            .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text());
        let theme = &self.themes.themes["base16-ocean.dark"];
        let mut hl = HighlightLines::new(syntax, theme);

        let mut out = Vec::new();
        for line in code.split_inclusive('\n') {
            let result = hl.highlight_line(line, &self.syntaxes);
            out.push(line_spans_or_fallback(result, line));
        }
        if out.is_empty() {
            out.push(Line::default());
        }
        out
    }
}

/// Converts one syntect-highlighted line into a ratatui `Line`. On an `Err`
/// from syntect (parse failure), falls back to a single unstyled `Span`
/// carrying the raw line text -- `unwrap_or_default()` would instead yield
/// an empty vec, silently dropping the line's content (not just its color).
fn line_spans_or_fallback(
    result: Result<Vec<(SynStyle, &str)>, syntect::Error>,
    raw_line: &str,
) -> Line<'static> {
    let spans: Vec<Span<'static>> = match result {
        Ok(ranges) => ranges
            .into_iter()
            .map(|(sty, text)| {
                Span::styled(text.trim_end_matches('\n').to_string(), to_ratatui(sty))
            })
            .collect(),
        Err(_) => vec![Span::raw(raw_line.trim_end_matches('\n').to_string())],
    };
    Line::from(spans)
}

fn to_ratatui(s: SynStyle) -> Style {
    Style::default().fg(Color::Rgb(s.foreground.r, s.foreground.g, s.foreground.b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_preserves_text_and_lines() {
        let h = Highlighter::new("JavaScript");
        let lines = h.highlight("const a = 1;\nconst b = 2;", None);
        assert_eq!(lines.len(), 2);
        let first: String = lines[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(first.trim_end(), "const a = 1;");
    }

    #[test]
    fn unknown_language_falls_back_to_default() {
        let h = Highlighter::new("JavaScript");
        // language "nope" is unknown; must not panic, still returns the line
        let lines = h.highlight("x = 1", Some("nope"));
        assert_eq!(lines.len(), 1);
    }

    // Fix F: a syntect `Err` must fall back to the raw line text, not an
    // empty vec (which would silently drop the line's content). Triggering
    // a *real* internal syntect parse failure isn't practical from the
    // public API, so this exercises the fallback helper directly with a
    // constructed `Err` -- the same `syntect::Error` type `highlight_line`
    // returns.
    #[test]
    fn highlight_fallback_preserves_line_content_on_error() {
        let err = syntect::Error::LoadingError(syntect::LoadingError::BadPath);
        let line = line_spans_or_fallback(Err(err), "let x = 1;\n");
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "let x = 1;");
    }
}
