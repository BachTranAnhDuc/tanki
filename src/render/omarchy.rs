//! Reads which theme Omarchy has selected, so `theme = "omarchy"` can follow it.
//!
//! Omarchy keeps its live state in `$XDG_STATE_HOME/omarchy/current/`:
//! `theme.name` (the slug), `theme.generation` (rewritten after every switch)
//! and `theme/colors.toml` (the palette, with a `mode` key). Nothing here
//! needs Omarchy installed: a missing directory just means "not Omarchy".

use crate::render::palette::Palette;
use std::path::{Path, PathBuf};

/// Omarchy's `current` directory, whether or not it exists.
pub fn current_dir() -> Option<PathBuf> {
    let dirs = directories::BaseDirs::new()?;
    Some(dirs.state_dir()?.join("omarchy").join("current"))
}

/// The palette of the theme Omarchy has selected in `current`, or `None` when
/// there is none to read: not Omarchy, or a `colors.toml` that is missing or
/// broken.
pub fn palette(current: &Path) -> Option<Palette> {
    let text = std::fs::read_to_string(current.join("theme").join("colors.toml")).ok()?;
    Palette::parse(&text)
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

        /// A directory where Omarchy has selected `slug`, whose palette is
        /// the `colors.toml` text `palette`.
        pub fn with_palette(slug: &str, palette: &str) -> Current {
            let current = Current::with_theme(slug);
            current.set_palette(palette);
            current
        }

        pub fn set_palette(&self, palette: &str) {
            std::fs::write(self.0.join("theme").join("colors.toml"), palette).unwrap();
        }

        pub fn select(&self, slug: &str) {
            std::fs::write(self.0.join("theme.name"), slug).unwrap();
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

    #[test]
    fn no_omarchy_means_no_theme() {
        let missing = std::env::temp_dir().join("tanki-omarchy-does-not-exist");
        assert_eq!(palette(&missing), None);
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
