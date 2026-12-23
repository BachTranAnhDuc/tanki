use crate::error::{Error, Result};
use crate::render::class_style::StyleOverride;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Reveal,
    Grade(u8),
    Replay,
    Undo,
    Suspend,
    /// Open or shut the hint on a card's front.
    Hint,
    Quit,
    ScrollUp,
    ScrollDown,
    /// Review only: half of what the card shows, up or down.
    PageUp,
    PageDown,
    /// Deck picker only: open the selected node's children.
    Expand,
    /// Deck picker only: close the selected node, or step up to its parent.
    Collapse,
    /// Leave the current card and return to the deck picker, refreshing counts.
    Back,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TypeConfig {
    pub ignore_case: bool,
    pub ignore_whitespace: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub anki_url: String,
    /// Which colour theme to draw with: `omarchy` (the default) follows the
    /// theme Omarchy has selected, or one of `render::theme_names` pins it.
    /// An unknown name is a startup error.
    pub theme: String,
    pub default_code_language: String,
    pub keys: Keymap,
    #[serde(rename = "type")]
    pub type_cfg: TypeConfig,
    /// Share of the card's width, in percent, given to its picture.
    /// Clamped to 10..=60 by `ui::review::layout::text_and_picture`: below 10 a
    /// picture is too small to make out, and above 60 the card text is what
    /// gets squeezed. Terminals with no graphics protocol draw images as
    /// half-blocks, whose "pixels" are cells -- there a wide picture means a
    /// blocky one, not detail.
    pub image_width_percent: u16,
    /// `[styles."<class>"]` tables, retuning or extending the built-in
    /// class → terminal-style map used to render card HTML.
    pub styles: BTreeMap<String, StyleOverride>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            anki_url: "http://127.0.0.1:8765".to_string(),
            theme: crate::render::source::AUTO.to_string(),
            default_code_language: "JavaScript".to_string(),
            keys: Keymap::default(),
            type_cfg: TypeConfig::default(),
            image_width_percent: 30,
            styles: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn load() -> Result<Config> {
        let dir = directories::BaseDirs::new()
            .ok_or_else(|| Error::Config("no home directory".into()))?;
        let path = dir.config_dir().join("tanki/config.toml");
        match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s).map_err(|e| Error::Config(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(Error::Io(e)),
        }
    }
}

/// A key binding described in config as a string like "space", "1", "u", "ctrl-z".
#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub struct KeyBinding(String);

impl KeyBinding {
    fn matches(&self, key: KeyEvent) -> bool {
        parse_binding(&self.0).is_some_and(|(code, mods)| key.code == code && key.modifiers == mods)
    }
}

fn parse_binding(s: &str) -> Option<(KeyCode, KeyModifiers)> {
    let mut mods = KeyModifiers::NONE;
    let mut parts: Vec<&str> = s.split('-').collect();
    let main = parts.pop()?;
    for m in parts {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" => mods |= KeyModifiers::CONTROL,
            "alt" => mods |= KeyModifiers::ALT,
            "shift" => mods |= KeyModifiers::SHIFT,
            _ => return None,
        }
    }
    let code = match main.to_ascii_lowercase().as_str() {
        "space" => KeyCode::Char(' '),
        "enter" => KeyCode::Enter,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "esc" | "escape" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "pageup" | "pgup" => KeyCode::PageUp,
        "pagedown" | "pgdn" => KeyCode::PageDown,
        other if other.chars().count() == 1 => KeyCode::Char(other.chars().next().unwrap()),
        _ => return None,
    };
    Some((code, mods))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Keymap {
    pub reveal: Vec<KeyBinding>,
    pub again: Vec<KeyBinding>,
    pub hard: Vec<KeyBinding>,
    pub good: Vec<KeyBinding>,
    pub easy: Vec<KeyBinding>,
    pub replay: Vec<KeyBinding>,
    pub undo: Vec<KeyBinding>,
    pub suspend: Vec<KeyBinding>,
    pub hint: Vec<KeyBinding>,
    pub quit: Vec<KeyBinding>,
    pub scroll_up: Vec<KeyBinding>,
    pub scroll_down: Vec<KeyBinding>,
    pub page_up: Vec<KeyBinding>,
    pub page_down: Vec<KeyBinding>,
    pub expand: Vec<KeyBinding>,
    pub collapse: Vec<KeyBinding>,
    pub back: Vec<KeyBinding>,
}

