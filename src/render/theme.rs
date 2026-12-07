use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

/// Every colour the interface and the card renderer draw with. One fixed dark
/// palette: slate neutrals, a single indigo accent, and desaturated semantic
/// colours that appear only where they mean something (grades, queue counts,
/// type-answer diffs).
///
/// Backgrounds are `surface` / `raised` tints laid over whatever background the
/// terminal already has, never a full-screen fill, so a transparent terminal
/// and kitty graphics both keep working.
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
    /// Peach; section and inline labels (`section-label`, `term-label`, …).
    pub label: Style,
    /// Pink; `tip-label`, so tips read differently from ordinary sections.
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
    /// Background-only: anything sitting on a panel (selected row, pills,
    /// the type-in field, count chips).
    pub raised: Style,
    /// Whether this palette is true RGB. Colours that do not come from the
    /// palette (syntax highlighting, `#rrggbb` style overrides, half-block
    /// images) are snapped by [`Theme::quantise`] when it is not.
    pub truecolor: bool,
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

    /// The palette for this terminal: truecolor when it is advertised,
    /// otherwise the same colours snapped to the 256-colour cube.
    pub fn detect() -> Theme {
        Theme::new(supports_truecolor())
    }

    pub fn new(truecolor: bool) -> Theme {
        let tone = |r: u8, g: u8, b: u8| -> Color {
            if truecolor {
                Color::Rgb(r, g, b)
            } else {
                Color::Indexed(rgb_to_256(r, g, b))
            }
        };
        let fg = |c: Color| Style::default().fg(c);

        let surface = tone(28, 33, 48);
        let raised = tone(40, 47, 66);
        let rule = tone(58, 66, 88);
        let dim = tone(122, 131, 152);
        let accent = tone(124, 140, 248);
        let teal = tone(95, 194, 180);
        let red = tone(224, 122, 133);
        let amber = tone(217, 163, 95);
        let green = tone(111, 191, 142);
        let blue = tone(107, 167, 224);

        Theme {
            cloze: fg(tone(127, 209, 224)).add_modifier(Modifier::BOLD),
            code: fg(tone(217, 201, 143)),
            link: fg(tone(126, 166, 240)).add_modifier(Modifier::UNDERLINED),
            bold: Style::default().add_modifier(Modifier::BOLD),
            italic: Style::default().add_modifier(Modifier::ITALIC),
            type_good: fg(green),
            type_bad: fg(red),
            type_missed: fg(amber).add_modifier(Modifier::UNDERLINED),
            label: fg(tone(224, 169, 125)).add_modifier(Modifier::BOLD),
            tip: fg(tone(217, 154, 196)).add_modifier(Modifier::BOLD),
            dim: fg(dim),
            chip: fg(dim),
            rule: fg(rule),
            accent: fg(accent),
            state_front: fg(accent).add_modifier(Modifier::BOLD),
            state_back: fg(teal).add_modifier(Modifier::BOLD),
            grades: [fg(red), fg(amber), fg(green), fg(blue)],
            queue_new: fg(blue),
            queue_learn: fg(red),
            queue_review: fg(green),
            key: fg(accent).add_modifier(Modifier::BOLD),
            keycap: fg(accent).bg(raised).add_modifier(Modifier::BOLD),
            surface: Style::default().bg(surface),
            raised: Style::default().bg(raised),
            truecolor,
        }
    }
}

impl Default for Theme {
    /// Truecolor, so anything built without an environment (tests, tools) is
    /// deterministic. The app itself builds its theme with [`Theme::detect`].
    fn default() -> Self {
        Theme::new(true)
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

    #[test]
    fn without_truecolor_no_palette_colour_is_rgb() {
        let t = Theme::new(false);
        let styles = [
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
        ]
        .into_iter()
        .chain(t.grades);
        for style in styles {
            for c in [style.fg, style.bg].into_iter().flatten() {
                assert!(
                    matches!(c, Color::Indexed(_)),
                    "{c:?} would be mis-rendered on a 256-colour terminal"
                );
            }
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
        Theme::new(false).quantise(&mut buf);
        assert_eq!(buf[(0, 0)].fg, Color::Indexed(196));
        assert_eq!(buf[(0, 0)].bg, Color::Indexed(16));
        assert_eq!(buf[(1, 0)].fg, Color::Green, "named colours are not RGB");

        let mut buf = paint();
        Theme::new(true).quantise(&mut buf);
        assert_eq!(buf[(0, 0)].fg, Color::Rgb(255, 0, 0));
    }
}
