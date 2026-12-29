use super::theme::UiTheme;
use ratatui::prelude::*;

/// `btop`-style segmented block progress meter (`■■■■■■■` filled + dim `■` track).
/// Leaves background transparent so the terminal background shows through.
#[derive(Debug, Clone, Copy)]
pub struct LineGauge {
    ratio: f64,
    fill_color: Color,
    track_color: Color,
}

impl LineGauge {
    pub fn new(ratio: f64, fill_color: Color, track_color: Color) -> Self {
        Self {
            ratio: ratio.clamp(0.0, 1.0),
            fill_color,
            track_color,
        }
    }
}

impl Widget for LineGauge {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let y = area.top();
        let filled = (f64::from(area.width) * self.ratio).round() as u16;
        let fill_end = area.left().saturating_add(filled).min(area.right());
        let fill_style = Style::default().fg(self.fill_color);
        let track_style = Style::default()
            .fg(self.track_color)
            .add_modifier(Modifier::DIM);

        for x in area.left()..area.right() {
            if let Some(cell) = buf.cell_mut(Position::new(x, y)) {
                cell.set_symbol("■");
                if x < fill_end {
                    cell.set_style(fill_style);
                } else {
                    cell.set_style(track_style);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoltStatus {
    Nominal,
    InRange,
    UnderMin,
    OverMax,
    InvalidLimits,
}

pub fn classify_voltage(value: f64, min: Option<f64>, max: Option<f64>) -> VoltStatus {
    match (min, max) {
        (Some(lo), Some(hi)) if lo > hi => VoltStatus::InvalidLimits,
        (Some(lo), _) if value < lo => VoltStatus::UnderMin,
        (_, Some(hi)) if value > hi => VoltStatus::OverMax,
        (None, None) => VoltStatus::Nominal,
        _ => VoltStatus::InRange,
    }
}

/// Compact horizontal range indicator for voltage rails:
/// - In range / nominal: `├──────●──────┤`
/// - Over max:           `├───────────▸!`
/// - Under min:          `!◂───────────┤`
/// - Invalid (`min>max`):`├──────?──────┤`
#[derive(Debug, Clone, Copy)]
pub struct RangeBar {
    status: VoltStatus,
    position: f64,
    theme: UiTheme,
}

impl RangeBar {
    pub fn new(value: f64, min: Option<f64>, max: Option<f64>, theme: UiTheme) -> Self {
        let status = classify_voltage(value, min, max);
        let position = match (status, min, max) {
            (VoltStatus::InRange, Some(lo), Some(hi)) if hi > lo => {
                ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
            }
            _ => 0.5,
        };
        Self {
            status,
            position,
            theme,
        }
    }

    pub fn to_line(self, width: usize) -> Line<'static> {
        if width < 5 {
            return Line::default();
        }
        let track_style = Style::default().fg(self.theme.track_color());
        match self.status {
            VoltStatus::Nominal | VoltStatus::InRange => {
                let inner = width - 2;
                let marker_idx = ((inner.saturating_sub(1)) as f64 * self.position).round() as usize;
                let left = "─".repeat(marker_idx);
                let right = "─".repeat(inner.saturating_sub(1 + marker_idx));
                Line::from(vec![
                    Span::styled(format!("├{left}"), track_style),
                    Span::styled("●", Style::default().fg(self.theme.ok())),
                    Span::styled(format!("{right}┤"), track_style),
                ])
            }
            VoltStatus::OverMax => {
                let track = "─".repeat(width - 3);
                Line::from(vec![
                    Span::styled(format!("├{track}"), track_style),
                    Span::styled("▸!", self.theme.crit_bold()),
                ])
            }
            VoltStatus::UnderMin => {
                let track = "─".repeat(width - 3);
                Line::from(vec![
                    Span::styled("!◂", self.theme.warn_bold()),
                    Span::styled(format!("{track}┤"), track_style),
                ])
            }
            VoltStatus::InvalidLimits => {
                let inner = width - 2;
                let mid = (inner.saturating_sub(1)) / 2;
                let left = "─".repeat(mid);
                let right = "─".repeat(inner.saturating_sub(1 + mid));
                Line::from(vec![
                    Span::styled(format!("├{left}"), track_style),
                    Span::styled("?", self.theme.warn_bold()),
                    Span::styled(format!("{right}┤"), track_style),
                ])
            }
        }
    }
}

impl Widget for RangeBar {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() || area.width < 5 {
            return;
        }
        let line = self.to_line(area.width as usize);
        buf.set_line(area.left(), area.top(), &line, area.width);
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
    fn voltage_classification_handles_all_cases() {
        assert_eq!(classify_voltage(3.3, None, None), VoltStatus::Nominal);
        assert_eq!(
            classify_voltage(3.3, Some(3.1), Some(3.5)),
            VoltStatus::InRange
        );
        assert_eq!(
            classify_voltage(3.0, Some(3.1), Some(3.5)),
            VoltStatus::UnderMin
        );
        assert_eq!(
            classify_voltage(3.6, Some(3.1), Some(3.5)),
            VoltStatus::OverMax
        );
        assert_eq!(
            classify_voltage(1.67, Some(2.49), Some(0.50)),
            VoltStatus::InvalidLimits
        );
    }

    #[test]
    fn range_bar_renders_expected_glyphs() {
        let t = test_theme();
        let nom = RangeBar::new(3.32, None, None, t).to_line(15).to_string();
        assert_eq!(nom, "├──────●──────┤");

        let over = RangeBar::new(3.60, Some(3.1), Some(3.5), t)
            .to_line(15)
            .to_string();
        assert_eq!(over, "├────────────▸!");

        let under = RangeBar::new(1.30, Some(1.5), Some(2.0), t)
            .to_line(15)
            .to_string();
        assert_eq!(under, "!◂────────────┤");

        let invalid = RangeBar::new(1.67, Some(2.49), Some(0.50), t)
            .to_line(15)
            .to_string();
        assert_eq!(invalid, "├──────?──────┤");
    }

    #[test]
    fn line_gauge_renders_correct_fill_ratio() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
        LineGauge::new(0.4, Color::Green, Color::Gray).render(Rect::new(0, 0, 10, 1), &mut buf);
        let rendered: String = (0..10).map(|x| buf[(x, 0)].symbol()).collect();
        assert_eq!(rendered, "■■■■■■■■■■");
        for x in 0..4 {
            assert_eq!(buf[(x, 0)].fg, Color::Green);
            assert!(!buf[(x, 0)].modifier.contains(Modifier::DIM));
        }
        for x in 4..10 {
            assert_eq!(buf[(x, 0)].fg, Color::Gray);
            assert!(buf[(x, 0)].modifier.contains(Modifier::DIM));
        }

        // Clamping out-of-bounds ratios
        let mut buf_clamped = Buffer::empty(Rect::new(0, 0, 5, 1));
        LineGauge::new(1.5, Color::Red, Color::Gray)
            .render(Rect::new(0, 0, 5, 1), &mut buf_clamped);
        for x in 0..5 {
            assert_eq!(buf_clamped[(x, 0)].symbol(), "■");
            assert_eq!(buf_clamped[(x, 0)].fg, Color::Red);
        }

        LineGauge::new(-0.5, Color::Red, Color::Gray)
            .render(Rect::new(0, 0, 5, 1), &mut buf_clamped);
        for x in 0..5 {
            assert_eq!(buf_clamped[(x, 0)].symbol(), "■");
            assert_eq!(buf_clamped[(x, 0)].fg, Color::Gray);
            assert!(buf_clamped[(x, 0)].modifier.contains(Modifier::DIM));
        }
    }

    #[test]
    fn range_bar_handles_narrow_width_and_one_sided_bounds() {
        let t = test_theme();
        assert_eq!(RangeBar::new(3.3, None, None, t).to_line(4).to_string(), "");
        assert_eq!(
            classify_voltage(1.0, Some(1.5), None),
            VoltStatus::UnderMin
        );
        assert_eq!(
            classify_voltage(2.0, Some(1.5), None),
            VoltStatus::InRange
        );
        assert_eq!(classify_voltage(5.5, None, Some(5.0)), VoltStatus::OverMax);
        assert_eq!(classify_voltage(4.5, None, Some(5.0)), VoltStatus::InRange);

        // At exact min/max boundaries inside range
        let at_min = RangeBar::new(1.0, Some(1.0), Some(2.0), t)
            .to_line(7)
            .to_string();
        assert_eq!(at_min, "├●────┤");
        let at_max = RangeBar::new(2.0, Some(1.0), Some(2.0), t)
            .to_line(7)
            .to_string();
        assert_eq!(at_max, "├────●┤");
    }
}
