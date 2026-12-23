//! Class → terminal-style table for Anki card HTML.
//!
//! The anki-awesome templates carry their meaning in CSS classes, not in HTML
//! structure, so rendering them as *styled* text needs a class vocabulary.
//! Rather than parsing the note type's CSS (cascade, specificity, four themes),
//! a fixed table maps the classes those templates actually emit to terminal
//! styles, and `[styles."<class>"]` config entries retune or extend it without a
//! recompile.

use std::collections::BTreeMap;

use ratatui::style::{Color, Modifier, Style};
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::render::theme::Theme;

/// Emitted as a whole line for `<hr>` and `.divider`; `draw_review` replaces it
/// with a rule of the real body width, which the renderer cannot know.
pub const RULE_SENTINEL: &str = "\u{1}tanki-rule\u{1}";

#[derive(Debug, Clone, Default)]
pub struct ClassRule {
    /// Drop the whole subtree — audio holders and prompt rows have no TUI value
    /// and otherwise leak `[sound:…mp3]` or a stray `›` into the pane.
    pub hidden: bool,
    /// Break the line before and after, turning an inline run into a block.
    pub block: bool,
    /// Emit [`RULE_SENTINEL`] as its own line.
    pub rule: bool,
    /// Suppress the block break a block-level tag would otherwise imply.
    /// Templates routinely use `<div>` for runs meant to stay on one line, so
    /// without this a breadcrumb's marker and its text land on separate lines.
    pub inline: bool,
    pub uppercase: bool,
    pub style: Style,
    pub prefix: String,
    pub suffix: String,
    /// Put between the element's children, for a row of items the template
    /// spaces apart in CSS alone.
    pub separator: &'static str,
    /// Leave a blank line before it, unless it comes first or under a rule.
    pub gap: bool,
    /// It marks what comes next, so nothing may break the line between them.
    pub lead: bool,
}

impl ClassRule {
    fn hidden() -> ClassRule {
        ClassRule {
            hidden: true,
            ..ClassRule::default()
        }
    }

    fn styled(style: Style) -> ClassRule {
        ClassRule {
            style,
            ..ClassRule::default()
        }
    }

    fn block(mut self) -> ClassRule {
        self.block = true;
        self
    }

    fn inline(mut self) -> ClassRule {
        self.inline = true;
        self
    }

    fn uppercase(mut self) -> ClassRule {
        self.uppercase = true;
        self
    }

    /// A block set apart from what is above it.
    fn section(mut self) -> ClassRule {
        self.block = true;
        self.gap = true;
        self
    }

    fn affix(mut self, prefix: &str, suffix: &str) -> ClassRule {
        self.prefix = prefix.to_string();
        self.suffix = suffix.to_string();
        self
    }
}

/// A single `[styles."<class>"]` config table. Every field is optional: an
/// override adjusts only what it names, leaving the built-in rule otherwise
/// intact.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StyleOverride {
    pub fg: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub dim: Option<bool>,
    pub underline: Option<bool>,
    pub uppercase: Option<bool>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub hidden: Option<bool>,
    pub block: Option<bool>,
    pub inline: Option<bool>,
}

impl StyleOverride {
    /// Applies just the `Some` fields onto `rule`, in place so the entry keeps
    /// its position in the table and therefore its lookup precedence.
    fn apply(&self, class: &str, rule: &mut ClassRule) -> Result<()> {
        if let Some(fg) = &self.fg {
            let color = parse_color(fg).ok_or_else(|| {
                Error::Config(format!(
                    "[styles.\"{class}\"]: unknown colour {fg:?} \
                     (expected a colour name or #rrggbb)"
                ))
            })?;
            rule.style = rule.style.fg(color);
        }
        let flags = [
            (self.bold, Modifier::BOLD),
            (self.italic, Modifier::ITALIC),
            (self.dim, Modifier::DIM),
            (self.underline, Modifier::UNDERLINED),
        ];
        for (flag, modifier) in flags {
            match flag {
                Some(true) => rule.style = rule.style.add_modifier(modifier),
                Some(false) => rule.style = rule.style.remove_modifier(modifier),
                None => {}
            }
        }
        if let Some(uppercase) = self.uppercase {
            rule.uppercase = uppercase;
        }
        if let Some(prefix) = &self.prefix {
            rule.prefix = prefix.clone();
        }
        if let Some(suffix) = &self.suffix {
            rule.suffix = suffix.clone();
        }
        if let Some(hidden) = self.hidden {
            rule.hidden = hidden;
        }
        if let Some(block) = self.block {
            rule.block = block;
        }
        if let Some(inline) = self.inline {
            rule.inline = inline;
        }
        Ok(())
    }
}

/// The resolved class table. Order is precedence: the first entry named in an
/// element's `class` attribute wins, so specific classes precede general ones.
#[derive(Debug)]
pub struct ClassMap {
    table: Vec<(String, ClassRule)>,
}

