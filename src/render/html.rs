use crate::render::class_style::{ClassMap, ClassRule, RULE_SENTINEL};
use crate::render::media_refs::extract_images;
use crate::render::table::{CardTable, TABLE_SENTINEL};
use crate::render::theme::Theme;
use crate::render::typeans::TYPE_SENTINEL;
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use scraper::{ElementRef, Html, Node};
use std::ops::Range;

pub struct RenderedSide {
    pub text: Text<'static>,
    pub images: Vec<String>,
    /// What this side shows in place of the text it asks for: `[...]`, or the
    /// deletion's hint in brackets.
    pub blanks: Vec<String>,
    /// What each [`TABLE_SENTINEL`] in `text` stands for, in order.
    pub tables: Vec<CardTable>,
    /// The lines of `text` each `{{hint:…}}` takes, shut or open.
    pub hints: Vec<Range<usize>>,
}

struct Ctx<'a> {
    theme: &'a Theme,
    hl: &'a crate::render::code::Highlighter,
    classes: &'a ClassMap,
    lines: Vec<Line<'static>>,
    current: Vec<Span<'static>>,
    blanks: Vec<String>,
    tables: Vec<CardTable>,
    hints: Vec<Range<usize>>,
    hints_open: bool,
    /// A section has begun: the next line needs a blank one before it. Held
    /// back until there is such a line, so an empty section leaves no gap.
    gap: bool,
    /// How many spans open `current` that only mark what follows them, like a
    /// breadcrumb's `\u{203a}`. A line does not break after those alone.
    lead: usize,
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
        // collapses across inline element boundaries too: a `"] "`
        // suffix followed by the newline between two `<span>`s must render as
        // one space, not two, and a line never opens with one.
        if text.chars().all(char::is_whitespace) && self.after_space() {
            return;
        }
        let text = if self.upper > 0 {
            text.to_uppercase()
        } else {
            text.to_string()
        };
        self.current.push(Span::styled(text, style));
    }

    /// Text from the card, whose leading space belongs to whatever space is
    /// already there.
    fn push_text(&mut self, text: &str, style: Style) {
        let text = if self.after_space() {
            text.trim_start()
        } else {
            text
        };
        self.push_span(text, style);
    }

    /// Whether the line so far is empty or ends in a space.
    fn after_space(&self) -> bool {
        let last = self.current.last().and_then(|s| s.content.chars().last());
        last.is_none_or(char::is_whitespace)
    }

    /// A whole-line rule placeholder. The renderer cannot know the body width,
    /// so `draw_review` expands the sentinel once it does.
    fn push_rule(&mut self) {
        self.ensure_block_break();
        self.push_line(Line::from(Span::styled(
            RULE_SENTINEL.to_string(),
            self.theme.rule,
        )));
    }

    /// A whole-line placeholder for the typed answer, which is not the card's
    /// to render.
    fn push_type_mark(&mut self) {
        self.ensure_block_break();
        self.push_line(Line::from(TYPE_SENTINEL));
    }

    /// Every line goes through here, for the gap that may be due before it.
    fn push_line(&mut self, line: Line<'static>) {
        let blank = |l: &Line| l.spans.iter().all(|s| s.content.trim().is_empty());
        if std::mem::take(&mut self.gap) && !blank(&line) {
            let after_text = self
                .lines
                .last()
                .is_some_and(|l| !blank(l) && l.spans[0].content != RULE_SENTINEL);
            if after_text {
                self.lines.push(Line::default());
            }
        }
        self.lines.push(line);
    }

    fn break_line(&mut self) {
        self.lead = 0;
        let spans = std::mem::take(&mut self.current);
        self.push_line(Line::from(spans));
    }
    fn ensure_block_break(&mut self) {
        let blank = |s: &Span| s.content.chars().all(char::is_whitespace);
        if self.current[self.lead..].iter().all(blank) {
            self.current.truncate(self.lead);
        } else {
            self.break_line();
        }
    }

    /// Ends a block: like [`Ctx::ensure_block_break`], but a mark that found
    /// nothing to stand beside in it goes too.
    fn end_block(&mut self) {
        self.ensure_block_break();
        self.current.clear();
        self.lead = 0;
    }
}

