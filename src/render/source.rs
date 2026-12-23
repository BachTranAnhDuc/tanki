//! Turns the `theme = "…"` setting into a [`Theme`], and in `omarchy` mode
//! keeps it in step with the theme Omarchy has selected.

use crate::error::{Error, Result};
use crate::render::omarchy;
use crate::render::palette::{theme_names, Palette};
use crate::render::theme::Theme;
use std::path::PathBuf;

/// The setting that follows Omarchy instead of naming a theme.
pub const AUTO: &str = "omarchy";

/// Names that used to be themes and now mean the default palette, so a config
/// written for an older tanki still starts.
const RETIRED: [&str; 1] = ["paper"];

/// Where the running theme comes from: the config's `theme` setting, and in
/// `omarchy` mode the Omarchy directory to watch for a switch.
pub struct ThemeSource {
    /// The palette in use.
    current: Palette,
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
    /// Omarchy's `current` directory, if this machine has a home for one; with
    /// no palette to read there, the theme is the default one. An unknown
    /// `setting` is a config error that lists the valid ones.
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
            let palette = follow.as_ref().and_then(|f| omarchy::palette(&f.dir));
            (palette.unwrap_or_default(), follow)
        } else if RETIRED.contains(&setting) {
            (Palette::default(), None)
        } else {
            let palette = Palette::named(setting).ok_or_else(|| {
                Error::Config(format!(
                    "unknown theme {setting:?} (expected one of: {AUTO}, {})",
                    theme_names().collect::<Vec<_>>().join(", ")
                ))
            })?;
            (palette, None)
        };
        let theme = Theme::new(&current, truecolor);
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
        // cycle its wallpaper, changes the stamp but not the colours.
        let next = omarchy::palette(&follow.dir).unwrap_or_default();
        if next == self.current {
            return None;
        }
        self.current = next;
        Some(Theme::new(&self.current, self.truecolor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::omarchy::fixture::Current;
    use ratatui::style::Color;

    const KANAGAWA: &str = include_str!("palettes/kanagawa.toml");
    const TOKYO_NIGHT: &str = include_str!("palettes/tokyo-night.toml");

    /// Omarchy's own `accent` for each theme.
    const CATPPUCCIN_ACCENT: Color = Color::Rgb(0x89, 0xb4, 0xfa);
    const TOKYO_NIGHT_ACCENT: Color = Color::Rgb(0x7a, 0xa2, 0xf7);
    const KANAGAWA_ACCENT: Color = Color::Rgb(0xdc, 0xd7, 0xba);

    fn start(setting: &str, omarchy: Option<&Current>) -> (ThemeSource, Theme) {
        ThemeSource::new(setting, true, omarchy.map(|c| c.path().to_path_buf())).unwrap()
    }

    /// Omarchy on kanagawa, as it is after a first switch.
    fn on_kanagawa() -> Current {
        let omarchy = Current::with_palette("kanagawa", KANAGAWA);
        omarchy.set_generation("1");
        omarchy
    }

    /// Switches Omarchy the way `omarchy-theme-set` does: the theme directory
    /// first, then the token, then the slug.
    fn switch(current: &Current, token: &str, slug: &str, palette: &str) {
        current.set_palette(palette);
        current.set_generation(token);
        current.select(slug);
    }

    #[test]
    fn a_theme_named_in_the_config_is_used_whatever_omarchy_says() {
        for (name, accent) in [
            ("catppuccin", CATPPUCCIN_ACCENT),
            ("tokyo-night", TOKYO_NIGHT_ACCENT),
            ("kanagawa", KANAGAWA_ACCENT),
        ] {
            let omarchy = Current::with_palette("miasma", include_str!("testdata/miasma.toml"));
            let (_, theme) = start(name, Some(&omarchy));
            assert_eq!(theme.accent.fg, Some(accent), "{name}");
        }
    }

    #[test]
    fn omarchy_mode_starts_on_the_theme_omarchy_has_selected() {
        let (_, theme) = start(AUTO, Some(&on_kanagawa()));
        assert_eq!(theme.accent.fg, Some(KANAGAWA_ACCENT));
    }

    #[test]
    fn omarchy_mode_falls_back_to_catppuccin_when_there_are_no_colours_to_read() {
        let (_, theme) = start(AUTO, None);
        assert_eq!(theme.accent.fg, Some(CATPPUCCIN_ACCENT), "no Omarchy");

        let gone = Current::new();
        std::fs::remove_dir_all(gone.path()).unwrap();
        let (_, theme) = start(AUTO, Some(&gone));
        assert_eq!(theme.accent.fg, Some(CATPPUCCIN_ACCENT), "no directory");

        let (_, theme) = start(AUTO, Some(&Current::with_theme("nord")));
        assert_eq!(theme.accent.fg, Some(CATPPUCCIN_ACCENT), "no colors.toml");

        for broken in [
            "",
            "accent = ",
            "accent = \"#ff0000\"",
            "background = \"red\"\nforeground = \"#ffffff\"",
        ] {
            let (_, theme) = start(AUTO, Some(&Current::with_palette("mine", broken)));
            assert_eq!(theme.accent.fg, Some(CATPPUCCIN_ACCENT), "{broken:?}");
        }
    }

    #[test]
    fn the_retired_paper_theme_starts_as_catppuccin() {
        let (_, theme) = start("paper", None);
        assert_eq!(theme.accent.fg, Some(CATPPUCCIN_ACCENT));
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
        let omarchy = on_kanagawa();
        let (mut source, _) = start(AUTO, Some(&omarchy));
        assert!(source.poll().is_none(), "nothing has changed yet");

        switch(&omarchy, "2", "tokyonight-walls", TOKYO_NIGHT);
        let theme = source.poll().expect("Omarchy switched to tokyo-night");
        assert_eq!(theme.accent.fg, Some(TOKYO_NIGHT_ACCENT));
        assert!(source.poll().is_none(), "the switch is reported once");
    }

    #[test]
    fn a_switch_to_another_copy_of_the_same_palette_is_not_a_new_theme() {
        let omarchy = on_kanagawa();
        let (mut source, _) = start(AUTO, Some(&omarchy));
        switch(&omarchy, "2", "kanagawa-walls", KANAGAWA);
        assert!(source.poll().is_none());
        // Re-selecting the theme to cycle its wallpaper is not one either.
        switch(&omarchy, "3", "kanagawa-walls", KANAGAWA);
        assert!(source.poll().is_none());
    }

    #[test]
    fn a_theme_edited_and_applied_again_is_a_new_theme() {
        let omarchy = on_kanagawa();
        let (mut source, _) = start(AUTO, Some(&omarchy));
        let edited = KANAGAWA.replace("accent = \"#dcd7ba\"", "accent = \"#ffffff\"");
        switch(&omarchy, "2", "kanagawa", &edited);
        let theme = source.poll().expect("the palette changed under its name");
        assert_eq!(theme.accent.fg, Some(Color::Rgb(0xff, 0xff, 0xff)));
    }

    #[test]
    fn a_switch_whose_slug_has_not_landed_yet_is_waited_for() {
        let omarchy = on_kanagawa();
        let (mut source, _) = start(AUTO, Some(&omarchy));

        // The token is new but `theme.name` is mid-write (truncated).
        switch(&omarchy, "2", "", TOKYO_NIGHT);
        assert!(source.poll().is_none());

        omarchy.select("tokyo-night");
        let theme = source.poll().expect("the slug landed");
        assert_eq!(theme.accent.fg, Some(TOKYO_NIGHT_ACCENT));
    }

    #[test]
    fn a_switch_to_a_theme_with_no_colours_falls_back_and_a_switch_back_returns() {
        let omarchy = on_kanagawa();
        let (mut source, _) = start(AUTO, Some(&omarchy));

        switch(&omarchy, "2", "broken", "");
        assert_eq!(source.poll().unwrap().accent.fg, Some(CATPPUCCIN_ACCENT));
        switch(&omarchy, "3", "kanagawa", KANAGAWA);
        assert_eq!(source.poll().unwrap().accent.fg, Some(KANAGAWA_ACCENT));
    }

    #[test]
    fn a_theme_named_in_the_config_never_changes() {
        let omarchy = on_kanagawa();
        let (mut source, _) = start("catppuccin", Some(&omarchy));
        switch(&omarchy, "2", "tokyo-night", TOKYO_NIGHT);
        assert!(source.poll().is_none());
    }

    #[test]
    fn the_terminals_colour_depth_survives_a_switch() {
        let omarchy = on_kanagawa();
        let (mut source, theme) =
            ThemeSource::new(AUTO, false, Some(omarchy.path().to_path_buf())).unwrap();
        assert!(!theme.truecolor);
        switch(&omarchy, "2", "tokyo-night", TOKYO_NIGHT);
        let theme = source.poll().unwrap();
        assert!(!theme.truecolor);
        assert!(matches!(theme.accent.fg, Some(Color::Indexed(_))));
    }
}
