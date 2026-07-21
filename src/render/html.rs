use crate::render::media_refs::{extract_audio, extract_images};
use crate::render::theme::Theme;
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use scraper::{Html, Node};

pub struct RenderedSide {
    pub text: Text<'static>,
    pub images: Vec<String>,
    pub audio: Vec<String>,
}

struct Ctx<'a> {
    theme: &'a Theme,
    hl: &'a crate::render::code::Highlighter,
    lines: Vec<Line<'static>>,
    current: Vec<Span<'static>>,
}

impl<'a> Ctx<'a> {
    fn push_span(&mut self, text: &str, style: Style) {
        if !text.is_empty() {
            self.current.push(Span::styled(text.to_string(), style));
        }
    }
    fn break_line(&mut self) {
        let spans = std::mem::take(&mut self.current);
        self.lines.push(Line::from(spans));
    }
    fn ensure_block_break(&mut self) {
        if self.current.is_empty() {
            return;
        }
        let all_whitespace = self
            .current
            .iter()
            .all(|s| s.content.chars().all(char::is_whitespace));
        if all_whitespace {
            self.current.clear();
        } else {
            self.break_line();
        }
    }
}

pub fn render_side(
    html: &str,
    theme: &Theme,
    hl: &crate::render::code::Highlighter,
) -> RenderedSide {
    let images = extract_images(html);
    let audio = extract_audio(html);

    let fragment = Html::parse_fragment(html);
    let mut ctx = Ctx {
        theme,
        hl,
        lines: Vec::new(),
        current: Vec::new(),
    };
    let root = fragment.tree.root();
    for child in root.children() {
        walk(child, Style::default(), &mut ctx);
    }
    ctx.ensure_block_break();
    if ctx.lines.is_empty() {
        ctx.lines.push(Line::default());
    }

    RenderedSide {
        text: Text::from(ctx.lines),
        images,
        audio,
    }
}

fn walk(node: ego_tree::NodeRef<Node>, style: Style, ctx: &mut Ctx) {
    match node.value() {
        Node::Text(t) => {
            let collapsed = collapse_ws(t);
            ctx.push_span(&collapsed, style);
        }
        Node::Element(el) => {
            let name = el.name();
            let class = el.attr("class").unwrap_or("");
            match name {
                "br" => ctx.break_line(),
                "p" | "div" | "h1" | "h2" | "h3" => {
                    ctx.ensure_block_break();
                    for c in node.children() {
                        walk(c, style, ctx);
                    }
                    ctx.ensure_block_break();
                }
                "li" => {
                    ctx.ensure_block_break();
                    ctx.push_span("• ", style);
                    for c in node.children() {
                        walk(c, style, ctx);
                    }
                    ctx.ensure_block_break();
                }
                "img" => { /* stripped; recorded via extract_images */ }
                "b" | "strong" => descend(node, style.patch(ctx.theme.bold), ctx),
                "i" | "em" => descend(node, style.patch(ctx.theme.italic), ctx),
                "a" => descend(node, style.patch(ctx.theme.link), ctx),
                "code" => descend(node, style.patch(ctx.theme.code), ctx),
                "pre" => {
                    ctx.ensure_block_break();
                    let code_text = node_text(node);
                    let lang = el.attr("class").and_then(language_from_class);
                    for line in ctx.hl.highlight(&code_text, lang) {
                        ctx.lines.push(line);
                    }
                }
                "table" => {
                    ctx.ensure_block_break();
                    for line in render_table(node) {
                        ctx.lines.push(line);
                    }
                }
                _ if class.split_whitespace().any(|c| c == "cloze") => {
                    descend(node, style.patch(ctx.theme.cloze), ctx)
                }
                _ => descend(node, style, ctx),
            }
        }
        _ => {}
    }
}

fn descend(node: ego_tree::NodeRef<Node>, style: Style, ctx: &mut Ctx) {
    for c in node.children() {
        walk(c, style, ctx);
    }
}

fn node_text(node: ego_tree::NodeRef<Node>) -> String {
    let mut s = String::new();
    for n in node.descendants() {
        if let Node::Text(t) = n.value() {
            s.push_str(t);
        }
    }
    s
}

fn language_from_class(class: &str) -> Option<&str> {
    class
        .split_whitespace()
        .find_map(|c| c.strip_prefix("language-"))
}

fn render_table(node: ego_tree::NodeRef<Node>) -> Vec<Line<'static>> {
    use comfy_table::Table;
    let mut table = Table::new();
    table.load_preset(comfy_table::presets::UTF8_FULL);
    for tr in node
        .descendants()
        .filter(|n| matches!(n.value(), Node::Element(e) if e.name() == "tr"))
    {
        let cells: Vec<String> = tr
            .children()
            .filter(
                |n| matches!(n.value(), Node::Element(e) if e.name() == "td" || e.name() == "th"),
            )
            .map(node_text)
            .collect();
        if !cells.is_empty() {
            table.add_row(cells);
        }
    }
    table
        .to_string()
        .lines()
        .map(|l| Line::from(l.to_string()))
        .collect()
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::new();
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hl() -> crate::render::code::Highlighter {
        crate::render::code::Highlighter::new("JavaScript")
    }

    fn plain(side: &RenderedSide) -> String {
        side.text
            .lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn bold_becomes_bold_span() {
        let r = render_side("<b>hi</b>", &Theme::default(), &hl());
        let span = &r.text.lines[0].spans[0];
        assert_eq!(span.content.as_ref(), "hi");
        assert!(span
            .style
            .add_modifier
            .contains(ratatui::style::Modifier::BOLD));
    }

    #[test]
    fn paragraphs_break_lines() {
        let r = render_side("<p>one</p><p>two</p>", &Theme::default(), &hl());
        assert_eq!(plain(&r), "one\ntwo");
    }

    #[test]
    fn cloze_span_is_styled_and_kept() {
        let r = render_side(
            r#"<span class="cloze">[...]</span>"#,
            &Theme::default(),
            &hl(),
        );
        assert_eq!(plain(&r), "[...]");
        assert_eq!(r.text.lines[0].spans[0].style.fg, Theme::default().cloze.fg);
    }

    #[test]
    fn list_items_get_bullets() {
        let r = render_side("<ul><li>a</li><li>b</li></ul>", &Theme::default(), &hl());
        assert_eq!(plain(&r), "• a\n• b");
    }

    #[test]
    fn img_is_stripped_and_recorded() {
        let r = render_side(r#"<p>see <img src="c.svg"></p>"#, &Theme::default(), &hl());
        assert_eq!(r.images, vec!["c.svg"]);
        assert!(!plain(&r).contains("img"));
    }

    #[test]
    fn whitespace_between_blocks_makes_no_stray_line() {
        let r = render_side(
            "<p>one</p>\n<hr id=answer>\n<p>two</p>",
            &Theme::default(),
            &hl(),
        );
        assert_eq!(plain(&r), "one\ntwo");
    }

    #[test]
    fn indented_block_has_no_leading_or_trailing_blank() {
        let r = render_side("<div>\n  <p>hi</p>\n</div>", &Theme::default(), &hl());
        assert_eq!(plain(&r), "hi");
    }
}
