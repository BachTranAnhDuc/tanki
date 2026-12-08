use crate::render::class_style::{ClassMap, ClassRule, RULE_SENTINEL};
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
    classes: &'a ClassMap,
    lines: Vec<Line<'static>>,
    current: Vec<Span<'static>>,
    /// Depth of enclosing `uppercase` classes; label classes must uppercase
    /// every descendant's text, not just their own immediate children.
    upper: usize,
}

impl<'a> Ctx<'a> {
    fn push_span(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        // `collapse_ws` only squeezes runs *within* one text node, but HTML
        // collapses across inline element boundaries too: a chip's `"] "`
        // suffix followed by the newline between two `<span>`s must render as
        // one space, not two, and a line never opens with one.
        if text.chars().all(char::is_whitespace) {
            let ends_with_space = self
                .current
                .last()
                .and_then(|s| s.content.chars().last())
                .is_none_or(char::is_whitespace);
            if ends_with_space {
                return;
            }
        }
        let text = if self.upper > 0 {
            text.to_uppercase()
        } else {
            text.to_string()
        };
        self.current.push(Span::styled(text, style));
    }

    /// A whole-line rule placeholder. The renderer cannot know the body width,
    /// so `draw_review` expands the sentinel once it does.
    fn push_rule(&mut self) {
        self.ensure_block_break();
        self.lines.push(Line::from(Span::styled(
            RULE_SENTINEL.to_string(),
            self.theme.rule,
        )));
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
    classes: &ClassMap,
) -> RenderedSide {
    let images = extract_images(html);
    let audio = extract_audio(html);

    let fragment = Html::parse_fragment(html);
    let mut ctx = Ctx {
        theme,
        hl,
        classes,
        lines: Vec::new(),
        current: Vec::new(),
        upper: 0,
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

/// True for an inline `style` attribute that hides the element. Templates park
/// media holders behind `display:none`; rendering their contents would leak raw
/// `[sound:…]` filenames into the pane.
fn is_display_none(style_attr: &str) -> bool {
    style_attr
        .split(';')
        .filter_map(|decl| decl.split_once(':'))
        .any(|(prop, value)| {
            prop.trim().eq_ignore_ascii_case("display") && value.trim().eq_ignore_ascii_case("none")
        })
}

/// Renders an element's children under `rule`: block break, affixes, style and
/// uppercasing all come from the class table.
fn walk_ruled(
    node: ego_tree::NodeRef<Node>,
    style: Style,
    ctx: &mut Ctx,
    rule: Option<&ClassRule>,
    block: bool,
    bullet: bool,
) {
    if block {
        ctx.ensure_block_break();
    }
    let style = match rule {
        Some(r) => style.patch(r.style),
        None => style,
    };
    if bullet {
        ctx.push_span("\u{2022} ", style);
    }
    if let Some(r) = rule {
        // Affixes are literal decoration, never uppercased with the content.
        let upper = std::mem::replace(&mut ctx.upper, 0);
        ctx.push_span(&r.prefix, style);
        ctx.upper = upper;
        if r.uppercase {
            ctx.upper += 1;
        }
    }
    for c in node.children() {
        walk(c, style, ctx);
    }
    if let Some(r) = rule {
        if r.uppercase {
            ctx.upper -= 1;
        }
        let upper = std::mem::replace(&mut ctx.upper, 0);
        ctx.push_span(&r.suffix, style);
        ctx.upper = upper;
    }
    if block {
        ctx.ensure_block_break();
    }
}

/// Removes Anki's `[anki:play:q:0]` / `[anki:play:a:0]` audio placeholders.
/// Modern Anki substitutes these for `[sound:…]` when it renders a card, and
/// they are directives for its own player, not text to show the reviewer.
fn strip_av_tags(text: &str) -> std::borrow::Cow<'_, str> {
    static AV_TAG_RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\[anki:play:[^\]]*\]").unwrap());
    AV_TAG_RE.replace_all(text, "")
}

fn walk(node: ego_tree::NodeRef<Node>, style: Style, ctx: &mut Ctx) {
    match node.value() {
        Node::Text(t) => {
            let collapsed = collapse_ws(&strip_av_tags(t));
            ctx.push_span(&collapsed, style);
        }
        Node::Element(el) => {
            let name = el.name();
            // Template `<script>`/`<style>` bodies are text nodes; descending
            // into them dumps JS source straight into the pane.
            if matches!(name, "script" | "style" | "noscript" | "head" | "title") {
                return;
            }
            if el.attr("style").is_some_and(is_display_none) {
                return;
            }
            let rule = el
                .attr("class")
                .filter(|c| !c.is_empty())
                .and_then(|c| ctx.classes.rule_for(c));
            if let Some(r) = rule {
                if r.hidden {
                    return;
                }
                if r.rule {
                    ctx.push_rule();
                    return;
                }
            }
            match name {
                "br" => ctx.break_line(),
                "hr" => ctx.push_rule(),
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
                _ => {
                    // A class rule may force a block, and `inline` may cancel
                    // the one a block-level tag would otherwise imply.
                    let tag_is_block = matches!(name, "p" | "div" | "h1" | "h2" | "h3" | "li");
                    let block = rule.is_some_and(|r| r.block)
                        || (tag_is_block && !rule.is_some_and(|r| r.inline));
                    walk_ruled(node, style, ctx, rule, block, name == "li");
                }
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
        crate::render::code::Highlighter::new("JavaScript", "base16-ocean.dark")
    }

    fn classes() -> ClassMap {
        ClassMap::new(&Theme::default(), &std::collections::BTreeMap::new()).unwrap()
    }

    fn render(html: &str) -> RenderedSide {
        render_side(html, &Theme::default(), &hl(), &classes())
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
        let r = render("<b>hi</b>");
        let span = &r.text.lines[0].spans[0];
        assert_eq!(span.content.as_ref(), "hi");
        assert!(span
            .style
            .add_modifier
            .contains(ratatui::style::Modifier::BOLD));
    }

    #[test]
    fn paragraphs_break_lines() {
        let r = render("<p>one</p><p>two</p>");
        assert_eq!(plain(&r), "one\ntwo");
    }

    #[test]
    fn cloze_span_is_styled_and_kept() {
        let r = render(r#"<span class="cloze">[...]</span>"#);
        assert_eq!(plain(&r), "[...]");
        assert_eq!(r.text.lines[0].spans[0].style.fg, Theme::default().cloze.fg);
    }

    #[test]
    fn list_items_get_bullets() {
        let r = render("<ul><li>a</li><li>b</li></ul>");
        assert_eq!(plain(&r), "• a\n• b");
    }

    #[test]
    fn img_is_stripped_and_recorded() {
        let r = render(r#"<p>see <img src="c.svg"></p>"#);
        assert_eq!(r.images, vec!["c.svg"]);
        assert!(!plain(&r).contains("img"));
    }

    #[test]
    fn hr_becomes_a_rule_line() {
        // Anki itself separates question from answer with `<hr id=answer>`,
        // which used to vanish entirely.
        let r = render("<p>one</p>\n<hr id=answer>\n<p>two</p>");
        assert_eq!(plain(&r), format!("one\n{RULE_SENTINEL}\ntwo"));
    }

    #[test]
    fn indented_block_has_no_leading_or_trailing_blank() {
        let r = render("<div>\n  <p>hi</p>\n</div>");
        assert_eq!(plain(&r), "hi");
    }

    #[test]
    fn script_and_style_bodies_are_dropped() {
        let r = render(
            r#"<div>keep</div><script>var x = document.getElementById("t");</script>
               <style>.card { color: red }</style>"#,
        );
        assert_eq!(plain(&r), "keep");
    }

    #[test]
    fn hidden_audio_holder_does_not_leak_its_filename() {
        let r = render(
            r#"<div class="hidden-audio"><span id="a">[sound:x.mp3]</span></div><p>body</p>"#,
        );
        assert_eq!(plain(&r), "body");
    }

    #[test]
    fn inline_display_none_is_dropped() {
        let r = render(r#"<div style="display: NONE">gone</div><p>body</p>"#);
        assert_eq!(plain(&r), "body");
    }

    #[test]
    fn chips_are_bracketed_and_dim() {
        let r = render(
            r#"<div class="meta-row"><span class="chip chip--ref">2.2</span>
               <span class="chip chip--topic">Taste</span></div>"#,
        );
        assert_eq!(plain(&r), "[2.2] [Taste] ");
        assert_eq!(
            r.text.lines[0].spans[1].style.fg,
            Theme::default().chip.fg,
            "chip content takes the chip colour"
        );
    }

    #[test]
    fn section_label_is_uppercased_on_its_own_line() {
        let r = render(
            r#"<div class="book-section"><div class="section-label">Word Focus</div><div class="section-body">body</div></div>"#,
        );
        assert_eq!(plain(&r), "WORD FOCUS\nbody");
        assert_eq!(r.text.lines[0].spans[0].style.fg, Theme::default().label.fg);
    }

    #[test]
    fn tip_label_wins_over_section_label() {
        let r = render(r#"<div class="section-label tip-label">Note</div>"#);
        assert_eq!(plain(&r), "NOTE");
        assert_eq!(r.text.lines[0].spans[0].style.fg, Theme::default().tip.fg);
    }

    #[test]
    fn audio_row_becomes_a_replay_hint() {
        let r = render(
            r#"<div class="audio-row"><span class="audio-link" data-audio="s">&#9656; play sentence</span></div>"#,
        );
        assert_eq!(plain(&r), "\u{266a} r: replay");
    }

    #[test]
    fn anki_play_placeholders_are_not_shown() {
        // Modern Anki rewrites `[sound:…]` to its own player directive when it
        // renders a card; showing it verbatim leaks internals into the body.
        let r = render("<p>answer [anki:play:a:0] tail</p>");
        assert_eq!(plain(&r), "answer tail");
    }

    #[test]
    fn stray_prompt_mark_is_dropped() {
        let r = render(r#"<p><span class="prompt-mark">&rsaquo;</span>body</p>"#);
        assert_eq!(plain(&r), "body");
    }

    #[test]
    fn prompt_row_is_dropped_so_no_stray_marker() {
        let r = render(
            r#"<div class="cloze-text">sentence</div><div class="prompt-row"><span class="prompt-mark">&rsaquo;</span><div class="input-wrap"></div></div>"#,
        );
        assert_eq!(plain(&r), "sentence");
    }

    #[test]
    fn breadcrumb_marker_stays_on_its_text_line() {
        // `.breadcrumb-text` is a `<div>`; without the `inline` rule the marker
        // and the title render on two separate lines.
        let r = render(
            r#"<div class="law-breadcrumb"><span class="breadcrumb-mark">&rsaquo;</span><div class="breadcrumb-text">Law 1</div></div>"#,
        );
        assert_eq!(plain(&r), "\u{203a} Law 1");
    }
}
