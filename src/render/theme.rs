use crate::error::{Error, Result};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

/// Every colour the interface and the card renderer draw with, resolved from
/// one named [`Palette`]. Every theme is dark: it lays `surface` / `raised` /
/// `selected` tints over whatever background the terminal already has, never a
/// full-screen fill, so a transparent terminal and kitty graphics both keep
/// working.
#[derive(Debug, Clone)]
pub struct Theme {
    pub cloze: Style,
    pub code: Style,
    pub link: Style,
    pub bold: Style,
    pub italic: Style,
    pub type_good: Style,
    pub type_bad: Style,
    pub type_missed: Style,
    /// Section and inline labels (`section-label`, `term-label`, …).
    pub label: Style,
    /// `tip-label`, so tips read differently from ordinary sections.
    pub tip: Style,
    pub dim: Style,
    pub chip: Style,
    pub rule: Style,
    /// The one accent: focus, the question state, the progress fill.
    pub accent: Style,
    /// The front of a card is a question being asked.
    pub state_front: Style,
    /// The back of a card is the answer.
    pub state_back: Style,
    /// again / hard / good / easy.
    pub grades: [Style; 4],
    pub queue_new: Style,
    pub queue_learn: Style,
    pub queue_review: Style,
    /// Accent-bold key letters outside a keycap: the pills' keys and the
    /// type-in prompt.
    pub key: Style,
    /// A key drawn as a keycap: accent letters on a raised tint.
    pub keycap: Style,
    /// Background-only: panels (the card, the deck list, the summary).
    pub surface: Style,
    /// Background-only: anything sitting on a panel (pills, the type-in
    /// field, count chips).
    pub raised: Style,
    /// Background-only: the selected picker row, one step above `raised`.
    pub selected: Style,
    /// Name of the built-in syntect theme that highlights code blocks on this
    /// palette's panels.
    pub syntax_theme: &'static str,
    /// Whether this palette is true RGB. Colours that do not come from the
    /// palette (syntax highlighting, `#rrggbb` style overrides, half-block
    /// images) are snapped by [`Theme::quantise`] when it is not.
    pub truecolor: bool,
}

type Rgb = (u8, u8, u8);

/// One theme's colours as plain RGB. The roles are the ones the interface
/// uses, so a theme is a table of values and the logic lives in one place.
struct Palette {
    /// Built-in syntect theme for code blocks.
    syntax_theme: &'static str,
    surface: Rgb,
    raised: Rgb,
    selected: Rgb,
    rule: Rgb,
    dim: Rgb,
    accent: Rgb,
    /// The answer side's colour.
    back: Rgb,
    red: Rgb,
    amber: Rgb,
    green: Rgb,
    /// The cool semantic colour: easy, and new cards in the queue counts.
    blue: Rgb,
    cloze: Rgb,
    code: Rgb,
    link: Rgb,
    label: Rgb,
    tip: Rgb,
}

/// Catppuccin Mocha. `surface` sits between base `#1e1e2e` and surface0,
/// `raised` is surface0 and `selected` surface1.
const CATPPUCCIN: Palette = Palette {
    syntax_theme: "base16-mocha.dark",
    surface: (39, 40, 57),
    raised: (49, 50, 68),
    selected: (69, 71, 90),
    rule: (69, 71, 90),
    dim: (127, 132, 156),
    accent: (203, 166, 247),
    back: (148, 226, 213),
    red: (243, 139, 168),
    amber: (250, 179, 135),
    green: (166, 227, 161),
    blue: (137, 180, 250),
    cloze: (137, 220, 235),
    code: (249, 226, 175),
    link: (180, 190, 254),
    label: (250, 179, 135),
    tip: (245, 194, 231),
};

/// Tokyo Night. Backgrounds and accents are the `--bg-*` and `--accent-*`
/// tokens of the `word-skills/focused` card stylesheet; `dim`, `selected` and
/// `label` are derived for legibility or have no token.
const TOKYO_NIGHT: Palette = Palette {
    syntax_theme: "base16-ocean.dark",
    surface: (36, 40, 59),
    raised: (45, 51, 80),
    selected: (59, 66, 97),
    rule: (59, 66, 97),
    dim: (115, 122, 162),
    accent: (122, 162, 247),
    back: (158, 206, 106),
    red: (247, 118, 142),
    amber: (224, 175, 104),
    green: (158, 206, 106),
    blue: (125, 207, 255),
    cloze: (125, 207, 255),
    code: (224, 175, 104),
    link: (122, 162, 247),
    label: (255, 158, 100),
    tip: (187, 154, 247),
};

