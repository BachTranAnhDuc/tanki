//! Tables in a card. How one is laid out depends on how wide it is drawn,
//! which the renderer does not know, so it leaves [`TABLE_SENTINEL`] where the
//! table goes and the drawing asks [`CardTable::lines`] for it.

use comfy_table::{presets, ColumnConstraint, ContentArrangement, Table, Width};
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// A whole line standing for the next of [`RenderedSide::tables`].
///
/// [`RenderedSide::tables`]: crate::render::RenderedSide::tables
pub const TABLE_SENTINEL: &str = "\u{1}tanki-table\u{1}";

/// A column is not made narrower than this to fit the others in, unless that
/// is all it needs: one word to a row is no way to read a sentence.
const NARROWEST: usize = 12;
/// A word longer than this may be broken rather than hold its column open.
const LONGEST_WORD: usize = 24;

pub struct CardTable {
    /// The first row, when the template says it is one of headers.
    pub header: Option<Vec<String>>,
    /// Each cell's text, with a line feed where the cell breaks its line.
    pub rows: Vec<Vec<String>>,
    /// For the headers, when they stand in front of their values.
    pub label: Style,
}

impl CardTable {
    /// The table in at most `width` cells: a grid whose cells wrap or, when a
    /// column would be too narrow to read, a line for every cell.
    pub fn lines(&self, width: u16) -> Vec<Line<'static>> {
        let columns = self.narrowest_columns();
        // Each column has a space either side and a border after it.
        let grid: usize = 1 + columns.iter().map(|c| c + 3).sum::<usize>();
        if grid <= width as usize {
            self.grid(&columns, width)
        } else {
            self.list()
        }
    }

    /// The least width each column can be read in.
    fn narrowest_columns(&self) -> Vec<usize> {
        let mut columns = Vec::new();
        for row in self.header.iter().chain(&self.rows) {
            for (i, cell) in row.iter().enumerate() {
                if i == columns.len() {
                    columns.push(1);
                }
                let widest = |parts: &mut dyn Iterator<Item = &str>| {
                    parts.map(|p| Span::raw(p).width()).max().unwrap_or(0)
                };
                let line = widest(&mut cell.lines());
                let word = widest(&mut cell.split_whitespace());
                columns[i] = columns[i].max(line.min(word.clamp(NARROWEST, LONGEST_WORD)));
            }
        }
        columns
    }

    fn grid(&self, columns: &[usize], width: u16) -> Vec<Line<'static>> {
        let mut table = Table::new();
        table
            .load_preset(presets::UTF8_FULL)
            .set_content_arrangement(ContentArrangement::Dynamic)
            .set_width(width);
        if let Some(header) = &self.header {
            table.set_header(header);
        }
        table.add_rows(&self.rows);
        for (column, narrowest) in table.column_iter_mut().zip(columns) {
            // A constraint counts the space either side.
            let narrowest = Width::Fixed(*narrowest as u16 + 2);
            column.set_constraint(ColumnConstraint::LowerBoundary(narrowest));
        }
        let drawn = table.to_string();
        drawn.lines().map(|l| Line::from(l.to_string())).collect()
    }

    /// `Header: value` for every cell with something in it, and a blank line
    /// between the rows.
    fn list(&self) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        for row in &self.rows {
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            for (i, cell) in row.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
                let header = self.header.as_ref().and_then(|h| h.get(i));
                let mut parts = cell.lines();
                let mut first = Vec::new();
                if let Some(header) = header.filter(|h| !h.is_empty()) {
                    let header = header.replace('\n', " ");
                    first.push(Span::styled(format!("{header}: "), self.label));
                }
                first.push(Span::raw(parts.next().unwrap_or_default().to_string()));
                lines.push(Line::from(first));
                lines.extend(parts.map(|part| Line::from(format!("  {part}"))));
            }
        }
        lines
    }
}
