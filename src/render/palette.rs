//! A theme's raw colours, read from a `colors.toml` in Omarchy's format.
//!
//! The three themes a config can name are Omarchy's own files, compiled in, so
//! a named theme and a followed one go through the same code.

use ratatui::style::Color;

/// The colours tanki draws with, under Omarchy's names for them. Which one
/// paints what is `Theme`'s business.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub background: Rgb,
    pub foreground: Rgb,
    pub accent: Rgb,
    pub selection: Rgb,
    pub muted: Rgb,
    pub red: Rgb,
    pub yellow: Rgb,
    pub green: Rgb,
    pub blue: Rgb,
    pub magenta: Rgb,
    pub cyan: Rgb,
    pub bright_red: Rgb,
    pub bright_yellow: Rgb,
    pub bright_green: Rgb,
    pub bright_blue: Rgb,
    pub bright_magenta: Rgb,
}

pub type Rgb = (u8, u8, u8);

const CATPPUCCIN: &str = include_str!("palettes/catppuccin.toml");

/// The themes `theme = "…"` accepts by name, besides `omarchy`.
const NAMED: [(&str, &str); 3] = [
    ("catppuccin", CATPPUCCIN),
    ("tokyo-night", include_str!("palettes/tokyo-night.toml")),
    ("kanagawa", include_str!("palettes/kanagawa.toml")),
];

/// The names `theme = "…"` accepts besides `omarchy`.
pub fn theme_names() -> impl Iterator<Item = &'static str> {
    NAMED.iter().map(|(name, _)| *name)
}

impl Palette {
    /// The built-in palette called `name`, one of [`theme_names`].
    pub fn named(name: &str) -> Option<Palette> {
        let (_, text) = NAMED.iter().find(|(known, _)| *known == name)?;
        Palette::parse(text)
    }

    /// The palette in a `colors.toml`, or `None` when it is not TOML or does
    /// not say what the background and foreground are.
    ///
    /// Anything else may be missing. A theme older than `colors.toml` has one
    /// Omarchy generated from its Alacritty config, which numbers the terminal
    /// colours (`color0` to `color15`) instead of naming them. Failing that, a
    /// bright colour falls back to its plain one and the rest to what is
    /// nearest in purpose.
    pub fn parse(text: &str) -> Option<Palette> {
        let table = text.parse::<toml::Table>().ok()?;
        let key = |name: &str| hex(table.get(name)?.as_str()?);
        let stop = |name: &str, number: usize| key(name).or_else(|| key(&format!("color{number}")));

        let background = stop("background", 0)?;
        let foreground = stop("foreground", 7)?;
        let plain = |name, number| stop(name, number).unwrap_or(foreground);
        let (red, yellow, green) = (plain("red", 1), plain("yellow", 3), plain("green", 2));
        let (blue, magenta, cyan) = (plain("blue", 4), plain("magenta", 5), plain("cyan", 6));
        Some(Palette {
            background,
            foreground,
            accent: key("accent").unwrap_or(blue),
            selection: key("selection").unwrap_or(mix(background, foreground, 0.2)),
            muted: plain("muted", 8),
            red,
            yellow,
            green,
            blue,
            magenta,
            cyan,
            bright_red: stop("bright_red", 9).unwrap_or(red),
            bright_yellow: stop("bright_yellow", 11).unwrap_or(yellow),
            bright_green: stop("bright_green", 10).unwrap_or(green),
            bright_blue: stop("bright_blue", 12).unwrap_or(blue),
            bright_magenta: stop("bright_magenta", 13).unwrap_or(magenta),
        })
    }
}

impl Default for Palette {
    /// Catppuccin, which tanki uses when there is no theme to follow.
    fn default() -> Self {
        Palette::parse(CATPPUCCIN).expect("the built-in palette is a valid colors.toml")
    }
}

/// `#rrggbb`, the only form Omarchy writes a palette colour in.
pub fn hex(text: &str) -> Option<Rgb> {
    let digits = text.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some((byte(0)?, byte(2)?, byte(4)?))
}

/// `from` moved `share` of the way (0 to 1) toward `to`.
pub fn mix(from: Rgb, to: Rgb, share: f64) -> Rgb {
    let blend = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share).round() as u8;
    (
        blend(from.0, to.0),
        blend(from.1, to.1),
        blend(from.2, to.2),
    )
}

/// WCAG contrast for text, and for lines and bars.
pub const TEXT: f64 = 4.5;
pub const SHAPE: f64 = 3.0;

