mod format;
mod gauge;
mod graph;
mod render;
mod theme;

use crate::metrics::MetricsSnapshot;
use crate::sensors;
use graph::BrailleGraph;
use humantime::format_duration;
use ratatui::{
    layout::Constraint::{Fill, Length},
    prelude::*,
    widgets::{Block, BorderType, Padding, Paragraph, Widget},
};
use ratatui_themes::Theme;
use render::{
    combined_label, draw_empty_panel, render_chip_label, render_divider, render_fan_row,
    render_hdd_row, render_temp_row, render_volt_row, tree_label,
};
use std::time::Duration;
use theme::UiTheme;

const PANEL_PADDING: Padding = Padding::horizontal(1);
const GRAPH_ROW_HEIGHT: u16 = 6;
const MIN_HEIGHT_FOR_GRAPHS: u16 = 18;

trait SensorItem {
    fn chip_id(&self) -> &str;
    fn chip_label(&self) -> &str;
}

impl SensorItem for sensors::Temp {
    fn chip_id(&self) -> &str {
        &self.chip_id
    }
    fn chip_label(&self) -> &str {
        &self.chip_label
    }
}

impl SensorItem for sensors::HddTemp {
    fn chip_id(&self) -> &str {
        &self.chip_id
    }
    fn chip_label(&self) -> &str {
        &self.chip_label
    }
}

impl SensorItem for sensors::FanSpeed {
    fn chip_id(&self) -> &str {
        &self.chip_id
    }
    fn chip_label(&self) -> &str {
        &self.chip_label
    }
}

impl SensorItem for sensors::Voltage {
    fn chip_id(&self) -> &str {
        &self.chip_id
    }
    fn chip_label(&self) -> &str {
        &self.chip_label
    }
}

#[derive(Debug, PartialEq)]
enum SensorEntry<'a, T> {
    Divider,
    ChipLabel(&'a str),
    Sensor { item: &'a T, is_last: bool },
    Combined(&'a T),
}

fn build_sensor_entries<'a, T: SensorItem>(items: &'a [T]) -> Vec<SensorEntry<'a, T>> {
    let mut entries: Vec<SensorEntry<'a, T>> = Vec::new();
    let mut last_chip: Option<&'a str> = None;
    let mut iter = items.iter().peekable();

    while let Some(item) = iter.next() {
        let new_chip = last_chip != Some(item.chip_id());
        let next_same_chip = iter.peek().is_some_and(|n| n.chip_id() == item.chip_id());

        if new_chip {
            if last_chip.is_some() {
                entries.push(SensorEntry::Divider);
            }
            last_chip = Some(item.chip_id());
            if !next_same_chip {
                entries.push(SensorEntry::Combined(item));
                continue;
            }
            entries.push(SensorEntry::ChipLabel(item.chip_label()));
        }

        entries.push(SensorEntry::Sensor {
            item,
            is_last: !next_same_chip,
        });
    }
    entries
}

fn panel_block<'a>(title: &'a str, theme: UiTheme) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.border())
        .padding(PANEL_PADDING)
        .title(Line::from(Span::styled(format!(" {title} "), theme.title())))
}

fn render_sensor_panel<T: SensorItem>(
    items: &[T],
    area: Rect,
    buf: &mut Buffer,
    block: Block<'_>,
    theme: UiTheme,
    render_sensor: impl Fn(&T, bool, Rect, &mut Buffer),
    render_combined: impl Fn(&T, Rect, &mut Buffer),
) {
    if items.is_empty() {
        draw_empty_panel(block, area, buf, theme);
        return;
    }
    let inner = block.inner(area);
    Widget::render(block, area, buf);

    let entries = build_sensor_entries(items);
    let visible = entries.len().min(inner.height as usize);
    let constraints: Vec<Constraint> = (0..visible).map(|_| Length(1)).collect();
    let row_areas = Layout::vertical(constraints).split(inner);

    for (entry, &row_area) in entries.iter().take(visible).zip(row_areas.iter()) {
        match entry {
            SensorEntry::Divider => render_divider(row_area, buf, theme),
            SensorEntry::ChipLabel(label) => render_chip_label(label, row_area, buf, theme),
            SensorEntry::Sensor { item, is_last } => render_sensor(item, *is_last, row_area, buf),
            SensorEntry::Combined(item) => render_combined(item, row_area, buf),
        }
    }
}

