use ratatui::style::{Color, Modifier, Style};
use ratatui_themes::{Theme, ThemeName, ThemePalette};

#[derive(Debug, Clone, Copy)]
pub struct UiTheme {
    pub name: ThemeName,
    pub palette: ThemePalette,
}

impl UiTheme {
    pub const fn from_theme(theme: Theme) -> Self {
        Self {
            name: theme.name,
            palette: theme.palette(),
        }
    }

    pub fn border(&self) -> Style {
        Style::default().fg(self.palette.muted)
    }

    pub fn divider(&self) -> Style {
        Style::default()
            .fg(self.palette.muted)
            .add_modifier(Modifier::DIM)
    }

    pub fn title(&self) -> Style {
        Style::default()
            .fg(self.palette.info)
            .add_modifier(Modifier::BOLD)
    }

    pub fn chip(&self) -> Style {
        Style::default()
            .fg(self.palette.fg)
            .add_modifier(Modifier::BOLD)
    }

    pub fn label(&self) -> Style {
        Style::default().fg(self.palette.fg)
    }

    pub fn value(&self) -> Style {
        Style::default()
            .fg(self.palette.fg)
            .add_modifier(Modifier::BOLD)
    }

    pub fn dim(&self) -> Style {
        Style::default().fg(self.palette.muted)
    }

    pub fn tree(&self) -> Style {
        Style::default()
            .fg(self.palette.muted)
            .add_modifier(Modifier::DIM)
    }

    pub const fn track_color(&self) -> Color {
        self.palette.muted
    }

    pub const fn ok(&self) -> Color {
        self.palette.success
    }

    pub const fn warn(&self) -> Color {
        self.palette.warning
    }

    pub const fn crit(&self) -> Color {
        self.palette.error
    }

    pub fn ok_bold(&self) -> Style {
        Style::default()
            .fg(self.palette.success)
            .add_modifier(Modifier::BOLD)
    }

    pub fn warn_bold(&self) -> Style {
        Style::default()
            .fg(self.palette.warning)
            .add_modifier(Modifier::BOLD)
    }

    pub fn crit_bold(&self) -> Style {
        Style::default()
            .fg(self.palette.error)
            .add_modifier(Modifier::BOLD)
    }

    pub fn alarm_badge(&self) -> Style {
        Style::default()
            .fg(self.palette.bg)
            .bg(self.palette.error)
            .add_modifier(Modifier::BOLD)
    }

    pub fn key_pill(&self) -> Style {
        Style::default()
            .fg(self.palette.fg)
            .bg(self.palette.selection)
    }

    pub fn key_pill_char(&self) -> Style {
        Style::default()
            .fg(self.palette.info)
            .bg(self.palette.selection)
            .add_modifier(Modifier::BOLD)
    }

    pub fn temp_color(&self, temp_val: f64, high_val: f64) -> Color {
        if temp_val >= high_val * 0.8 {
            self.crit()
        } else if temp_val >= high_val * 0.6 {
            self.warn()
        } else {
            self.ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_color_follows_semantic_thresholds() {
        let theme = UiTheme::from_theme(Theme::new(ThemeName::TokyoNight));
        assert_eq!(theme.temp_color(59.9, 100.0), theme.ok());
        assert_eq!(theme.temp_color(60.0, 100.0), theme.warn());
        assert_eq!(theme.temp_color(79.9, 100.0), theme.warn());
        assert_eq!(theme.temp_color(80.0, 100.0), theme.crit());
        assert_eq!(theme.temp_color(110.0, 100.0), theme.crit());
    }

    #[test]
    fn alarm_badge_uses_inverted_error_and_bg_colors() {
        let theme = UiTheme::from_theme(Theme::new(ThemeName::Dracula));
        let badge = theme.alarm_badge();
        assert_eq!(badge.fg, Some(theme.palette.bg));
        assert_eq!(badge.bg, Some(theme.palette.error));
    }
}