impl ClassMap {
    pub fn new(theme: &Theme, overrides: &BTreeMap<String, StyleOverride>) -> Result<ClassMap> {
        let mut table = builtin(theme);
        for (class, over) in overrides {
            match table.iter_mut().find(|(name, _)| name == class) {
                Some((_, rule)) => over.apply(class, rule)?,
                None => {
                    let mut rule = ClassRule::default();
                    over.apply(class, &mut rule)?;
                    table.push((class.clone(), rule));
                }
            }
        }
        Ok(ClassMap { table })
    }

    /// Resolves a raw `class` attribute: the first table entry that appears
    /// among its whitespace-separated names. Real templates emit
    /// `class="chip chip--ref"`, so document order — not attribute order —
    /// decides which rule applies.
    pub fn rule_for(&self, class_attr: &str) -> Option<&ClassRule> {
        self.table
            .iter()
            .find(|(name, _)| {
                class_attr
                    .split_whitespace()
                    .any(|class| class == name.as_str())
            })
            .map(|(_, rule)| rule)
    }
}

fn builtin(theme: &Theme) -> Vec<(String, ClassRule)> {
    let mut table: Vec<(String, ClassRule)> = Vec::with_capacity(32);
    let mut push = |name: &str, rule: ClassRule| table.push((name.to_string(), rule));

    push("hidden-audio", ClassRule::hidden());
    push("prompt-row", ClassRule::hidden());
    // A breadcrumb's `›` is meaningful, unlike the input prompt's: keep it, and
    // keep its text on the same line even though the template uses a `<div>`,
    // which may hold blocks of its own.
    push(
        "breadcrumb-mark",
        ClassRule {
            lead: true,
            ..ClassRule::styled(theme.dim).affix("", " ")
        },
    );
    push("breadcrumb-text", ClassRule::default().inline());
    push("law-breadcrumb", ClassRule::default().block());
    // Templates outside the cloze-vocab family put the `›` prompt glyph outside
    // any `.prompt-row`, where it renders as a stray character: tanki draws its
    // own input strip, so the glyph never has anything to mark.
    push("prompt-mark", ClassRule::hidden());
    push("input-wrap", ClassRule::hidden());
    push("audio-link", ClassRule::hidden());
    // The row's only child is the hidden link, so the prefix stands alone and
    // still signals that the card carries audio. It names no key: the one that
    // replays depends on whether an answer is being typed.
    push(
        "audio-row",
        ClassRule::styled(theme.dim)
            .block()
            .affix("\u{266a} audio", ""),
    );

    for (chip, style) in [
        ("chip--ref", theme.chip),
        ("chip--topic", theme.chip),
        ("chip--source", theme.chip),
        ("chip--pos", theme.chip_pos),
        ("chip--register", theme.chip_register),
        ("chip", theme.chip),
    ] {
        push(chip, ClassRule::styled(style));
    }
    push(
        "meta-row",
        ClassRule {
            separator: " \u{b7} ",
            ..ClassRule::default().block()
        },
    );

    push("cloze", ClassRule::styled(theme.cloze));
    push(
        "divider",
        ClassRule {
            rule: true,
            ..ClassRule::default()
        },
    );

    // A tip is a section too, but keeps its own entry, ahead of the general
    // one, so a config can still style it apart.
    for label in ["tip-label", "section-label"] {
        push(label, ClassRule::styled(theme.label).block().uppercase());
    }
    for label in ["term-label", "syn-label", "ant-label"] {
        push(label, ClassRule::styled(theme.label).uppercase());
    }
    push("headword", ClassRule::styled(theme.label));
    push("term-value", ClassRule::styled(theme.bold));
    push("book-see-also", ClassRule::styled(theme.dim).section());
    // Where the card is from, as separate pieces in one template and as a
    // finished line in another.
    push(
        "provenance",
        ClassRule {
            separator: " \u{b7} ",
            ..ClassRule::styled(theme.dim).section()
        },
    );
    push("card-footer", ClassRule::styled(theme.dim).section());
    for section in ["book-section", "book-tip"] {
        push(section, ClassRule::default().section());
    }

    for block in ["cloze-text", "definition", "section-body", "typeans"] {
        push(block, ClassRule::default().block());
    }

    push("typeGood", ClassRule::styled(theme.type_good));
    push("typeBad", ClassRule::styled(theme.type_bad));
    push("typeMissed", ClassRule::styled(theme.type_missed));

    table
}