// ── Widget impl ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct SmUi<'a> {
    data: &'a sensors::SensorsData,
    metrics: &'a MetricsSnapshot,
    refresh_rate: Duration,
    theme: UiTheme,
    fan_max_rpm: f64,
    show_graphs: bool,
    error: Option<&'a str>,
    config_warnings: &'a [String],
}

impl<'a> Widget for SmUi<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let outer = Block::default().padding(Padding::new(1, 1, 0, 0));
        let inner = outer.inner(area);

        let display_graphs = self.show_graphs && inner.height >= MIN_HEIGHT_FOR_GRAPHS;
        let (top_area, bottom_area, status_area) = if display_graphs {
            let [graph_area, top_a, bottom_a, status_a] = Layout::vertical([
                Length(GRAPH_ROW_HEIGHT),
                Fill(1),
                Fill(1),
                Length(1),
            ])
            .areas(inner);

            let [cpu_graph_area, gpu_graph_area] = Layout::horizontal([Fill(1), Fill(1)])
                .spacing(1)
                .areas(graph_area);

            self.draw_cpu_graph(cpu_graph_area, buf);
            self.draw_gpu_graph(gpu_graph_area, buf);
            (top_a, bottom_a, status_a)
        } else {
            let [top_a, bottom_a, status_a] =
                Layout::vertical([Fill(1), Fill(1), Length(1)]).areas(inner);
            (top_a, bottom_a, status_a)
        };

        let [top_left_area, top_right_area] = Layout::horizontal([Fill(1), Fill(1)])
            .spacing(1)
            .areas(top_area);

        let [bottom_left_area, bottom_right_area] = Layout::horizontal([Fill(1), Fill(1)])
            .spacing(1)
            .areas(bottom_area);

        self.draw_system_temperatures(top_left_area, buf);
        self.draw_fans_table(top_right_area, buf);
        self.draw_hdd_temp_table(bottom_left_area, buf);
        self.draw_voltage_table(bottom_right_area, buf);
        self.draw_status_bar(status_area, buf);

        outer.render(area, buf);
    }
}

// ── SmUi methods ───────────────────────────────────────────────────────────────

impl<'a> SmUi<'a> {
    pub fn new(
        data: &'a sensors::SensorsData,
        metrics: &'a MetricsSnapshot,
        refresh_rate: Duration,
        theme: Theme,
        fan_max_rpm: f64,
    ) -> Self {
        SmUi {
            data,
            metrics,
            refresh_rate,
            theme: UiTheme::from_theme(theme),
            fan_max_rpm,
            show_graphs: true,
            error: None,
            config_warnings: &[],
        }
    }

    pub fn with_graphs(mut self, show_graphs: bool) -> Self {
        self.show_graphs = show_graphs;
        self
    }

    pub fn with_error(mut self, error: &'a str) -> Self {
        self.error = Some(error);
        self
    }

    pub fn with_config_warnings(mut self, warnings: &'a [String]) -> Self {
        self.config_warnings = warnings;
        self
    }

    fn load_style(&self, pct: f64) -> Style {
        if pct >= 80.0 {
            self.theme.crit_bold()
        } else if pct >= 55.0 {
            self.theme.warn_bold()
        } else {
            self.theme.ok_bold()
        }
    }

    fn draw_cpu_graph(&self, area: Rect, buf: &mut Buffer) {
        let mut right_spans = vec![Span::raw(" ")];
        match self.metrics.latest_cpu() {
            Some(pct) => {
                right_spans.push(Span::styled(format!("{pct:.1}%"), self.load_style(pct)));
            }
            None => {
                right_spans.push(Span::styled("N/A", self.theme.dim()));
            }
        }
        if let Some(ghz) = self.metrics.cpu_freq_ghz {
            right_spans.push(Span::styled(format!(" · {ghz:.2} GHz"), self.theme.dim()));
        }
        right_spans.push(Span::raw(" "));

        let block = panel_block("CPU", self.theme)
            .title(Line::from(right_spans).alignment(Alignment::Right));
        let inner = block.inner(area);
        block.render(area, buf);
        BrailleGraph::new(&self.metrics.cpu_history, self.theme, self.theme.ok())
            .render(inner, buf);
    }