/// Renders one side of a card. Its hints show what they hide when
/// `hints_open`, and only their label otherwise.
pub fn render_side(
    html: &str,
    hints_open: bool,
    theme: &Theme,
    hl: &crate::render::code::Highlighter,
    classes: &ClassMap,
) -> RenderedSide {
    let images = extract_images(html);

    let fragment = Html::parse_fragment(html);
    let mut ctx = Ctx {
        theme,
        hl,
        classes,
        lines: Vec::new(),
        current: Vec::new(),
        blanks: vec!["[...]".into()],
        tables: Vec::new(),
        hints: Vec::new(),
        hints_open,
        gap: false,
        lead: 0,
        upper: 0,
    };
    let root = fragment.tree.root();
    for child in root.children() {
        walk(child, Style::default(), &mut ctx);
    }
    ctx.end_block();
    if ctx.lines.is_empty() {
        ctx.lines.push(Line::default());
    }

    RenderedSide {
        text: Text::from(ctx.lines),
        images,
        blanks: ctx.blanks,
        tables: ctx.tables,
        hints: ctx.hints,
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
    let section = rule.is_some_and(|r| r.gap);
    if section {
        ctx.gap = true;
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
    match rule {
        Some(r) if !r.separator.is_empty() => walk_joined(node, style, ctx, r.separator),
        _ => descend(node, style, ctx),
    }
    if let Some(r) = rule {
        if r.uppercase {
            ctx.upper -= 1;
        }
        let upper = std::mem::replace(&mut ctx.upper, 0);
        ctx.push_span(&r.suffix, style);
        ctx.upper = upper;
        if r.lead {
            ctx.lead = ctx.current.len();
        }
    }
    if block {
        ctx.end_block();
    }
    if section {
        ctx.gap = false;
    }
}

/// Renders an element's children on one line with `separator` between them. The
/// white space a template has there goes: it stands for the gap the separator
/// now fills.
fn walk_joined(node: ego_tree::NodeRef<Node>, style: Style, ctx: &mut Ctx, separator: &str) {
    let mut joining = false;
    for c in node.children() {
        if matches!(c.value(), Node::Text(t) if t.trim().is_empty()) {
            continue;
        }
        let at = ctx.current.len();
        walk(c, style, ctx);
        if ctx.current.len() > at {
            if joining {
                let separator = Span::styled(separator.to_string(), ctx.theme.dim);
                ctx.current.insert(at, separator);
            }
            joining = true;
        }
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
            for (i, text) in t.split(TYPE_SENTINEL).enumerate() {
                if i > 0 {
                    ctx.push_type_mark();
                }
                ctx.push_text(&collapse_ws(&strip_av_tags(text)), style);
            }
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
            // Anki keeps the text a blank stands for on the blank itself.
            if el.attr("data-cloze").is_some() {
                let blank = collapse_ws(&node_text(node));
                if !blank.trim().is_empty() {
                    ctx.blanks.push(blank);
                }
            }
            let rule = el
                .attr("class")
                .filter(|c| !c.is_empty())
                .and_then(|c| ctx.classes.rule_for(c));
            if let Some(r) = rule {
                if r.hidden {
                    // What is hidden is the template's own input box; the
                    // place it holds is where tanki's goes.
                    if holds_type_mark(node) {
                        ctx.push_type_mark();
                    }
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
                "a" => match hint_body(node) {
                    Some(body) => walk_hint(node, body, style, ctx),
                    None => descend(node, style.patch(ctx.theme.link), ctx),
                },
                "code" => descend(node, style.patch(ctx.theme.code), ctx),
                "pre" => {
                    ctx.ensure_block_break();
                    let code_text = node_text(node);
                    let lang = el.attr("class").and_then(language_from_class);
                    for line in ctx.hl.highlight(&code_text, lang) {
                        ctx.push_line(line);
                    }
                    if holds_type_mark(node) {
                        ctx.push_type_mark();
                    }
                }
                "table" => {
                    ctx.ensure_block_break();
                    let table = read_table(node, ctx.theme.dim);
                    ctx.tables.push(table);
                    ctx.push_line(Line::from(TABLE_SENTINEL));
                    if holds_type_mark(node) {
                        ctx.push_type_mark();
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

/// What `{{hint:Field}}` hides, when `node` is the link Anki shows in its
/// place: the hidden element that follows it, which goes by the same class.
fn hint_body(node: ego_tree::NodeRef<Node>) -> Option<ego_tree::NodeRef<Node>> {
    let is_hint = |n: &ego_tree::NodeRef<Node>| matches!(n.value(), Node::Element(e) if e.classes().any(|c| c == "hint"));
    if !is_hint(&node) {
        return None;
    }
    let body = node.next_siblings().find_map(ElementRef::wrap)?;
    let hidden = body.attr("style").is_some_and(is_display_none);
    (is_hint(&body) && hidden).then_some(*body)
}

/// Draws a hint on lines of its own, marked like a deck in the picker: its
/// label while it is shut, and in the same place what it hides once open.
fn walk_hint(
    label: ego_tree::NodeRef<Node>,
    body: ego_tree::NodeRef<Node>,
    style: Style,
    ctx: &mut Ctx,
) {
    ctx.ensure_block_break();
    let start = ctx.lines.len();
    if ctx.hints_open {
        ctx.push_span("\u{25be} ", ctx.theme.dim);
        ctx.lead = ctx.current.len();
        descend(body, style, ctx);
    } else {
        let label = collapse_ws(&node_text(label));
        ctx.push_span(&format!("\u{25b8} {}", label.trim()), ctx.theme.dim);
    }
    ctx.end_block();
    ctx.hints.push(start..ctx.lines.len());
}

fn descend(node: ego_tree::NodeRef<Node>, style: Style, ctx: &mut Ctx) {
    for c in node.children() {
        walk(c, style, ctx);
    }
}

/// The text in `node`, for the elements that render it as one piece. A
/// [`TYPE_SENTINEL`] is not text; see [`holds_type_mark`].
fn node_text(node: ego_tree::NodeRef<Node>) -> String {
    let mut s = String::new();
    for n in node.descendants() {
        if let Node::Text(t) = n.value() {
            s.push_str(&t.replace(TYPE_SENTINEL, ""));
        }
    }
    s
}

fn holds_type_mark(node: ego_tree::NodeRef<Node>) -> bool {
    node.descendants()
        .any(|n| matches!(n.value(), Node::Text(t) if t.contains(TYPE_SENTINEL)))
}

fn language_from_class(class: &str) -> Option<&str> {
    class
        .split_whitespace()
        .find_map(|c| c.strip_prefix("language-"))
}

fn is_element(node: ego_tree::NodeRef<Node>, names: &[&str]) -> bool {
    matches!(node.value(), Node::Element(e) if names.contains(&e.name()))
}

fn read_table(node: ego_tree::NodeRef<Node>, label: Style) -> CardTable {
    let mut header = None;
    let mut rows = Vec::new();
    for tr in node.descendants().filter(|n| is_element(*n, &["tr"])) {
        let cells = || tr.children().filter(|n| is_element(*n, &["td", "th"]));
        let texts: Vec<String> = cells().map(cell_text).collect();
        if texts.is_empty() {
            continue;
        }
        if rows.is_empty() && header.is_none() && cells().all(|c| is_element(c, &["th"])) {
            header = Some(texts);
        } else {
            rows.push(texts);
        }
    }
    if rows.is_empty() {
        rows.extend(header.take());
    }
    CardTable {
        header,
        rows,
        label,
    }
}

/// The text of a table cell, a line for each the cell would take in a
/// browser with room to spare.
fn cell_text(cell: ego_tree::NodeRef<Node>) -> String {
    fn collect(node: ego_tree::NodeRef<Node>, out: &mut String) {
        for child in node.children() {
            match child.value() {
                Node::Text(t) => {
                    let text = t.replace(TYPE_SENTINEL, "");
                    out.push_str(&collapse_ws(&strip_av_tags(&text)));
                }
                Node::Element(e) if matches!(e.name(), "script" | "style") => {}
                Node::Element(e) if e.attr("style").is_some_and(is_display_none) => {}
                Node::Element(e) if e.name() == "br" => out.push('\n'),
                Node::Element(e) => {
                    let block = matches!(e.name(), "p" | "div" | "li" | "pre");
                    if block {
                        out.push('\n');
                    }
                    collect(child, out);
                    if block {
                        out.push('\n');
                    }
                }
                _ => {}
            }
        }
    }
    let mut text = String::new();
    collect(cell, &mut text);
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.collect::<Vec<_>>().join("\n")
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
        crate::render::code::Highlighter::new("JavaScript", &Theme::default())
    }

    fn classes() -> ClassMap {
        ClassMap::new(&Theme::default(), &std::collections::BTreeMap::new()).unwrap()
    }

    fn render(html: &str) -> RenderedSide {
        render_side(html, false, &Theme::default(), &hl(), &classes())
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
    fn a_row_of_chips_is_joined_with_dots() {
        let r = render(
            r#"<div class="meta-row">
               <span class="chip chip--ref">2.2</span>
               <span class="chip chip--topic">Taste</span>
               </div><p>a word (<span class="chip chip--register">INF</span>, rude)</p>"#,
        );
        assert_eq!(plain(&r), "2.2 \u{b7} Taste\na word (INF, rude)");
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
    fn audio_row_says_there_is_audio() {
        let r = render(
            r#"<div class="audio-row"><span class="audio-link" data-audio="s">&#9656; play sentence</span></div>"#,
        );
        assert_eq!(plain(&r), "\u{266a} audio");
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