/// Accepts `#rrggbb` and the ratatui colour names, case-insensitively.
pub fn parse_color(s: &str) -> Option<Color> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        return Some(Color::Rgb(byte(0)?, byte(2)?, byte(4)?));
    }
    let name = s.to_ascii_lowercase();
    let color = match name.as_str() {
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" => Color::Magenta,
        "cyan" => Color::Cyan,
        "gray" | "grey" => Color::Gray,
        "darkgray" | "darkgrey" => Color::DarkGray,
        "lightred" => Color::LightRed,
        "lightgreen" => Color::LightGreen,
        "lightyellow" => Color::LightYellow,
        "lightblue" => Color::LightBlue,
        "lightmagenta" => Color::LightMagenta,
        "lightcyan" => Color::LightCyan,
        "white" => Color::White,
        "reset" => Color::Reset,
        _ => return None,
    };
    Some(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> ClassMap {
        ClassMap::new(&Theme::default(), &BTreeMap::new()).expect("built-in table is valid")
    }

    fn with(class: &str, over: StyleOverride) -> Result<ClassMap> {
        let mut overrides = BTreeMap::new();
        overrides.insert(class.to_string(), over);
        ClassMap::new(&Theme::default(), &overrides)
    }

    #[test]
    fn specific_chip_wins_over_general_chip() {
        let m = map();
        let rule = m.rule_for("chip chip--pos").expect("chip rule");
        assert_eq!(rule.style, Theme::default().chip_pos);
    }

    #[test]
    fn tip_label_wins_over_section_label() {
        let m = with(
            "tip-label",
            StyleOverride {
                fg: Some("magenta".into()),
                ..StyleOverride::default()
            },
        )
        .expect("valid override");
        let rule = m.rule_for("section-label tip-label").expect("label rule");
        assert_eq!(rule.style.fg, Some(Color::Magenta));
        assert!(rule.uppercase);
        assert!(rule.block);
    }

    #[test]
    fn unknown_class_has_no_rule() {
        assert!(map().rule_for("no-such-class other").is_none());
    }

    #[test]
    fn override_touches_only_named_fields_and_keeps_precedence() {
        let m = with(
            "chip--ref",
            StyleOverride {
                fg: Some("lightblue".into()),
                bold: Some(true),
                ..StyleOverride::default()
            },
        )
        .expect("valid override");
        let rule = m.rule_for("chip chip--ref").expect("chip--ref rule");
        assert_eq!(rule.style.fg, Some(Color::LightBlue));
        assert!(rule.style.add_modifier.contains(Modifier::BOLD));
        // Untouched fields survive.
        assert!(!rule.hidden);
        // The general `chip` entry is unchanged and still loses.
        let general = m.rule_for("chip").expect("chip rule");
        assert_eq!(general.style, Theme::default().chip);
    }

    #[test]
    fn override_can_introduce_a_new_class() {
        let m = with(
            "book-quote",
            StyleOverride {
                italic: Some(true),
                block: Some(true),
                prefix: Some("> ".into()),
                ..StyleOverride::default()
            },
        )
        .expect("valid override");
        let rule = m.rule_for("book-quote").expect("new rule");
        assert!(rule.style.add_modifier.contains(Modifier::ITALIC));
        assert!(rule.block);
        assert_eq!(rule.prefix, "> ");
    }

    #[test]
    fn override_can_clear_a_modifier() {
        let m = with(
            "cloze",
            StyleOverride {
                bold: Some(false),
                ..StyleOverride::default()
            },
        )
        .expect("valid override");
        let rule = m.rule_for("cloze").expect("cloze rule");
        assert!(!rule.style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn bad_colour_fails_loudly_naming_the_class() {
        let err = with(
            "section-label",
            StyleOverride {
                fg: Some("mauve".into()),
                ..StyleOverride::default()
            },
        )
        .expect_err("unparseable colour must fail");
        let msg = err.to_string();
        assert!(msg.contains("section-label"), "message was {msg:?}");
        assert!(msg.contains("mauve"), "message was {msg:?}");
    }

    #[test]
    fn parse_color_accepts_hex_and_names() {
        assert_eq!(parse_color("#1e1e2e"), Some(Color::Rgb(30, 30, 46)));
        assert_eq!(parse_color("#A6E3A1"), Some(Color::Rgb(166, 227, 161)));
        assert_eq!(parse_color("cyan"), Some(Color::Cyan));
        assert_eq!(parse_color("DarkGrey"), Some(Color::DarkGray));
        assert_eq!(parse_color("LightMagenta"), Some(Color::LightMagenta));
        assert_eq!(parse_color("mauve"), None);
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("#zzzzzz"), None);
    }

    #[test]
    fn divider_emits_a_rule() {
        let m = map();
        assert!(m.rule_for("divider").expect("divider rule").rule);
    }

    #[test]
    fn hidden_audio_is_dropped() {
        let m = map();
        assert!(m.rule_for("hidden-audio").expect("rule").hidden);
        assert!(!m.rule_for("audio-row").expect("rule").hidden);
    }

    #[test]
    fn audio_row_announces_the_audio() {
        let m = map();
        let rule = m.rule_for("audio-row").expect("audio-row rule");
        assert!(rule.block);
        assert!(rule.prefix.contains("audio"));
    }
}
