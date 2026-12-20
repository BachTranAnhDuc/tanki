//! Turns the `theme = "…"` setting into a [`Theme`], and in `omarchy` mode
//! keeps it in step with the theme Omarchy has selected.

use crate::error::{Error, Result};
use crate::render::omarchy;
use crate::render::theme::{theme_names, Theme};
use std::path::PathBuf;

/// The setting that follows Omarchy instead of naming a theme.
pub const AUTO: &str = "omarchy";

/// What `omarchy` resolves to when Omarchy is absent, or has selected a theme
/// tanki has no palette for.
const FALLBACK: &str = "catppuccin";

/// Names that used to be themes and now resolve to [`FALLBACK`], so a config
/// written for an older tanki still starts.
const RETIRED: [&str; 1] = ["paper"];

/// Where the running theme comes from: the config's `theme` setting, and in
/// `omarchy` mode the Omarchy directory to watch for a switch.
pub struct ThemeSource {
    /// The built-in theme in use.
    current: &'static str,
    truecolor: bool,
    /// Present only in `omarchy` mode with an Omarchy directory to watch.
    follow: Option<Follow>,
}

struct Follow {
    dir: PathBuf,
    /// The last `omarchy::stamp` acted on.
    seen: Option<String>,
}

impl ThemeSource {
    /// The source for `setting` and the theme to start with. `omarchy_dir` is
    /// Omarchy's `current` directory, if this machine has a home for one. An
    /// unknown `setting` is a config error that lists the valid ones.
    pub fn new(
        setting: &str,
        truecolor: bool,
        omarchy_dir: Option<PathBuf>,
    ) -> Result<(ThemeSource, Theme)> {
        let (current, follow) = if setting == AUTO {
            let follow = omarchy_dir.map(|dir| Follow {
                seen: omarchy::stamp(&dir),
                dir,
            });
            let detected = follow.as_ref().and_then(|f| omarchy::detect(&f.dir));
            (detected.unwrap_or(FALLBACK), follow)
        } else if RETIRED.contains(&setting) {
            (FALLBACK, None)
        } else {
            let name = theme_names().find(|name| *name == setting).ok_or_else(|| {
                Error::Config(format!(
                    "unknown theme {setting:?} (expected one of: {AUTO}, {})",
                    theme_names().collect::<Vec<_>>().join(", ")
                ))
            })?;
            (name, None)
        };
        let theme = Theme::named(current, truecolor)?;
        let source = ThemeSource {
            current,
            truecolor,
            follow,
        };
        Ok((source, theme))
    }