    fn draw_gpu_graph(&self, area: Rect, buf: &mut Buffer) {
        let title = match self.metrics.gpu_label.as_deref() {
            Some(label) => format!("GPU ({label})"),
            None => "GPU".to_string(),
        };
        let mut right_spans = vec![Span::raw(" ")];
        match self.metrics.latest_gpu() {
            Some(pct) => {
                right_spans.push(Span::styled(format!("{pct:.1}%"), self.load_style(pct)));
            }
            None => {
                right_spans.push(Span::styled("N/A", self.theme.dim()));
            }
        }
        match (self.metrics.gpu_freq_mhz, self.metrics.gpu_max_freq_mhz) {
            (Some(act), Some(max)) => {
                right_spans.push(Span::styled(
                    format!(" · {act}/{max} MHz"),
                    self.theme.dim(),
                ));
            }
            (Some(act), None) => {
                right_spans.push(Span::styled(format!(" · {act} MHz"), self.theme.dim()));
            }
            _ => {}
        }
        right_spans.push(Span::raw(" "));

        let block = panel_block(&title, self.theme)
            .title(Line::from(right_spans).alignment(Alignment::Right));
        let inner = block.inner(area);
        block.render(area, buf);
        BrailleGraph::new(
            &self.metrics.gpu_history,
            self.theme,
            self.theme.palette.info,
        )
        .render(inner, buf);
    }

    fn draw_status_bar(&self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let time_str = time_format::now()
            .ok()
            .and_then(|ts| time_format::strftime_local("%Y-%m-%d %H:%M:%S", ts).ok())
            .unwrap_or_default();

        let left_line = Line::from(vec![
            Span::styled(time_str, self.theme.label()),
            Span::styled(" │ ", self.theme.tree()),
            Span::styled("refresh: ", self.theme.dim()),
            Span::styled(format_duration(self.refresh_rate).to_string(), self.theme.value()),
        ]);

        let center_line = if let Some(err) = self.error {
            Line::from(Span::styled(format!("▲ Error: {err}"), self.theme.crit_bold()))
        } else if !self.config_warnings.is_empty() {
            Line::from(Span::styled(
                format!("▲ {}", self.config_warnings.join(" · ")),
                self.theme.warn_bold(),
            ))
        } else {
            Line::default()
        };

        let theme_label = self.theme.name.display_name();
        let right_full = Line::from(vec![
            Span::styled(" [r]", self.theme.key_pill_char()),
            Span::styled(" Refresh ", self.theme.key_pill()),
            Span::raw(" "),
            Span::styled(" [g]", self.theme.key_pill_char()),
            Span::styled(" Graphs ", self.theme.key_pill()),
            Span::raw(" "),
            Span::styled(" [t]", self.theme.key_pill_char()),
            Span::styled(format!(" {theme_label} "), self.theme.key_pill()),
            Span::raw(" "),
            Span::styled(" [q]", self.theme.key_pill_char()),
            Span::styled(" Quit ", self.theme.key_pill()),
        ]);
        let right_compact = Line::from(vec![
            Span::styled(" [r]", self.theme.key_pill_char()),
            Span::styled(" ", self.theme.key_pill()),
            Span::raw(" "),
            Span::styled(" [g]", self.theme.key_pill_char()),
            Span::styled(" ", self.theme.key_pill()),
            Span::raw(" "),
            Span::styled(" [t]", self.theme.key_pill_char()),
            Span::styled(" ", self.theme.key_pill()),
            Span::raw(" "),
            Span::styled(" [q]", self.theme.key_pill_char()),
            Span::styled(" Quit ", self.theme.key_pill()),
        ]);

        let left_w = left_line.width() as u16;
        let full_right_w = right_full.width() as u16;
        let center_w = center_line.width() as u16;

        let (right_line, right_w) = if area.width >= left_w + center_w + full_right_w + 4 {
            (right_full, full_right_w)
        } else {
            let w = right_compact.width() as u16;
            (right_compact, w)
        };

        let [left_a, center_a, right_a] =
            Layout::horizontal([Length(left_w), Fill(1), Length(right_w)])
                .spacing(1)
                .areas(area);

        Paragraph::new(left_line).render(left_a, buf);
        Paragraph::new(center_line)
            .alignment(Alignment::Center)
            .render(center_a, buf);
        Paragraph::new(right_line)
            .alignment(Alignment::Right)
            .render(right_a, buf);
    }

    fn draw_system_temperatures(&self, area: Rect, buf: &mut Buffer) {
        let theme = self.theme;
        render_sensor_panel(
            &self.data.temps,
            area,
            buf,
            panel_block("System Temperatures", theme),
            theme,
            |t, is_last, a, b| {
                render_temp_row(
                    tree_label(&t.sensor_label, is_last, theme),
                    t.value,
                    t.high,
                    a,
                    b,
                    theme,
                )
            },
            |t, a, b| {
                render_temp_row(
                    combined_label(&t.chip_label, &t.sensor_label, theme),
                    t.value,
                    t.high,
                    a,
                    b,
                    theme,
                )
            },
        );
    }

