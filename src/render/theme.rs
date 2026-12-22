use crate::render::palette::{
    mix, readable, rgb_of, rgb_of_256, rgb_to_256, Palette, Rgb, SHAPE, TEXT,
};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

/// Every colour the interface and the card renderer draw with, resolved from
/// one [`Palette`]. It lays `surface` / `raised` / `selected` tints over
/// whatever background the terminal already has, never a full-screen fill, so
/// a transparent terminal and kitty graphics both keep working.
#[derive(Debug, Clone)]
pub struct Theme {
    pub cloze: Style,
    /// Inline `<code>`.
    pub code: Style,
    pub link: Style,
    pub bold: Style,
    pub italic: Style,
    pub type_good: Style,
    /// Struck through as well as coloured, so colour is not the only cue.
    pub type_bad: Style,
    /// Underlined as well as coloured, for the same reason.
    pub type_missed: Style,
    /// Section and inline labels (`section-label`, `term-label`, …).
    pub label: Style,
    pub dim: Style,
    pub chip: Style,
    /// The part-of-speech chip.
    pub chip_pos: Style,
    /// The register chip (`formal`, `spoken`, …).
    pub chip_register: Style,
    pub rule: Style,
    /// The accent as a bar: the progress fill, the type-in cursor.
    pub accent: Style,
    /// The accent as a word: the question / answer title and its rail.
    pub state: Style,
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
    /// A panel (the card, the deck list, the summary) and the text on it.
    pub surface: Style,
    /// Anything sitting on a panel (pills, the type-in field, count chips)
    /// and the text on it.
    pub raised: Style,
    /// The selected picker row and the text on it.
    pub selected: Style,
    pub syntax: Syntax,
    /// Whether this theme is true RGB. Colours that do not come from the
    /// palette (syntax highlighting, `#rrggbb` style overrides, half-block
    /// images) are snapped by [`Theme::quantise`] when it is not.
    pub truecolor: bool,
}

/// The colours of a highlighted code block, matching what Omarchy gives the
/// same parts of a program in its editors.
#[derive(Debug, Clone)]
pub struct Syntax {
    pub text: Style,
    pub keyword: Style,
    pub function: Style,
    /// Types, numbers and other constants.
    pub constant: Style,
    pub string: Style,
    pub comment: Style,
}

/// How far a panel, and anything raised on one, sits from the background
/// toward the foreground.
const SURFACE: f64 = 0.04;
const RAISED: f64 = 0.08;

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
            Color::Rgb(r, g, b) => Color::Indexed(rgb_to_256((r, g, b))),
            other => other,
        };
        for cell in buf.content.iter_mut() {
            cell.fg = snap(cell.fg);
            cell.bg = snap(cell.bg);
        }
    }

    /// `style` for text on the selected picker row, whose background is a
    /// colour of the theme's own rather than a faint tint of the terminal's.
    pub fn on_selected(&self, style: Style) -> Style {
        let colours = (style.fg.and_then(rgb_of), self.selected.bg.and_then(rgb_of));
        let (Some(ink), Some(row)) = colours else {
            return style;
        };
        let ink = readable(ink, &[row], TEXT, |c| shown(c, self.truecolor));
        style.fg(tone(ink, self.truecolor))
    }

    /// The theme `palette` makes on this terminal: true RGB when `truecolor`,
    /// otherwise the same colours snapped to the 256-colour cube.
    ///
    /// Each colour is corrected to be readable on every surface it can land
    /// on; see [`readable`].
    pub fn new(palette: &Palette, truecolor: bool) -> Theme {
        let p = palette;
        let surface = shown(mix(p.background, p.foreground, SURFACE), truecolor);
        let raised = shown(mix(p.background, p.foreground, RAISED), truecolor);
        let selection = shown(p.selection, truecolor);
        let anywhere = [p.background, surface, raised];

        let ink = |c: Rgb, minimum: f64| {
            let c = readable(c, &anywhere, minimum, |c| shown(c, truecolor));
            Style::default().fg(tone(c, truecolor))
        };
        let fg = |c: Rgb| ink(c, TEXT);
        // A tint tanki paints is one the terminal does not know about, so the
        // text on it needs a colour of its own.
        let on = |tint: Rgb| {
            let text = readable(p.foreground, &[tint], TEXT, |c| shown(c, truecolor));
            Style::default()
                .fg(tone(text, truecolor))
                .bg(tone(tint, truecolor))
        };
        let bold = Modifier::BOLD;

        Theme {
            cloze: fg(p.bright_yellow).add_modifier(bold),
            code: fg(p.cyan),
            link: fg(p.blue).add_modifier(Modifier::UNDERLINED),
            bold: Style::default().add_modifier(bold),
            italic: Style::default().add_modifier(Modifier::ITALIC),
            type_good: fg(p.bright_green),
            type_bad: fg(p.bright_red).add_modifier(Modifier::CROSSED_OUT),
            type_missed: fg(p.bright_magenta).add_modifier(Modifier::UNDERLINED),
            label: fg(p.bright_yellow).add_modifier(bold),
            dim: fg(p.muted),
            chip: fg(p.muted),
            chip_pos: fg(p.bright_blue),
            chip_register: fg(p.bright_yellow),
            rule: ink(p.muted, SHAPE),
            accent: ink(p.accent, SHAPE),
            state: fg(p.accent).add_modifier(bold),
            grades: [fg(p.red), fg(p.yellow), fg(p.green), fg(p.blue)],
            queue_new: fg(p.blue),
            queue_learn: fg(p.red),
            queue_review: fg(p.green),
            key: fg(p.accent).add_modifier(bold),
            keycap: fg(p.accent).bg(tone(raised, truecolor)).add_modifier(bold),
            surface: on(surface),
            raised: on(raised),
            selected: on(selection),
            syntax: Syntax {
                text: fg(p.foreground),
                keyword: fg(p.magenta),
                function: fg(p.blue),
                constant: fg(p.yellow),
                string: fg(p.green),
                comment: fg(p.muted),
            },
            truecolor,
        }
    }
}

/// `color` as this terminal can be told to draw it.
fn tone((r, g, b): Rgb, truecolor: bool) -> Color {
    if truecolor {
        Color::Rgb(r, g, b)
    } else {
        Color::Indexed(rgb_to_256((r, g, b)))
    }
}

/// `color` as this terminal ends up showing it.
fn shown(color: Rgb, truecolor: bool) -> Rgb {
    if truecolor {
        color
    } else {
        rgb_of_256(rgb_to_256(color))
    }
}

impl Default for Theme {
    /// Catppuccin in truecolor, so anything built without an environment
    /// (tests, tools) is deterministic. The app's theme comes from
    /// `ThemeSource`.
    fn default() -> Self {
        Theme::new(&Palette::default(), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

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
        Theme::new(&Palette::default(), false).quantise(&mut buf);
        assert_eq!(buf[(0, 0)].fg, Color::Indexed(196));
        assert_eq!(buf[(0, 0)].bg, Color::Indexed(16));
        assert_eq!(buf[(1, 0)].fg, Color::Green, "named colours are not RGB");

        let mut buf = paint();
        Theme::default().quantise(&mut buf);
        assert_eq!(buf[(0, 0)].fg, Color::Rgb(255, 0, 0));
    }
}
