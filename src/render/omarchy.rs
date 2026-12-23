//! Reads which theme Omarchy has selected, so `theme = "omarchy"` can follow it.
//!
//! Omarchy keeps its live state in `$XDG_STATE_HOME/omarchy/current/`:
//! `theme.name` (the slug), `theme.generation` (rewritten after every switch)
//! and `theme/colors.toml` (the palette, with a `mode` key). Nothing here
//! needs Omarchy installed: a missing directory just means "not Omarchy".

use std::path::{Path, PathBuf};

/// Omarchy's `current` directory, whether or not it exists.
pub fn current_dir() -> Option<PathBuf> {
    let dirs = directories::BaseDirs::new()?;
    Some(dirs.state_dir()?.join("omarchy").join("current"))
}

/// The tanki theme that matches the Omarchy theme selected in `current`, or
/// `None` when there is none: not Omarchy, a theme tanki has no palette for,
/// or a light one (every tanki theme is dark).
pub fn detect(current: &Path) -> Option<&'static str> {
    /// Slug prefixes, compared with case and separators removed so that
    /// `tokyo-night` and a user's `tokyonight-walls` both read `tokyonight`.
    /// A user copy keeps the palette and only renames the wallpapers, so the
    /// prefix, not the whole slug, names the palette.
    const PALETTES: [(&str, &str); 3] = [
        ("catppuccin", "catppuccin"),
        ("tokyonight", "tokyo-night"),
        ("kanagawa", "kanagawa"),
    ];

    let slug = read_trimmed(&current.join("theme.name"))?;
    let slug: String = slug
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    // Catppuccin's light flavour shares the prefix; its colors.toml says
    // `mode = "light"` too, but the name alone is enough when that is missing.
    if slug.contains("latte") || is_light(current) {
        return None;
    }
    PALETTES
        .iter()
        .find(|(prefix, _)| slug.starts_with(prefix))
        .map(|(_, theme)| *theme)
}

/// What a poller compares to learn that Omarchy switched theme: the
/// generation token and the slug together. `omarchy-theme-set` writes
/// `theme.generation` first and `theme.name` a moment later (truncating it
/// first), so the token alone can be read while the slug is still the old
/// one. `None` while the slug is unreadable or empty, so a caller waits for
/// the switch to finish instead of acting on half of it.
pub fn stamp(current: &Path) -> Option<String> {
    let slug = read_trimmed(&current.join("theme.name")).filter(|slug| !slug.is_empty())?;
    let generation = read_trimmed(&current.join("theme.generation")).unwrap_or_default();
    Some(format!("{generation}|{slug}"))
}

fn read_trimmed(path: &Path) -> Option<String> {
    Some(std::fs::read_to_string(path).ok()?.trim().to_string())
}

/// Whether the palette Omarchy generated everything from declares itself light.
fn is_light(current: &Path) -> bool {
    std::fs::read_to_string(current.join("theme").join("colors.toml"))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .and_then(|table| table.get("mode")?.as_str().map(|m| m == "light"))
        .unwrap_or(false)
}

#[cfg(test)]
pub(crate) mod fixture {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// An Omarchy `current` directory in the system temp dir, removed on drop.
    pub struct Current(PathBuf);

    impl Current {
        pub fn new() -> Current {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "tanki-omarchy-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(dir.join("theme")).unwrap();
            Current(dir)
        }

        /// A directory where Omarchy has selected `slug`.
        pub fn with_theme(slug: &str) -> Current {
            let current = Current::new();
            current.select(slug);
            current
        }

        pub fn select(&self, slug: &str) {
            std::fs::write(self.0.join("theme.name"), slug).unwrap();
        }

        pub fn set_mode(&self, mode: &str) {
            std::fs::write(
                self.0.join("theme").join("colors.toml"),
                format!("mode = \"{mode}\"\naccent = \"#7aa2f7\"\n"),
            )
            .unwrap();
        }

        pub fn set_generation(&self, token: &str) {
            std::fs::write(self.0.join("theme.generation"), token).unwrap();
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Current {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::Current;
    use super::*;

    fn detected(slug: &str) -> Option<&'static str> {
        let current = Current::with_theme(slug);
        detect(current.path())
    }

    #[test]
    fn the_three_themes_are_found_by_slug() {
        assert_eq!(detected("catppuccin"), Some("catppuccin"));
        assert_eq!(detected("tokyo-night"), Some("tokyo-night"));
        assert_eq!(detected("kanagawa"), Some("kanagawa"));
    }

    #[test]
    fn every_theme_it_detects_is_a_built_in_palette() {
        // `PALETTES` repeats the names in `theme::THEMES`; a typo here would
        // hand `Theme::named` a name that does not exist.
        let known: Vec<_> = crate::render::theme_names().collect();
        for slug in ["catppuccin", "tokyo-night", "kanagawa"] {
            let name = detected(slug).expect(slug);
            assert!(known.contains(&name), "{name} is not in {known:?}");
        }
    }

    #[test]
    fn a_user_copy_with_its_own_wallpapers_is_found_too() {
        // `omarchy theme dir` copies like these keep the palette but not the
        // slug, and the second drops the hyphen.
        assert_eq!(detected("kanagawa-walls"), Some("kanagawa"));
        assert_eq!(detected("tokyonight-walls"), Some("tokyo-night"));
        assert_eq!(detected("catppuccin-walls"), Some("catppuccin"));
    }

    #[test]
    fn the_slug_is_read_the_way_omarchy_writes_it() {
        assert_eq!(detected("Kanagawa-Walls\n"), Some("kanagawa"));
    }

    #[test]
    fn a_theme_with_no_tanki_palette_is_not_detected() {
        assert_eq!(detected("rose-pine"), None);
        assert_eq!(detected("nord"), None);
        assert_eq!(detected(""), None);
    }

    #[test]
    fn light_themes_are_not_detected_even_under_a_matching_name() {
        assert_eq!(detected("catppuccin-latte"), None);
        let current = Current::with_theme("kanagawa-lotus");
        current.set_mode("light");
        assert_eq!(detect(current.path()), None);
        current.set_mode("dark");
        assert_eq!(detect(current.path()), Some("kanagawa"));
    }

    #[test]
    fn no_omarchy_means_no_theme() {
        let missing = std::env::temp_dir().join("tanki-omarchy-does-not-exist");
        assert_eq!(detect(&missing), None);
        assert_eq!(stamp(&missing), None);
    }

    #[test]
    fn the_stamp_changes_when_either_half_of_a_switch_lands() {
        let current = Current::with_theme("kanagawa");
        let before = stamp(current.path()).expect("a slug is enough for a stamp");
        assert_eq!(stamp(current.path()).as_ref(), Some(&before), "stable");

        // The token lands first, and the slug is still the old one.
        current.set_generation("127968-1\n");
        let token_only = stamp(current.path()).unwrap();
        assert_ne!(token_only, before);

        // Then the slug lands, with the token unchanged.
        current.select("tokyo-night");
        assert_ne!(stamp(current.path()).unwrap(), token_only);
    }

    #[test]
    fn a_slug_caught_mid_write_has_no_stamp() {
        // `echo > theme.name` truncates before it writes.
        let current = Current::with_theme("");
        current.set_generation("127968-1\n");
        assert_eq!(stamp(current.path()), None);
    }
}