    fn draw_hdd_temp_table(&self, area: Rect, buf: &mut Buffer) {
        let theme = self.theme;
        let has_any_range = self
            .data
            .hdd_temps
            .iter()
            .any(|t| t.lowest.is_some() && t.highest.is_some());
        let has_any_power_state = self
            .data
            .hdd_temps
            .iter()
            .any(|t| t.power_state.is_some());
        render_sensor_panel(
            &self.data.hdd_temps,
            area,
            buf,
            panel_block("Drives Temperatures", theme),
            theme,
            |t, is_last, a, b| {
                render_hdd_row(
                    tree_label(&t.sensor_label, is_last, theme),
                    t.value,
                    t.high,
                    t.lowest,
                    t.highest,
                    t.power_state,
                    has_any_power_state,
                    has_any_range,
                    a,
                    b,
                    theme,
                )
            },
            |t, a, b| {
                render_hdd_row(
                    combined_label(&t.chip_label, &t.sensor_label, theme),
                    t.value,
                    t.high,
                    t.lowest,
                    t.highest,
                    t.power_state,
                    has_any_power_state,
                    has_any_range,
                    a,
                    b,
                    theme,
                )
            },
        );
    }

    fn draw_fans_table(&self, area: Rect, buf: &mut Buffer) {
        let theme = self.theme;
        let fan_max_rpm = self.fan_max_rpm;
        let has_any_pwm = self.data.fans.iter().any(|f| f.pwm_pct.is_some());
        render_sensor_panel(
            &self.data.fans,
            area,
            buf,
            panel_block("Fans", theme),
            theme,
            |f, is_last, a, b| {
                render_fan_row(
                    tree_label(&f.sensor_label, is_last, theme),
                    f.value,
                    f.min,
                    f.alarm,
                    f.pwm_pct,
                    has_any_pwm,
                    fan_max_rpm,
                    a,
                    b,
                    theme,
                )
            },
            |f, a, b| {
                render_fan_row(
                    combined_label(&f.chip_label, &f.sensor_label, theme),
                    f.value,
                    f.min,
                    f.alarm,
                    f.pwm_pct,
                    has_any_pwm,
                    fan_max_rpm,
                    a,
                    b,
                    theme,
                )
            },
        );
    }

