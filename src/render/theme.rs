use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone)]
pub struct Theme {
    pub cloze: Style,
    pub code: Style,
    pub link: Style,
    pub bold: Style,
    pub italic: Style,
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
        }
    }
}
