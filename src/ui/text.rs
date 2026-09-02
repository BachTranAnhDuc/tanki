//! Terminal-cell measurement and truncation. Every row builder in `ui` takes
//! a width budget in cells, and `chars().count()` is not that number.

use ratatui::text::Span;

/// Display width of a slice in terminal cells, via the same `unicode-width`
/// metric `Span::width` uses.
///
/// `chars().count()` is *not* this number: a CJK character occupies two cells,
/// so a Japanese or Chinese deck name — the archetypal case for a
/// language-learning tool, not an edge case — under-measures, every padding
/// sum built on it runs long, and the renderer clips the right-hand end of the
/// row. What gets cut there is the count run, i.e. a wrong number.
///
/// One residual gap, so the invariant is not read as unconditional: this is
/// `unicode-width`'s metric, and ratatui's own `cell_width` — the one the
/// buffer measures with when it writes — adds a cell for each halfwidth
/// katakana voiced or semi-voiced sound mark (`U+FF9E` / `U+FF9F`), which
/// `unicode-width` reports as zero-width because it carries
/// `Grapheme_Extend`. Halfwidth katakana written with separate marks (`ｶﾞ`)
/// therefore measures one cell narrow here per mark, and a row built entirely
/// out of that text can still run over by that much.
pub(super) fn cell_width(s: &str) -> usize {
    Span::raw(s).width()
}

/// Cuts `s` to at most `width` cells, on a character boundary. A wide
/// character that would straddle the last cell is dropped rather than
/// half-drawn, so the result may come up one cell short of `width`; callers
/// re-measure what they got rather than assuming they got all of it.
pub(super) fn cut_to_cells(s: &str, width: usize) -> String {
    let mut used = 0usize;
    let mut end = 0usize;
    for (i, ch) in s.char_indices() {
        let next = i + ch.len_utf8();
        let w = cell_width(&s[i..next]);
        if used + w > width {
            break;
        }
        used += w;
        end = next;
    }
    s[..end].to_string()
}

/// Truncates a span run to `width` cells. Row builders take a width budget but
/// cannot always honour it — `breadcrumb` keeps an over-long leaf on purpose,
/// and a `…` segment on top of it — so every row is clamped before it renders.
pub(super) fn clamp_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>> {
    let mut out = Vec::with_capacity(spans.len());
    let mut used = 0usize;
    for span in spans {
        if used >= width {
            break;
        }
        let len = span.width();
        if used + len <= width {
            used += len;
            out.push(span);
        } else {
            let cut = cut_to_cells(&span.content, width - used);
            out.push(Span::styled(cut, span.style));
            // Dropping a wide char at the boundary can leave one cell spare,
            // but admitting the next span's first cell into it would splice
            // an unrelated run onto a truncated one. Stop instead.
            break;
        }
    }
    out
}

/// Splits a progress track into `(filled, remaining)` cells. `total == 0`
/// means the session total is unknown, which shows as an empty track rather
/// than a full or panicking one.
pub(super) fn progress_cells(done: u32, total: u32, width: u16) -> (u16, u16) {
    if total == 0 {
        return (0, width);
    }
    let done = done.min(total) as u64;
    let filled = ((done * width as u64) / total as u64) as u16;
    (filled, width - filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_cells_split_the_track() {
        assert_eq!(progress_cells(0, 40, 20), (0, 20));
        assert_eq!(progress_cells(40, 40, 20), (20, 0));
        assert_eq!(progress_cells(12, 40, 20), (6, 14));
        // Unknown total must not divide by zero, and must not claim progress.
        assert_eq!(progress_cells(3, 0, 20), (0, 20));
        // More reviewed than the entry total (daily limits shift under us).
        assert_eq!(progress_cells(50, 40, 20), (20, 0));
    }
}