    fn draw_voltage_table(&self, area: Rect, buf: &mut Buffer) {
        let theme = self.theme;
        render_sensor_panel(
            &self.data.volts,
            area,
            buf,
            panel_block("Voltages", theme),
            theme,
            |v, is_last, a, b| {
                render_volt_row(
                    tree_label(&v.sensor_label, is_last, theme),
                    v.value,
                    v.min,
                    v.max,
                    a,
                    b,
                    theme,
                )
            },
            |v, a, b| {
                render_volt_row(
                    combined_label(&v.chip_label, &v.sensor_label, theme),
                    v.value,
                    v.min,
                    v.max,
                    a,
                    b,
                    theme,
                )
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_themes::ThemeName;

    fn sample_temp(chip_id: &str, chip_label: &str, sensor_label: &str) -> sensors::Temp {
        sensors::Temp {
            chip_id: chip_id.to_string(),
            chip_label: chip_label.to_string(),
            sensor_label: sensor_label.to_string(),
            chip_order: 1,
            value: Some(40.0),
            high: Some(100.0),
        }
    }

    #[test]
    fn build_sensor_entries_creates_tree_and_dividers() {
        let items = vec![
            sample_temp("cpu", "CPU", "Core 1"),
            sample_temp("cpu", "CPU", "Core 2"),
            sample_temp("mb", "M/B", "System"),
        ];
        let entries = build_sensor_entries(&items);
        assert_eq!(entries.len(), 5);
        assert!(matches!(entries[0], SensorEntry::ChipLabel("CPU")));
        assert!(matches!(
            entries[1],
            SensorEntry::Sensor { is_last: false, .. }
        ));
        assert!(matches!(
            entries[2],
            SensorEntry::Sensor { is_last: true, .. }
        ));
        assert!(matches!(entries[3], SensorEntry::Divider));
        assert!(matches!(entries[4], SensorEntry::Combined(_)));
    }

    #[test]
    fn sm_ui_renders_cleanly_at_wide_and_narrow_sizes() {
        let data = sensors::SensorsData {
            temps: vec![
                sample_temp("cpu", "CPU", "Core 1"),
                sample_temp("cpu", "CPU", "Package"),
            ],
            hdd_temps: vec![
                sensors::HddTemp {
                    chip_id: "hdd0".into(),
                    chip_label: "Seagate ST2000DM008".into(),
                    sensor_label: String::new(),
                    chip_order: 2,
                    value: Some(28.0),
                    high: Some(55.0),
                    lowest: Some(23.0),
                    highest: Some(34.0),
                    power_state: Some(crate::drive_state::DrivePowerState::Active),
                },
                sensors::HddTemp {
                    chip_id: "hdd1".into(),
                    chip_label: "WDC WD40EFRX".into(),
                    sensor_label: String::new(),
                    chip_order: 2,
                    value: None,
                    high: Some(65.0),
                    lowest: Some(20.0),
                    highest: Some(28.0),
                    power_state: Some(crate::drive_state::DrivePowerState::Standby),
                },
            ],
            fans: vec![sensors::FanSpeed {
                chip_id: "mb".into(),
                chip_label: "M/B".into(),
                sensor_label: "SYS Fan 1".into(),
                chip_order: 3,
                value: Some(1167.0),
                min: Some(12.0),
                alarm: Some(false),
                pwm_pct: Some(63.5),
            }],
            volts: vec![sensors::Voltage {
                chip_id: "mb".into(),
                chip_label: "M/B".into(),
                sensor_label: "+3.3V".into(),
                chip_order: 3,
                value: Some(3.32),
                min: None,
                max: None,
            }],
        };

        let mut metrics = MetricsSnapshot::default();
        for v in [10.0, 22.0, 35.0, 48.0, 62.0, 28.0] {
            metrics.push_cpu(v);
        }
        metrics.cpu_freq_ghz = Some(2.45);
        for v in [5.0, 12.0, 18.0, 40.0, 15.0] {
            metrics.push_gpu(v);
        }
        metrics.gpu_label = Some("Intel".into());
        metrics.gpu_freq_mhz = Some(450);
        metrics.gpu_max_freq_mhz = Some(800);

        for (w, h) in [(140, 36), (80, 24), (50, 14)] {
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            SmUi::new(
                &data,
                &metrics,
                Duration::from_secs(2),
                Theme::new(ThemeName::TokyoNight),
                2500.0,
            )
            .render(area, &mut buf);

            if w >= 80 {
                let text: String = (0..h)
                    .flat_map(|y| (0..w).map(move |x| (x, y)))
                    .map(|(x, y)| buf[(x, y)].symbol())
                    .collect();
                assert!(text.contains("● ACT"));
                assert!(text.contains("◐ STB"));
                assert!(text.contains("—"));
                if w == 140 {
                    assert!(text.contains("28.0%"));
                    assert!(text.contains("2.45 GHz"));
                    assert!(text.contains("GPU (Intel)"));
                    assert!(text.contains("450/800 MHz"));
                    assert!(text.contains("64%"));
                }
            }
        }
    }

    #[test]
    fn renders_odroid_test_fixture_layout() {
        let (cfg, warnings) =
            crate::config::load_config("testing/sensors-monitor-odroid-test.conf").unwrap();
        let mut reader = crate::sensors::SensorsReader::new(
            cfg.defaults.lm_sensors_config.as_deref(),
            cfg.defaults.lm_sensors_json.as_deref(),
        )
        .unwrap();
        let data = reader.read(&cfg).unwrap();
        let metrics = MetricsSnapshot::default();

        let area = Rect::new(0, 0, 136, 32);
        let mut buf = Buffer::empty(area);
        let mut ui = SmUi::new(
            &data,
            &metrics,
            Duration::from_millis(cfg.defaults.refresh),
            Theme::new(ThemeName::TokyoNight),
            cfg.defaults.fan_max_rpm,
        );
        if !warnings.is_empty() {
            ui = ui.with_config_warnings(&warnings);
        }
        ui.render(area, &mut buf);

        let mut out = String::new();
        for y in 0..area.height {
            for x in 0..area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        assert!(out.contains("System Temperatures"));
        assert!(out.contains("Drives Temperatures"));
        assert!(out.contains("Fans"));
        assert!(out.contains("Voltages"));
        assert!(out.contains("Tokyo Night"));
        assert!(out.contains("├"));
        assert!(out.contains("64%"));
        assert!(!out.contains("Intrusion"));
    }

    fn buffer_to_string(buf: &Buffer, area: Rect) -> String {
        let mut out = String::new();
        for y in 0..area.height {
            for x in 0..area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn empty_data_shows_no_data_placeholders_and_clean_status() {
        let data = sensors::SensorsData::default();
        let metrics = MetricsSnapshot::default();
        let area = Rect::new(0, 0, 120, 28);
        let mut buf = Buffer::empty(area);

        SmUi::new(
            &data,
            &metrics,
            Duration::from_secs(2),
            Theme::new(ThemeName::TokyoNight),
            2500.0,
        )
        .render(area, &mut buf);

        let text = buffer_to_string(&buf, area);
        assert_eq!(text.matches("No data").count(), 4);
        assert!(!text.contains("ALARM"));
        assert!(!text.contains("● OK"));
    }

    #[test]
    fn status_bar_prioritizes_errors_and_displays_config_warnings() {
        let data = sensors::SensorsData::default();
        let metrics = MetricsSnapshot::default();
        let area = Rect::new(0, 0, 140, 24);

        let warnings = vec!["Unknown theme 'foo'".to_string()];
        let mut buf_warn = Buffer::empty(area);
        SmUi::new(
            &data,
            &metrics,
            Duration::from_secs(2),
            Theme::new(ThemeName::TokyoNight),
            2500.0,
        )
        .with_config_warnings(&warnings)
        .render(area, &mut buf_warn);
        assert!(buffer_to_string(&buf_warn, area).contains("Unknown theme 'foo'"));

        let mut buf_err = Buffer::empty(area);
        SmUi::new(
            &data,
            &metrics,
            Duration::from_secs(2),
            Theme::new(ThemeName::TokyoNight),
            2500.0,
        )
        .with_config_warnings(&warnings)
        .with_error("read failed")
        .render(area, &mut buf_err);
        let err_text = buffer_to_string(&buf_err, area);
        assert!(err_text.contains("▲ Error: read failed"));
        assert!(!err_text.contains("Unknown theme"));
    }

    #[test]
    fn graphs_can_be_toggled_off_and_auto_hide_on_short_terminals() {
        let data = sensors::SensorsData::default();
        let mut metrics = MetricsSnapshot::default();
        metrics.push_cpu(42.0);
        metrics.push_gpu(15.0);

        let area_tall = Rect::new(0, 0, 120, 28);
        let mut buf_hidden = Buffer::empty(area_tall);
        SmUi::new(
            &data,
            &metrics,
            Duration::from_secs(2),
            Theme::new(ThemeName::TokyoNight),
            2500.0,
        )
        .with_graphs(false)
        .render(area_tall, &mut buf_hidden);
        let hidden_text = buffer_to_string(&buf_hidden, area_tall);
        assert!(!hidden_text.contains("42.0%"));
        assert!(!hidden_text.contains("15.0%"));

        // Height 14 < MIN_HEIGHT_FOR_GRAPHS (18) -> auto-hides even when show_graphs = true
        let area_short = Rect::new(0, 0, 120, 14);
        let mut buf_short = Buffer::empty(area_short);
        SmUi::new(
            &data,
            &metrics,
            Duration::from_secs(2),
            Theme::new(ThemeName::TokyoNight),
            2500.0,
        )
        .with_graphs(true)
        .render(area_short, &mut buf_short);
        let short_text = buffer_to_string(&buf_short, area_short);
        assert!(!short_text.contains("42.0%"));
    }

    #[test]
    fn alarming_fan_shows_inline_badge_without_footer_summary() {
        let metrics = MetricsSnapshot::default();
        let area = Rect::new(0, 0, 136, 28);
        let data = sensors::SensorsData {
            fans: vec![sensors::FanSpeed {
                chip_id: "mb".into(),
                chip_label: "M/B".into(),
                sensor_label: "System Fan".into(),
                chip_order: 1,
                value: Some(0.0),
                min: Some(300.0),
                alarm: Some(true),
                pwm_pct: None,
            }],
            ..Default::default()
        };

        let mut buf = Buffer::empty(area);
        SmUi::new(
            &data,
            &metrics,
            Duration::from_secs(2),
            Theme::new(ThemeName::TokyoNight),
            2500.0,
        )
        .render(area, &mut buf);
        let text = buffer_to_string(&buf, area);
        assert!(text.contains("[ALARM]"));
        assert!(!text.contains("active fan alarm"));
    }
}