    /// The new theme when Omarchy has switched to a different one since the
    /// last call, `None` otherwise. Always `None` for a theme set by name.
    pub fn poll(&mut self) -> Option<Theme> {
        let follow = self.follow.as_mut()?;
        // No stamp: the slug is mid-write, so wait for the switch to finish.
        let stamp = omarchy::stamp(&follow.dir)?;
        if follow.seen.as_ref() == Some(&stamp) {
            return None;
        }
        follow.seen = Some(stamp);
        // Another copy of the same palette, or the same theme re-selected to
        // cycle its wallpaper, changes the stamp but not the theme.
        let next = omarchy::detect(&follow.dir).unwrap_or(FALLBACK);
        if next == self.current {
            return None;
        }
        self.current = next;
        Theme::named(next, self.truecolor).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::omarchy::fixture::Current;
    use ratatui::style::Color;

    const MAUVE: Color = Color::Rgb(203, 166, 247);
    const TOKYO_BLUE: Color = Color::Rgb(122, 162, 247);
    const ONI_VIOLET: Color = Color::Rgb(149, 127, 184);

    fn start(setting: &str, omarchy: Option<&Current>) -> (ThemeSource, Theme) {
        ThemeSource::new(setting, true, omarchy.map(|c| c.path().to_path_buf())).unwrap()
    }

    /// Switches Omarchy the way `omarchy-theme-set` does: token first, slug after.
    fn switch(current: &Current, token: &str, slug: &str) {
        current.set_generation(token);
        current.select(slug);
    }

    #[test]
    fn a_theme_named_in_the_config_is_used_whatever_omarchy_says() {
        let omarchy = Current::with_theme("kanagawa");
        let (_, theme) = start("tokyo-night", Some(&omarchy));
        assert_eq!(theme.accent.fg, Some(TOKYO_BLUE));
    }

    #[test]
    fn omarchy_mode_starts_on_the_theme_omarchy_has_selected() {
        let omarchy = Current::with_theme("kanagawa-walls");
        let (_, theme) = start(AUTO, Some(&omarchy));
        assert_eq!(theme.accent.fg, Some(ONI_VIOLET));
    }

    #[test]
    fn omarchy_mode_falls_back_to_catppuccin_when_there_is_nothing_to_follow() {
        let (_, theme) = start(AUTO, None);
        assert_eq!(theme.accent.fg, Some(MAUVE), "no Omarchy directory");

        let missing = Current::new();
        std::fs::remove_dir_all(missing.path()).unwrap();
        let (_, theme) = start(AUTO, Some(&missing));
        assert_eq!(theme.accent.fg, Some(MAUVE), "a directory that is gone");

        let unsupported = Current::with_theme("rose-pine");
        let (_, theme) = start(AUTO, Some(&unsupported));
        assert_eq!(theme.accent.fg, Some(MAUVE), "a theme with no palette");
    }

    #[test]
    fn the_retired_paper_theme_starts_as_catppuccin() {
        let (_, theme) = start("paper", None);
        assert_eq!(theme.accent.fg, Some(MAUVE));
    }

    #[test]
    fn an_unknown_theme_names_the_valid_ones_including_omarchy() {
        let err = match ThemeSource::new("solarised", true, None) {
            Ok(_) => panic!("a bad theme must not start"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains("solarised"), "{err}");
        for name in std::iter::once(AUTO).chain(theme_names()) {
            assert!(err.contains(name), "{name} missing from: {err}");
        }
    }

    #[test]
    fn switching_omarchy_themes_yields_the_new_theme_once() {
        let omarchy = Current::with_theme("kanagawa");
        omarchy.set_generation("1");
        let (mut source, _) = start(AUTO, Some(&omarchy));
        assert!(source.poll().is_none(), "nothing has changed yet");

        switch(&omarchy, "2", "tokyonight-walls");
        let theme = source.poll().expect("Omarchy switched to tokyo-night");
        assert_eq!(theme.accent.fg, Some(TOKYO_BLUE));
        assert!(source.poll().is_none(), "the switch is reported once");
    }

    #[test]
    fn a_switch_to_another_copy_of_the_same_palette_is_not_a_new_theme() {
        let omarchy = Current::with_theme("kanagawa");
        omarchy.set_generation("1");
        let (mut source, _) = start(AUTO, Some(&omarchy));
        switch(&omarchy, "2", "kanagawa-walls");
        assert!(source.poll().is_none());
        // Re-selecting the theme to cycle its wallpaper is not one either.
        switch(&omarchy, "3", "kanagawa-walls");
        assert!(source.poll().is_none());
    }

    #[test]
    fn a_switch_whose_slug_has_not_landed_yet_is_waited_for() {
        let omarchy = Current::with_theme("kanagawa");
        omarchy.set_generation("1");
        let (mut source, _) = start(AUTO, Some(&omarchy));

        // The token is new but `theme.name` is mid-write (truncated).
        omarchy.set_generation("2");
        omarchy.select("");
        assert!(source.poll().is_none());

        omarchy.select("tokyo-night");
        let theme = source.poll().expect("the slug landed");
        assert_eq!(theme.accent.fg, Some(TOKYO_BLUE));
    }

    #[test]
    fn a_switch_to_a_theme_with_no_palette_falls_back_and_a_switch_back_returns() {
        let omarchy = Current::with_theme("kanagawa");
        omarchy.set_generation("1");
        let (mut source, _) = start(AUTO, Some(&omarchy));

        switch(&omarchy, "2", "nord");
        assert_eq!(source.poll().unwrap().accent.fg, Some(MAUVE));
        switch(&omarchy, "3", "kanagawa");
        assert_eq!(source.poll().unwrap().accent.fg, Some(ONI_VIOLET));
    }

    #[test]
    fn a_theme_named_in_the_config_never_changes() {
        let omarchy = Current::with_theme("kanagawa");
        omarchy.set_generation("1");
        let (mut source, _) = start("catppuccin", Some(&omarchy));
        switch(&omarchy, "2", "tokyo-night");
        assert!(source.poll().is_none());
    }

    #[test]
    fn the_terminals_colour_depth_survives_a_switch() {
        let omarchy = Current::with_theme("kanagawa");
        omarchy.set_generation("1");
        let (mut source, theme) =
            ThemeSource::new(AUTO, false, Some(omarchy.path().to_path_buf())).unwrap();
        assert!(!theme.truecolor);
        switch(&omarchy, "2", "tokyo-night");
        let theme = source.poll().unwrap();
        assert!(!theme.truecolor);
        assert!(matches!(theme.accent.fg, Some(Color::Indexed(_))));
    }
}
