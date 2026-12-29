use super::theme::UiTheme;
use ratatui::prelude::*;
use std::collections::VecDeque;

/// Braille dot bit masks arranged as `[col 0..2][row 0..4]` (top to bottom):
/// - col 0: dots 1, 2, 3, 7 -> 0x01, 0x02, 0x04, 0x40
/// - col 1: dots 4, 5, 6, 8 -> 0x08, 0x10, 0x20, 0x80
const BRAILLE_DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const BRAILLE_BASE: u32 = 0x2800;

/// Filled `btop`-style Unicode Braille area graph (0–100% vertical scale).
/// Each terminal cell encodes 2 horizontal samples × 4 vertical sub-rows.
#[derive(Debug, Clone)]
pub struct BrailleGraph<'a> {
    data: &'a VecDeque<f64>,
    theme: UiTheme,
    base_color: Color,
}

impl<'a> BrailleGraph<'a> {
    pub const fn new(data: &'a VecDeque<f64>, theme: UiTheme, base_color: Color) -> Self {
        Self {
            data,
            theme,
            base_color,
        }
    }

    fn row_color(&self, row_from_bottom: usize, total_rows: usize) -> Color {
        if total_rows <= 1 {
            return self.base_color;
        }
        let ratio = (row_from_bottom + 1) as f64 / total_rows as f64;
        if ratio >= 0.8 {
            self.theme.crit()
        } else if ratio >= 0.55 {
            self.theme.warn()
        } else {
            self.base_color
        }
    }
}

impl Widget for BrailleGraph<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }

        let width = area.width as usize;
        let height = area.height as usize;
        let sub_cols = width * 2;
        let sub_rows = height * 4;

        // Right-align samples so the latest measurement is always at the right edge.
        let sample_at = |sx: usize| -> Option<f64> {
            let offset_from_right = sub_cols - 1 - sx;
            if offset_from_right < self.data.len() {
                self.data
                    .get(self.data.len() - 1 - offset_from_right)
                    .copied()
            } else {
                None
            }
        };

        let filled_dots = |v: f64| -> usize {
            let clamped = v.clamp(0.0, 100.0);
            if clamped <= 0.0 {
                0
            } else {
                let d = ((clamped / 100.0) * sub_rows as f64).round() as usize;
                d.max(1).min(sub_rows)
            }
        };

        for cx in 0..width {
            let left_h = sample_at(cx * 2).map(filled_dots).unwrap_or(0);
            let right_h = sample_at(cx * 2 + 1).map(filled_dots).unwrap_or(0);

            for cy in 0..height {
                let row_from_bottom = height - 1 - cy;
                let mut mask = 0u32;

                for (dy, (&left_bit, &right_bit)) in
                    BRAILLE_DOTS[0].iter().zip(BRAILLE_DOTS[1].iter()).enumerate()
                {
                    // dot index measured from bottom (0 = very bottom dot, sub_rows-1 = top dot)
                    let dot_from_bottom = row_from_bottom * 4 + (3 - dy);
                    if dot_from_bottom < left_h {
                        mask |= left_bit;
                    }
                    if dot_from_bottom < right_h {
                        mask |= right_bit;
                    }
                }

                if let Some(cell) = buf.cell_mut(Position::new(area.x + cx as u16, area.y + cy as u16))
                {
                    if mask == 0 {
                        // Subtle baseline on the bottom row when no dots are lit
                        if cy == height - 1 {
                            cell.set_symbol("⣀").set_fg(self.theme.track_color());
                        } else {
                            cell.set_symbol(" ");
                        }
                    } else if let Some(ch) = char::from_u32(BRAILLE_BASE | mask) {
                        let mut tmp = [0u8; 4];
                        let s = ch.encode_utf8(&mut tmp);
                        cell.set_symbol(s)
                            .set_fg(self.row_color(row_from_bottom, height));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_themes::{Theme, ThemeName};

    fn test_theme() -> UiTheme {
        UiTheme::from_theme(Theme::new(ThemeName::TokyoNight))
    }

    #[test]
    fn braille_graph_renders_full_and_empty_cells() {
        let theme = test_theme();
        let data = VecDeque::from([0.0, 0.0, 100.0, 100.0]);
        let area = Rect::new(0, 0, 2, 2);
        let mut buf = Buffer::empty(area);
        BrailleGraph::new(&data, theme, theme.ok()).render(area, &mut buf);

        // Right column (100%, 100%) should be full Braille block `⣿` (0x28FF) on both rows
        assert_eq!(buf[(1, 0)].symbol(), "⣿");
        assert_eq!(buf[(1, 1)].symbol(), "⣿");
        // Left column (0%, 0%) should be blank top, subtle baseline bottom
        assert_eq!(buf[(0, 0)].symbol(), " ");
        assert_eq!(buf[(0, 1)].symbol(), "⣀");
    }

    #[test]
    fn braille_graph_right_aligns_partial_history() {
        let theme = test_theme();
        let data = VecDeque::from([100.0]);
        let area = Rect::new(0, 0, 3, 1);
        let mut buf = Buffer::empty(area);
        BrailleGraph::new(&data, theme, theme.ok()).render(area, &mut buf);

        // Only the rightmost half-column (col 1 of cell 2) should be lit -> dots 4,5,6,8 = 0xB8 -> ⢸
        assert_eq!(buf[(2, 0)].symbol(), "⢸");
    }

    #[test]
    fn braille_graph_handles_empty_data_low_nonzero_and_row_gradient() {
        let theme = test_theme();

        // Empty history renders subtle baseline on bottom row only
        let empty = VecDeque::new();
        let area = Rect::new(0, 0, 3, 4);
        let mut buf = Buffer::empty(area);
        BrailleGraph::new(&empty, theme, theme.ok()).render(area, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), " ");
        assert_eq!(buf[(0, 3)].symbol(), "⣀");

        // Low non-zero sample lights at least the bottom dot (not treated as 0)
        let low = VecDeque::from([1.0]);
        let mut buf_low = Buffer::empty(Rect::new(0, 0, 1, 2));
        BrailleGraph::new(&low, theme, theme.ok()).render(Rect::new(0, 0, 1, 2), &mut buf_low);
        assert_eq!(buf_low[(0, 1)].symbol(), "⢀");

        // Full 4-row column transitions ok -> warn -> crit from bottom to top
        let full = VecDeque::from([100.0, 100.0]);
        let mut buf_grad = Buffer::empty(Rect::new(0, 0, 1, 4));
        BrailleGraph::new(&full, theme, theme.ok()).render(Rect::new(0, 0, 1, 4), &mut buf_grad);
        assert_eq!(buf_grad[(0, 3)].fg, theme.ok());
        assert_eq!(buf_grad[(0, 1)].fg, theme.warn());
        assert_eq!(buf_grad[(0, 0)].fg, theme.crit());
    }
}