/// Kanagawa. The colours are Omarchy's `kanagawa` `colors.toml` keys except
/// where one is too dim to read on the panel (under 3:1) or has no good
/// counterpart: `red` is waveRed (`#c34043` is 2.8:1, `#e82424` is harsh),
/// `dim` is fujiGray lifted to 4:1, `tip` is sakuraPink (Omarchy has no pink,
/// and its `bright_magenta` is nearly the accent), and `accent` is oniViolet
/// (Omarchy's `accent` is its foreground). The panels are Kanagawa's ink ramp
/// (sumiInk4, sumiInk5) rather than Omarchy's blue `lighter_background`, so
/// they stay warm over the terminal's sumiInk3 `#1f1f28`.
const KANAGAWA: Palette = Palette {
    syntax_theme: "base16-eighties.dark",
    surface: (42, 42, 55),
    raised: (54, 54, 70),
    selected: (45, 79, 103),
    rule: (45, 79, 103),
    dim: (138, 137, 128),
    accent: (149, 127, 184),
    back: (122, 168, 159),
    red: (228, 104, 118),
    amber: (192, 163, 110),
    green: (118, 148, 106),
    blue: (126, 156, 216),
    cloze: (127, 180, 202),
    code: (230, 195, 132),
    link: (126, 156, 216),
    label: (193, 113, 88),
    tip: (210, 126, 153),
};

/// Every built-in theme, `catppuccin` (what `omarchy` falls back to) first.
/// `theme = "…"` accepts exactly these names (plus `omarchy`, see
/// `ThemeSource`), so a theme is one palette const and one row here; to have
/// Omarchy's theme of the same name picked automatically it also needs a row
/// in `omarchy::detect`.
const THEMES: [(&str, &Palette); 3] = [
    ("catppuccin", &CATPPUCCIN),
    ("tokyo-night", &TOKYO_NIGHT),
    ("kanagawa", &KANAGAWA),
];

/// The palette names `theme = "…"` accepts besides `omarchy`, `catppuccin`
/// (the fallback) first.
pub fn theme_names() -> impl Iterator<Item = &'static str> {
    THEMES.iter().map(|(name, _)| *name)
}

/// Nearest xterm-256 palette index for an RGB colour: the 6x6x6 cube or the
/// 24-step grey ramp, whichever is closer. The 16 system colours are never
/// chosen because terminals let users redefine them.
pub(crate) fn rgb_to_256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let nearest = |v: u8| -> usize {
        (0..LEVELS.len())
            .min_by_key(|&i| (i32::from(v) - LEVELS[i]).abs())
            .unwrap_or(0)
    };
    let (ri, gi, bi) = (nearest(r), nearest(g), nearest(b));
    let dist = |(cr, cg, cb): (i32, i32, i32)| -> i32 {
        let (dr, dg, db) = (i32::from(r) - cr, i32::from(g) - cg, i32::from(b) - cb);
        dr * dr + dg * dg + db * db
    };
    let cube_d = dist((LEVELS[ri], LEVELS[gi], LEVELS[bi]));

    let avg = (i32::from(r) + i32::from(g) + i32::from(b)) / 3;
    let step = ((avg - 8 + 5) / 10).clamp(0, 23);
    let grey = 8 + 10 * step;
    let grey_d = dist((grey, grey, grey));

    if grey_d < cube_d {
        232 + step as u8
    } else {
        (16 + 36 * ri + 6 * gi + bi) as u8
    }
}

/// True when `COLORTERM` advertises 24-bit colour. Read once at startup.
pub fn supports_truecolor() -> bool {
    std::env::var("COLORTERM")
        .map(|v| {
            let v = v.to_ascii_lowercase();
            v.contains("truecolor") || v.contains("24bit")
        })
        .unwrap_or(false)
}

impl Theme {
    /// Snaps every RGB colour left in a drawn frame to the 256-colour cube on
    /// a terminal that did not advertise truecolor. The palette is already
    /// built from indexed colours there, so this catches what it does not
    /// own: highlighted code, `#rrggbb` overrides, and half-block images.
    pub fn quantise(&self, buf: &mut Buffer) {
        if self.truecolor {
            return;
        }
        let snap = |c: Color| match c {
            Color::Rgb(r, g, b) => Color::Indexed(rgb_to_256(r, g, b)),
            other => other,
        };
        for cell in buf.content.iter_mut() {
            cell.fg = snap(cell.fg);
            cell.bg = snap(cell.bg);
        }
    }

