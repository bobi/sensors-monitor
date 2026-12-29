use super::format::{fmt_pwm, fmt_rpm, fmt_temp, fmt_temp_compact_range, fmt_volts};
use super::gauge::{LineGauge, RangeBar, VoltStatus, classify_voltage};
use super::theme::UiTheme;
use crate::drive_state::DrivePowerState;
use ratatui::{
    layout::Constraint::{Fill, Length},
    prelude::*,
    widgets::{Block, Paragraph},
};

pub(super) fn render_chip_label(label: &str, area: Rect, buf: &mut Buffer, theme: UiTheme) {
    Paragraph::new(Span::styled(label, theme.chip())).render(area, buf);
}

pub(super) fn render_divider(area: Rect, buf: &mut Buffer, theme: UiTheme) {
    if area.is_empty() {
        return;
    }
    let line = "─".repeat(area.width as usize);
    Paragraph::new(Span::styled(line, theme.divider())).render(area, buf);
}

pub(super) fn tree_label<'a>(sensor_label: &'a str, is_last: bool, theme: UiTheme) -> Line<'a> {
    let branch = if is_last { "└─ " } else { "├─ " };
    Line::from(vec![
        Span::styled(branch, theme.tree()),
        Span::styled(sensor_label, theme.label()),
    ])
}

pub(super) fn combined_label<'a>(
    chip_label: &'a str,
    sensor_label: &'a str,
    theme: UiTheme,
) -> Line<'a> {
    if sensor_label.is_empty() {
        Line::from(Span::styled(chip_label, theme.chip()))
    } else {
        Line::from(vec![
            Span::styled(chip_label, theme.chip()),
            Span::raw(" "),
            Span::styled(sensor_label, theme.label()),
        ])
    }
}

fn temp_gauge_parts(value: Option<f64>, high: Option<f64>, theme: UiTheme) -> (f64, Color, f64) {
    let temp_val = value.unwrap_or(0.0);
    let high_val = high.unwrap_or(100.0);
    let color = theme.temp_color(temp_val, high_val);
    let ratio = if high_val > 0.0 {
        (temp_val / high_val).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (temp_val, color, ratio)
}

pub(super) fn render_temp_row<'a>(
    label: Line<'a>,
    value: Option<f64>,
    high: Option<f64>,
    area: Rect,
    buf: &mut Buffer,
    theme: UiTheme,
) {
    let (temp_val, color, ratio) = temp_gauge_parts(value, high, theme);

    let val_line = {
        let cur = format!("{:>7}", fmt_temp(temp_val));
        let max_part = match high {
            Some(h) => format!(" / {:>7}", fmt_temp(h)),
            None => "          ".to_string(),
        };
        Line::from(vec![
            Span::styled(cur, theme.value()),
            Span::styled(max_part, theme.dim()),
        ])
    };

    if area.width >= 44 {
        let [label_a, gauge_a, val_a] = Layout::horizontal([Length(18), Fill(1), Length(17)])
            .spacing(1)
            .areas(area);
        Paragraph::new(label).render(label_a, buf);
        LineGauge::new(ratio, color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(val_line)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    } else if area.width >= 30 {
        let [label_a, val_a] = Layout::horizontal([Fill(1), Length(17)])
            .spacing(1)
            .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(val_line)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    } else {
        let [label_a, val_a] = Layout::horizontal([Fill(1), Length(8)])
            .spacing(1)
            .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(fmt_temp(temp_val), theme.value()))
            .alignment(Alignment::Right)
            .render(val_a, buf);
    }
}