/// `ink`, or the nearest lighter or darker shade of it that reaches `minimum`
/// contrast on every one of `surfaces`. The hue stays; the strength of the
/// colour only gives way where the screen cannot show it that light or dark.
///
/// `shown` is what the terminal makes of a colour, so on a 256-colour terminal
/// the shade is judged after snapping.
pub fn readable(ink: Rgb, surfaces: &[Rgb], minimum: f64, shown: impl Fn(Rgb) -> Rgb) -> Rgb {
    let worst = |c: Rgb| {
        surfaces
            .iter()
            .map(|&s| contrast(shown(c), s))
            .fold(f64::INFINITY, f64::min)
    };
    if worst(ink) >= minimum {
        return ink;
    }
    const STEPS: i32 = 100;
    let (white, black) = ((255, 255, 255), (0, 0, 0));
    let (pole, toward) = if worst(white) >= worst(black) {
        (white, 1.0)
    } else {
        (black, -1.0)
    };
    let [lightness, a, b] = oklab(ink);
    (1..=STEPS)
        .map(|i| lightness + toward * f64::from(i) / f64::from(STEPS))
        .take_while(|l| (0.0..=1.0).contains(l))
        .map(|l| in_gamut([l, a, b]))
        .find(|&c| worst(c) >= minimum)
        .unwrap_or(pole)
}

/// WCAG contrast ratio, from 1 (the same) to 21 (black on white).
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let luminance = |c: Rgb| {
        let [r, g, b] = linear(c);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// sRGB channels as linear light.
fn linear((r, g, b): Rgb) -> [f64; 3] {
    [r, g, b].map(|v| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// A colour in OKLab: lightness, then the two axes whose angle is its hue.
/// Björn Ottosson's matrices, <https://bottosson.github.io/posts/oklab/>.
fn oklab(c: Rgb) -> [f64; 3] {
    let [r, g, b] = linear(c);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

/// An OKLab colour as sRGB, made only as much paler as it takes for sRGB to
/// have it.
fn in_gamut([lightness, a, b]: [f64; 3]) -> Rgb {
    const STEPS: i32 = 50;
    (0..=STEPS)
        .map(|i| 1.0 - f64::from(i) / f64::from(STEPS))
        .find_map(|strength| srgb([lightness, a * strength, b * strength]))
        // Only black and white themselves can miss, by a rounding error.
        .unwrap_or(if lightness > 0.5 {
            (255, 255, 255)
        } else {
            (0, 0, 0)
        })
}

/// An OKLab colour as sRGB, or `None` when sRGB does not have it.
fn srgb([lightness, a, b]: [f64; 3]) -> Option<Rgb> {
    let l = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (lightness - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    let channel = |v: f64| {
        if !(-0.0005..=1.0005).contains(&v) {
            return None;
        }
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        Some((v * 255.0).round() as u8)
    };
    Some((
        channel(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s)?,
        channel(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s)?,
        channel(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)?,
    ))
}

/// Nearest xterm-256 palette index for an RGB colour: the 6x6x6 cube or the
/// 24-step grey ramp, whichever is closer. The 16 system colours are never
/// chosen because terminals let users redefine them.
pub fn rgb_to_256((r, g, b): Rgb) -> u8 {
    let nearest = |v: u8| -> usize {
        (0..CUBE.len())
            .min_by_key(|&i| (i32::from(v) - i32::from(CUBE[i])).abs())
            .unwrap_or(0)
    };
    let (ri, gi, bi) = (nearest(r), nearest(g), nearest(b));
    let dist = |(cr, cg, cb): Rgb| -> i32 {
        let (dr, dg, db) = (
            i32::from(r) - i32::from(cr),
            i32::from(g) - i32::from(cg),
            i32::from(b) - i32::from(cb),
        );
        dr * dr + dg * dg + db * db
    };
    let cube_d = dist((CUBE[ri], CUBE[gi], CUBE[bi]));

    let avg = (i32::from(r) + i32::from(g) + i32::from(b)) / 3;
    let step = ((avg - 8 + 5) / 10).clamp(0, 23) as u8;
    let grey = 8 + 10 * step;
    if dist((grey, grey, grey)) < cube_d {
        232 + step
    } else {
        (16 + 36 * ri + 6 * gi + bi) as u8
    }
}

/// The levels of the xterm-256 colour cube.
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// The colour a palette index from [`rgb_to_256`] is drawn in.
pub fn rgb_of_256(index: u8) -> Rgb {
    if index >= 232 {
        let grey = 8 + 10 * (index - 232);
        return (grey, grey, grey);
    }
    let i = usize::from(index.saturating_sub(16));
    (CUBE[i / 36], CUBE[i / 6 % 6], CUBE[i % 6])
}

/// The RGB behind a colour tanki resolved itself; `None` for the terminal's
/// own named colours, whose values only the terminal knows.
pub fn rgb_of(color: Color) -> Option<Rgb> {
    match color {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        Color::Indexed(index) if index >= 16 => Some(rgb_of_256(index)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiser_snaps_to_the_nearest_xterm_256_index() {
        // Exact cube corners and an exact cube interior point.
        assert_eq!(rgb_to_256((255, 0, 0)), 196);
        assert_eq!(rgb_to_256((0, 0, 0)), 16);
        assert_eq!(rgb_to_256((95, 135, 175)), 67);
        // 128 grey is exactly on the grey ramp (8 + 10 * 12) and 7 off the
        // nearest cube level, so the ramp must win.
        assert_eq!(rgb_to_256((128, 128, 128)), 244);
    }
}