    /// The theme `name` (one of [`theme_names`]) for this terminal: true RGB
    /// when `truecolor`, otherwise the same colours snapped to the 256-colour
    /// cube. An unknown name is a config error that lists the valid ones.
    pub fn named(name: &str, truecolor: bool) -> Result<Theme> {
        let (_, palette) = THEMES
            .iter()
            .find(|(known, _)| *known == name)
            .ok_or_else(|| {
                Error::Config(format!(
                    "unknown theme {name:?} (expected one of: {})",
                    theme_names().collect::<Vec<_>>().join(", ")
                ))
            })?;
        Ok(Theme::build(palette, truecolor))
    }

    fn build(p: &Palette, truecolor: bool) -> Theme {
        let tone = |(r, g, b): Rgb| -> Color {
            if truecolor {
                Color::Rgb(r, g, b)
            } else {
                Color::Indexed(rgb_to_256(r, g, b))
            }
        };
        let fg = |c: Rgb| Style::default().fg(tone(c));
        let bg = |c: Rgb| Style::default().bg(tone(c));
        let bold = Modifier::BOLD;

        Theme {
            cloze: fg(p.cloze).add_modifier(bold),
            code: fg(p.code),
            link: fg(p.link).add_modifier(Modifier::UNDERLINED),
            bold: Style::default().add_modifier(bold),
            italic: Style::default().add_modifier(Modifier::ITALIC),
            type_good: fg(p.green),
            type_bad: fg(p.red),
            type_missed: fg(p.amber).add_modifier(Modifier::UNDERLINED),
            label: fg(p.label).add_modifier(bold),
            tip: fg(p.tip).add_modifier(bold),
            dim: fg(p.dim),
            chip: fg(p.dim),
            rule: fg(p.rule),
            accent: fg(p.accent),
            state_front: fg(p.accent).add_modifier(bold),
            state_back: fg(p.back).add_modifier(bold),
            grades: [fg(p.red), fg(p.amber), fg(p.green), fg(p.blue)],
            queue_new: fg(p.blue),
            queue_learn: fg(p.red),
            queue_review: fg(p.green),
            key: fg(p.accent).add_modifier(bold),
            keycap: fg(p.accent).patch(bg(p.raised)).add_modifier(bold),
            surface: bg(p.surface),
            raised: bg(p.raised),
            selected: bg(p.selected),
            syntax_theme: p.syntax_theme,
            truecolor,
        }
    }
}

