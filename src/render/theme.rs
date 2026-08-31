use ratatui::style::{Color, Modifier, Style};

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
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            cloze: Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
            code: Style::default().fg(Color::Rgb(220, 220, 170)),
            link: Style::default()
                .fg(Color::Blue)
                .add_modifier(Modifier::UNDERLINED),
            bold: Style::default().add_modifier(Modifier::BOLD),
            italic: Style::default().add_modifier(Modifier::ITALIC),
            type_good: Style::default().fg(Color::Green),
            type_bad: Style::default().fg(Color::Red),
            type_missed: Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::UNDERLINED),
            label: Style::default()
                .fg(Color::Rgb(250, 179, 135))
                .add_modifier(Modifier::BOLD),
            tip: Style::default()
                .fg(Color::Rgb(245, 194, 231))
                .add_modifier(Modifier::BOLD),
            dim: Style::default().fg(Color::DarkGray),
            chip: Style::default().fg(Color::DarkGray),
            rule: Style::default().fg(Color::DarkGray),
        }
    }
}