fn drive_state_span(state: Option<DrivePowerState>, theme: UiTheme) -> Span<'static> {
    match state {
        Some(DrivePowerState::Active) => {
            Span::styled(DrivePowerState::Active.badge(), Style::default().fg(theme.ok()))
        }
        Some(DrivePowerState::Idle) => Span::styled(
            DrivePowerState::Idle.badge(),
            Style::default().fg(theme.palette.info),
        ),
        Some(DrivePowerState::Standby) => Span::styled(
            DrivePowerState::Standby.badge(),
            Style::default().fg(theme.palette.info),
        ),
        None => Span::raw(""),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_hdd_row<'a>(
    label: Line<'a>,
    value: Option<f64>,
    high: Option<f64>,
    lowest: Option<f64>,
    highest: Option<f64>,
    power_state: Option<DrivePowerState>,
    has_any_power_state: bool,
    has_any_range: bool,
    area: Rect,
    buf: &mut Buffer,
    theme: UiTheme,
) {
    let (cur_span, color, ratio) = match value {
        Some(v) => {
            let (temp_val, color, ratio) = temp_gauge_parts(Some(v), high, theme);
            (
                Span::styled(format!("{:>7}", fmt_temp(temp_val)), theme.value()),
                color,
                ratio,
            )
        }
        None => (Span::styled("      —", theme.dim()), theme.track_color(), 0.0),
    };

    let max_part = match high {
        Some(h) => format!(" / {:>7}", fmt_temp(h)),
        None => "          ".to_string(),
    };
    let range_part = match (lowest, highest) {
        (Some(lo), Some(hi)) => format!(" {:>10}", fmt_temp_compact_range(lo, hi)),
        _ => "           ".to_string(),
    };

    let full_val_w: u16 = if has_any_range { 28 } else { 17 };
    let full_val_line = if has_any_range {
        Line::from(vec![
            cur_span.clone(),
            Span::styled(max_part.clone(), theme.dim()),
            Span::styled(range_part, theme.dim()),
        ])
    } else {
        Line::from(vec![
            cur_span.clone(),
            Span::styled(max_part.clone(), theme.dim()),
        ])
    };

    let state_w: u16 = if has_any_power_state { 5 } else { 0 };
    let state_span = drive_state_span(power_state, theme);

    if has_any_power_state && area.width >= 20 + state_w + full_val_w + 9 {
        let [label_a, state_a, gauge_a, val_a] =
            Layout::horizontal([Length(20), Length(state_w), Fill(1), Length(full_val_w)])
                .spacing(1)
                .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(state_span).render(state_a, buf);
        LineGauge::new(ratio, color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(full_val_line)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    } else if !has_any_power_state && area.width >= 20 + full_val_w + 8 {
        let [label_a, gauge_a, val_a] =
            Layout::horizontal([Length(20), Fill(1), Length(full_val_w)])
                .spacing(1)
                .areas(area);
        Paragraph::new(label).render(label_a, buf);
        LineGauge::new(ratio, color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(full_val_line)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    } else if has_any_power_state && area.width >= 50 {
        let [label_a, state_a, gauge_a, val_a] =
            Layout::horizontal([Length(20), Length(state_w), Fill(1), Length(17)])
                .spacing(1)
                .areas(area);
        let compact_line = Line::from(vec![cur_span, Span::styled(max_part, theme.dim())]);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(state_span).render(state_a, buf);
        LineGauge::new(ratio, color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(compact_line)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    } else if area.width >= 44 {
        let [label_a, gauge_a, val_a] = Layout::horizontal([Length(20), Fill(1), Length(17)])
            .spacing(1)
            .areas(area);
        let compact_line = Line::from(vec![cur_span, Span::styled(max_part, theme.dim())]);
        Paragraph::new(label).render(label_a, buf);
        LineGauge::new(ratio, color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(compact_line)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    } else if has_any_power_state && area.width >= 34 {
        let [label_a, state_a, val_a] =
            Layout::horizontal([Fill(1), Length(state_w), Length(17)])
                .spacing(1)
                .areas(area);
        let compact_line = Line::from(vec![cur_span, Span::styled(max_part, theme.dim())]);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(state_span).render(state_a, buf);
        Paragraph::new(compact_line)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    } else if has_any_power_state && area.width >= 24 {
        let [label_a, state_a, val_a] =
            Layout::horizontal([Fill(1), Length(state_w), Length(7)])
                .spacing(1)
                .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(state_span).render(state_a, buf);
        Paragraph::new(cur_span)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    } else {
        let [label_a, val_a] = Layout::horizontal([Fill(1), Length(17)])
            .spacing(1)
            .areas(area);
        let compact_line = Line::from(vec![cur_span, Span::styled(max_part, theme.dim())]);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(compact_line)
            .alignment(Alignment::Right)
            .render(val_a, buf);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_fan_row<'a>(
    label: Line<'a>,
    value: Option<f64>,
    min: Option<f64>,
    alarm: Option<bool>,
    pwm_pct: Option<f64>,
    has_any_pwm: bool,
    fan_max_rpm: f64,
    area: Rect,
    buf: &mut Buffer,
    theme: UiTheme,
) {
    let alarming = alarm.unwrap_or(false);
    let rpm = value.unwrap_or(0.0);
    let ratio = if fan_max_rpm > 0.0 {
        (rpm / fan_max_rpm).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let status_color = if alarming { theme.crit() } else { theme.ok() };
    let rpm_style = if alarming {
        theme.crit_bold()
    } else {
        theme.ok_bold()
    };
    let rpm_text = value.map(fmt_rpm).unwrap_or_default();
    let pwm_text = pwm_pct.map(fmt_pwm).unwrap_or_default();
    let min_text = min
        .map(|m| format!("min: {}", fmt_rpm(m)))
        .unwrap_or_default();
    let badge = if alarming {
        Span::styled("[ALARM]", theme.alarm_badge())
    } else {
        Span::raw("")
    };

    if has_any_pwm && area.width >= 59 {
        let [label_a, rpm_a, gauge_a, pwm_a, min_a, badge_a] = Layout::horizontal([
            Length(15),
            Length(9),
            Fill(1),
            Length(4),
            Length(12),
            Length(7),
        ])
        .spacing(1)
        .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(rpm_text, rpm_style))
            .alignment(Alignment::Right)
            .render(rpm_a, buf);
        LineGauge::new(ratio, status_color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(Span::styled(pwm_text, Style::default().fg(theme.palette.info)))
            .alignment(Alignment::Right)
            .render(pwm_a, buf);
        Paragraph::new(Span::styled(min_text, theme.dim())).render(min_a, buf);
        Paragraph::new(badge)
            .alignment(Alignment::Right)
            .render(badge_a, buf);
    } else if !has_any_pwm && area.width >= 54 {
        let [label_a, rpm_a, gauge_a, min_a, badge_a] = Layout::horizontal([
            Length(15),
            Length(9),
            Fill(1),
            Length(12),
            Length(7),
        ])
        .spacing(1)
        .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(rpm_text, rpm_style))
            .alignment(Alignment::Right)
            .render(rpm_a, buf);
        LineGauge::new(ratio, status_color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(Span::styled(min_text, theme.dim())).render(min_a, buf);
        Paragraph::new(badge)
            .alignment(Alignment::Right)
            .render(badge_a, buf);
    } else if has_any_pwm && area.width >= 44 {
        let [label_a, rpm_a, gauge_a, pwm_a, badge_a] = Layout::horizontal([
            Length(14),
            Length(9),
            Fill(1),
            Length(4),
            Length(7),
        ])
        .spacing(1)
        .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(rpm_text, rpm_style))
            .alignment(Alignment::Right)
            .render(rpm_a, buf);
        LineGauge::new(ratio, status_color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(Span::styled(pwm_text, Style::default().fg(theme.palette.info)))
            .alignment(Alignment::Right)
            .render(pwm_a, buf);
        Paragraph::new(badge)
            .alignment(Alignment::Right)
            .render(badge_a, buf);
    } else if area.width >= 39 {
        let [label_a, rpm_a, gauge_a, badge_a] =
            Layout::horizontal([Length(14), Length(9), Fill(1), Length(7)])
                .spacing(1)
                .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(rpm_text, rpm_style))
            .alignment(Alignment::Right)
            .render(rpm_a, buf);
        LineGauge::new(ratio, status_color, theme.track_color()).render(gauge_a, buf);
        Paragraph::new(badge)
            .alignment(Alignment::Right)
            .render(badge_a, buf);
    } else if has_any_pwm && area.width >= 34 {
        let [label_a, rpm_a, pwm_a, badge_a] =
            Layout::horizontal([Fill(1), Length(9), Length(4), Length(7)])
                .spacing(1)
                .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(rpm_text, rpm_style))
            .alignment(Alignment::Right)
            .render(rpm_a, buf);
        Paragraph::new(Span::styled(pwm_text, Style::default().fg(theme.palette.info)))
            .alignment(Alignment::Right)
            .render(pwm_a, buf);
        Paragraph::new(badge)
            .alignment(Alignment::Right)
            .render(badge_a, buf);
    } else {
        let [label_a, rpm_a, badge_a] = Layout::horizontal([Fill(1), Length(9), Length(7)])
            .spacing(1)
            .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(rpm_text, rpm_style))
            .alignment(Alignment::Right)
            .render(rpm_a, buf);
        Paragraph::new(badge)
            .alignment(Alignment::Right)
            .render(badge_a, buf);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_volt_row<'a>(
    label: Line<'a>,
    value: Option<f64>,
    min: Option<f64>,
    max: Option<f64>,
    area: Rect,
    buf: &mut Buffer,
    theme: UiTheme,
) {
    let val = value.unwrap_or(0.0);
    let status = classify_voltage(val, min, max);
    let val_style = match status {
        VoltStatus::Nominal | VoltStatus::InRange => theme.ok_bold(),
        VoltStatus::UnderMin | VoltStatus::InvalidLimits => theme.warn_bold(),
        VoltStatus::OverMax => theme.crit_bold(),
    };
    let bounds_style = match status {
        VoltStatus::InvalidLimits => Style::default().fg(theme.warn()),
        _ => theme.dim(),
    };
    let bounds_text = match (min, max) {
        (Some(lo), Some(hi)) => format!("{} – {}", fmt_volts(lo), fmt_volts(hi)),
        (Some(lo), None) => format!("min {}", fmt_volts(lo)),
        (None, Some(hi)) => format!("max {}", fmt_volts(hi)),
        (None, None) => "nominal".to_string(),
    };

    if area.width >= 48 {
        let [label_a, val_a, bar_a, bounds_a] =
            Layout::horizontal([Length(16), Length(7), Fill(1), Length(15)])
                .spacing(1)
                .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(fmt_volts(val), val_style))
            .alignment(Alignment::Right)
            .render(val_a, buf);
        RangeBar::new(val, min, max, theme).render(bar_a, buf);
        Paragraph::new(Span::styled(bounds_text, bounds_style))
            .alignment(Alignment::Right)
            .render(bounds_a, buf);
    } else if area.width >= 35 {
        let [label_a, val_a, bounds_a] = Layout::horizontal([Fill(1), Length(7), Length(15)])
            .spacing(1)
            .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(fmt_volts(val), val_style))
            .alignment(Alignment::Right)
            .render(val_a, buf);
        Paragraph::new(Span::styled(bounds_text, bounds_style))
            .alignment(Alignment::Right)
            .render(bounds_a, buf);
    } else {
        let [label_a, val_a] = Layout::horizontal([Fill(1), Length(7)])
            .spacing(1)
            .areas(area);
        Paragraph::new(label).render(label_a, buf);
        Paragraph::new(Span::styled(fmt_volts(val), val_style))
            .alignment(Alignment::Right)
            .render(val_a, buf);
    }
}

pub(super) fn draw_empty_panel(block: Block<'_>, area: Rect, buf: &mut Buffer, theme: UiTheme) {
    let inner = block.inner(area);
    block.render(area, buf);
    Paragraph::new(Span::styled("No data", theme.dim()))
        .alignment(Alignment::Center)
        .render(inner, buf);
}