impl Default for Theme {
    /// Catppuccin Mocha in truecolor, so anything built without an
    /// environment (tests, tools) is deterministic. The app builds its theme
    /// with [`Theme::named`] from the config.
    fn default() -> Self {
        Theme::build(&CATPPUCCIN, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    #[test]
    fn quantiser_snaps_to_the_nearest_xterm_256_index() {
        // Exact cube corners and an exact cube interior point.
        assert_eq!(rgb_to_256(255, 0, 0), 196);
        assert_eq!(rgb_to_256(0, 0, 0), 16);
        assert_eq!(rgb_to_256(95, 135, 175), 67);
        // 128 grey is exactly on the grey ramp (8 + 10 * 12) and 7 off the
        // nearest cube level, so the ramp must win.
        assert_eq!(rgb_to_256(128, 128, 128), 244);
    }

    fn palette_styles(t: &Theme) -> Vec<Style> {
        let mut styles = vec![
            t.cloze,
            t.code,
            t.link,
            t.type_good,
            t.type_bad,
            t.type_missed,
            t.label,
            t.tip,
            t.dim,
            t.chip,
            t.rule,
            t.accent,
            t.state_front,
            t.state_back,
            t.queue_new,
            t.queue_learn,
            t.queue_review,
            t.key,
            t.keycap,
            t.surface,
            t.raised,
            t.selected,
        ];
        styles.extend(t.grades);
        styles
    }

    #[test]
    fn every_named_theme_builds_and_is_distinct() {
        let accents: Vec<_> = theme_names()
            .map(|name| {
                let t = Theme::named(name, true).unwrap_or_else(|e| panic!("{name}: {e}"));
                // A role left at `Style::default()` would silently inherit the
                // terminal's colour instead of the theme's.
                for (role, style) in [
                    ("accent", t.accent),
                    ("dim", t.dim),
                    ("rule", t.rule),
                    ("surface", t.surface),
                    ("raised", t.raised),
                    ("selected", t.selected),
                ] {
                    assert!(
                        style.fg.is_some() || style.bg.is_some(),
                        "{name}: {role} is unset"
                    );
                }
                t.accent.fg
            })
            .collect();
        let mut unique = accents.clone();
        unique.dedup();
        assert_eq!(unique.len(), accents.len(), "two themes share an accent");
    }

    #[test]
    fn the_default_theme_is_catppuccin_mocha_with_a_mauve_accent() {
        assert_eq!(Theme::default().accent.fg, Some(Color::Rgb(203, 166, 247)));
        assert_eq!(
            Theme::named("catppuccin", true).unwrap().accent,
            Theme::default().accent
        );
    }

    /// WCAG relative luminance of an RGB colour.
    fn luminance(c: Color) -> f64 {
        let Color::Rgb(r, g, b) = c else {
            panic!("{c:?} is not RGB");
        };
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }

    #[test]
    fn every_text_colour_is_readable_on_its_themes_panel() {
        for name in theme_names() {
            let t = Theme::named(name, true).unwrap();
            let panel = luminance(t.surface.bg.unwrap());
            let mut inks = vec![
                ("accent", t.accent),
                ("dim", t.dim),
                ("cloze", t.cloze),
                ("code", t.code),
                ("link", t.link),
                ("label", t.label),
                ("tip", t.tip),
                ("state_back", t.state_back),
                ("type_good", t.type_good),
                ("type_bad", t.type_bad),
                ("type_missed", t.type_missed),
                ("queue_new", t.queue_new),
                ("queue_learn", t.queue_learn),
                ("queue_review", t.queue_review),
            ];
            for (i, grade) in t.grades.into_iter().enumerate() {
                inks.push((["again", "hard", "good", "easy"][i], grade));
            }
            for (role, style) in inks {
                let ink = luminance(style.fg.unwrap());
                let (hi, lo) = if ink > panel {
                    (ink, panel)
                } else {
                    (panel, ink)
                };
                let contrast = (hi + 0.05) / (lo + 0.05);
                assert!(
                    contrast >= 3.0,
                    "{name}: {role} is {contrast:.2}:1 on the panel, under 3:1"
                );
            }
        }
    }

    #[test]
    fn kanagawa_is_selectable_with_a_violet_accent_and_ink_panels() {
        assert!(theme_names().any(|n| n == "kanagawa"));
        let t = Theme::named("kanagawa", true).unwrap();
        // oniViolet `#957fb8`: Omarchy's kanagawa `accent` is its foreground,
        // which would make the accent indistinguishable from plain text.
        assert_eq!(t.accent.fg, Some(Color::Rgb(0x95, 0x7f, 0xb8)));
        // sumiInk4 `#2a2a37`, the panel, over the terminal's `#1f1f28`.
        assert_eq!(t.surface.bg, Some(Color::Rgb(0x2a, 0x2a, 0x37)));
    }

    #[test]
    fn an_unknown_theme_names_the_valid_ones() {
        let err = Theme::named("solarized", true).unwrap_err().to_string();
        assert!(err.contains("solarized"), "{err}");
        for name in theme_names() {
            assert!(err.contains(name), "{name} missing from: {err}");
        }
    }

    #[test]
    fn without_truecolor_no_palette_colour_is_rgb_in_any_theme() {
        for name in theme_names() {
            let t = Theme::named(name, false).unwrap();
            for style in palette_styles(&t) {
                for c in [style.fg, style.bg].into_iter().flatten() {
                    assert!(
                        matches!(c, Color::Indexed(_)),
                        "{name}: {c:?} would be mis-rendered on a 256-colour terminal"
                    );
                }
            }
        }
    }

    #[test]
    fn every_theme_names_a_syntax_theme_that_exists() {
        // `Highlighter` falls back to a default for an unknown name, which
        // would hide a typo here: the code would just look like another
        // theme's.
        let known = syntect::highlighting::ThemeSet::load_defaults().themes;
        for name in theme_names() {
            let syntax = Theme::named(name, true).unwrap().syntax_theme;
            assert!(
                known.contains_key(syntax),
                "{name}: no syntect theme {syntax:?}"
            );
        }
    }

    #[test]
    fn rgb_a_drawn_frame_carries_is_snapped_without_truecolor_and_kept_with_it() {
        let paint = || {
            let mut buf = Buffer::empty(Rect::new(0, 0, 2, 1));
            buf[(0, 0)]
                .set_fg(Color::Rgb(255, 0, 0))
                .set_bg(Color::Rgb(0, 0, 0));
            buf[(1, 0)].set_fg(Color::Green);
            buf
        };
        let mut buf = paint();
        Theme::named("catppuccin", false)
            .unwrap()
            .quantise(&mut buf);
        assert_eq!(buf[(0, 0)].fg, Color::Indexed(196));
        assert_eq!(buf[(0, 0)].bg, Color::Indexed(16));
        assert_eq!(buf[(1, 0)].fg, Color::Green, "named colours are not RGB");

        let mut buf = paint();
        Theme::named("catppuccin", true).unwrap().quantise(&mut buf);
        assert_eq!(buf[(0, 0)].fg, Color::Rgb(255, 0, 0));
    }
}