fn b(s: &str) -> KeyBinding {
    KeyBinding(s.to_string())
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap {
            reveal: vec![b("space"), b("enter")],
            again: vec![b("1")],
            hard: vec![b("2")],
            good: vec![b("3")],
            easy: vec![b("4")],
            replay: vec![b("r")],
            undo: vec![b("u")],
            suspend: vec![b("s")],
            hint: vec![b("tab")],
            quit: vec![b("q")],
            scroll_up: vec![b("k"), b("up")],
            scroll_down: vec![b("j"), b("down")],
            page_up: vec![b("pageup")],
            page_down: vec![b("pagedown")],
            expand: vec![b("l"), b("right")],
            collapse: vec![b("h"), b("left")],
            back: vec![b("esc")],
        }
    }
}

impl Keymap {
    pub fn action_for(&self, key: KeyEvent) -> Option<Action> {
        let any = |v: &Vec<KeyBinding>| v.iter().any(|kb| kb.matches(key));
        if any(&self.quit) {
            return Some(Action::Quit);
        }
        if any(&self.reveal) {
            return Some(Action::Reveal);
        }
        if any(&self.again) {
            return Some(Action::Grade(1));
        }
        if any(&self.hard) {
            return Some(Action::Grade(2));
        }
        if any(&self.good) {
            return Some(Action::Grade(3));
        }
        if any(&self.easy) {
            return Some(Action::Grade(4));
        }
        if any(&self.replay) {
            return Some(Action::Replay);
        }
        if any(&self.undo) {
            return Some(Action::Undo);
        }
        if any(&self.suspend) {
            return Some(Action::Suspend);
        }
        if any(&self.hint) {
            return Some(Action::Hint);
        }
        if any(&self.scroll_up) {
            return Some(Action::ScrollUp);
        }
        if any(&self.scroll_down) {
            return Some(Action::ScrollDown);
        }
        if any(&self.page_up) {
            return Some(Action::PageUp);
        }
        if any(&self.page_down) {
            return Some(Action::PageDown);
        }
        if any(&self.expand) {
            return Some(Action::Expand);
        }
        if any(&self.collapse) {
            return Some(Action::Collapse);
        }
        if any(&self.back) {
            return Some(Action::Back);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        let c = Config::default();
        assert_eq!(c.anki_url, "http://127.0.0.1:8765");
        assert_eq!(c.default_code_language, "JavaScript");
    }

    #[test]
    fn theme_defaults_to_following_omarchy_and_reads_a_name_from_toml() {
        assert_eq!(Config::default().theme, "omarchy");
        let c: Config = toml::from_str("theme = \"kanagawa\"").unwrap();
        assert_eq!(c.theme, "kanagawa");
    }

    #[test]
    fn partial_toml_merges_over_defaults() {
        let toml = r#"
image_width_percent = 45
anki_url = "http://localhost:9000"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.image_width_percent, 45);
        assert_eq!(c.anki_url, "http://localhost:9000");
        // untouched field keeps its default
        assert_eq!(c.default_code_language, "JavaScript");
    }

    #[test]
    fn a_config_written_when_tanki_played_audio_still_loads() {
        // Anki's deck options decide autoplay now; the old key is ignored.
        let c: Config = toml::from_str("autoplay = false").unwrap();
        assert_eq!(c.anki_url, Config::default().anki_url);
    }

    #[test]
    fn space_maps_to_reveal_by_default() {
        let c = Config::default();
        let space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE);
        assert_eq!(c.keys.action_for(space), Some(Action::Reveal));
    }

    #[test]
    fn digits_map_to_grades() {
        let c = Config::default();
        let one = KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE);
        assert_eq!(c.keys.action_for(one), Some(Action::Grade(1)));
    }

    #[test]
    fn type_config_defaults_to_strict() {
        let c = Config::default();
        assert!(!c.type_cfg.ignore_case);
        assert!(!c.type_cfg.ignore_whitespace);
    }

    #[test]
    fn type_section_merges_over_defaults() {
        let toml = r#"
[type]
ignore_case = true
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert!(c.type_cfg.ignore_case);
        assert!(!c.type_cfg.ignore_whitespace); // untouched keeps default
    }

    #[test]
    fn tree_navigation_binds_letters_and_arrows() {
        // Regression: `parse_binding` had no "left"/"right", so the arrow
        // bindings for expand/collapse silently never matched.
        let c = Config::default();
        for (code, want) in [
            (KeyCode::Char('l'), Action::Expand),
            (KeyCode::Right, Action::Expand),
            (KeyCode::Char('h'), Action::Collapse),
            (KeyCode::Left, Action::Collapse),
        ] {
            let key = KeyEvent::new(code, KeyModifiers::NONE);
            assert_eq!(c.keys.action_for(key), Some(want), "for {code:?}");
        }
    }

    #[test]
    fn esc_maps_to_back() {
        let c = Config::default();
        let esc = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(c.keys.action_for(esc), Some(Action::Back));
    }
}
