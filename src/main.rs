use crate::cli::SmArgs;
use anyhow::Result;
use clap::Parser;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    style::{Attribute, ResetColor, SetAttribute},
};
use ratatui::DefaultTerminal;
use ratatui_themes::{Theme, ThemeName};
use std::io;
use std::str::FromStr;
use std::time::{Duration, Instant};

mod cli;
mod config;
mod drive_state;
mod metrics;
mod sensors;
mod ui;

const DEFAULT_THEME: ThemeName = ThemeName::TokyoNight;

fn main() -> Result<()> {
    let args = SmArgs::parse();
    let (config, config_warnings) = config::load_config(&args.config)?;
    let app = App::new(&args, config, config_warnings)?;

    let mut terminal = ratatui::init();
    // Reset any lingering SGR attributes/colors (e.g. left by btop) before clearing the
    // alternate screen so Background Color Erase (BCE) clears with the default background.
    let _ = execute!(io::stdout(), SetAttribute(Attribute::Reset), ResetColor);
    let _ = terminal.clear();

    let res = app.run(terminal);
    let _ = execute!(io::stdout(), SetAttribute(Attribute::Reset), ResetColor);
    ratatui::restore();
    res
}

struct App {
    exit: bool,
    force_refresh: bool,
    show_graphs: bool,
    config: config::SmConfig,
    config_warnings: Vec<String>,
    refresh_rate: Duration,
    fan_max_rpm: f64,
    theme: Theme,
    reader: sensors::SensorsReader,
    metrics: metrics::MetricsCollector,
}

const TICK_RATE: Duration = Duration::from_millis(100);
const MIN_REFRESH_MS: u64 = 100;

impl App {
    fn new(
        args: &SmArgs,
        config: config::SmConfig,
        mut config_warnings: Vec<String>,
    ) -> Result<Self> {
        let requested_refresh = args.refresh.unwrap_or(config.defaults.refresh);
        let refresh_rate = if requested_refresh >= MIN_REFRESH_MS {
            Duration::from_millis(requested_refresh)
        } else {
            config_warnings.push(format!(
                "refresh must be >= {MIN_REFRESH_MS}ms, clamping to {MIN_REFRESH_MS}ms"
            ));
            Duration::from_millis(MIN_REFRESH_MS)
        };
        let fan_max_rpm = if config.defaults.fan_max_rpm > 0.0 {
            config.defaults.fan_max_rpm
        } else {
            config_warnings.push("fan_max_rpm must be positive, using default".to_string());
            config::DEFAULT_FAN_MAX_RPM
        };

        let requested_theme = args
            .theme
            .as_deref()
            .or(config.defaults.theme.as_deref());
        let theme_name = match requested_theme {
            Some(name) => match ThemeName::from_str(name) {
                Ok(parsed) => parsed,
                Err(_) => {
                    config_warnings.push(format!(
                        "Unknown theme '{name}', using {}",
                        DEFAULT_THEME.display_name()
                    ));
                    DEFAULT_THEME
                }
            },
            None => DEFAULT_THEME,
        };

        let lm_sensors_config = args
            .lm_sensors_config
            .as_deref()
            .or(config.defaults.lm_sensors_config.as_deref());
        let lm_sensors_json = args
            .lm_sensors_json
            .as_deref()
            .or(config.defaults.lm_sensors_json.as_deref());
        let reader = sensors::SensorsReader::new(lm_sensors_config, lm_sensors_json)?;

        Ok(Self {
            exit: false,
            force_refresh: true,
            show_graphs: true,
            config,
            config_warnings,
            refresh_rate,
            fan_max_rpm,
            theme: Theme::new(theme_name),
            reader,
            metrics: metrics::MetricsCollector::new(),
        })
    }

    fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
        let mut last_tick = Instant::now();
        let mut last_refresh = Instant::now();
        let mut sensor_data = sensors::SensorsData::default();
        let mut last_error: Option<String> = None;

        while self.is_running() {
            if self.force_refresh || last_refresh.elapsed() >= self.refresh_rate {
                match self.reader.read(&self.config, self.force_refresh) {
                    Ok(data) => {
                        sensor_data = data;
                        last_error = None;
                    }
                    Err(e) => last_error = Some(format!("{e:#}")),
                }
                self.metrics.sample();
                last_refresh = Instant::now();
                self.force_refresh = false;
            }

            terminal.draw(|f| {
                let mut widget = ui::SmUi::new(
                    &sensor_data,
                    self.metrics.snapshot(),
                    self.refresh_rate,
                    self.theme,
                    self.fan_max_rpm,
                )
                .with_graphs(self.show_graphs);
                if !self.config_warnings.is_empty() {
                    widget = widget.with_config_warnings(&self.config_warnings);
                }
                if let Some(ref err) = last_error {
                    widget = widget.with_error(err);
                }
                f.render_widget(widget, f.area())
            })?;

            let timeout = TICK_RATE.saturating_sub(last_tick.elapsed());
            if event::poll(timeout)?
                && let Event::Key(key) = event::read()?
            {
                self.handle_key_press(key);
            }

            if last_tick.elapsed() >= TICK_RATE {
                last_tick = Instant::now();
            }
        }
        Ok(())
    }

    fn handle_key_press(&mut self, key: event::KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.exit = true,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => self.exit = true,
            KeyCode::Char('r') => self.force_refresh = true,
            KeyCode::Char('g') => self.show_graphs = !self.show_graphs,
            KeyCode::Char('t') => self.theme.next(),
            KeyCode::Char('T') => self.theme.prev(),
            _ => {}
        }
    }

    fn is_running(&self) -> bool {
        !self.exit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, KeyEventState};

    fn test_app(theme: Option<&str>, fan_max_rpm: f64) -> App {
        let args = SmArgs {
            refresh: Some(500),
            lm_sensors_config: None,
            lm_sensors_json: Some("testing/sensors-1.json".into()),
            config: "testing/sensors-monitor-odroid-test.conf".into(),
            theme: theme.map(str::to_string),
        };
        let mut cfg = config::SmConfig::default();
        cfg.defaults.fan_max_rpm = fan_max_rpm;
        App::new(&args, cfg, Vec::new()).unwrap()
    }

    fn key_event(code: KeyCode, modifiers: KeyModifiers, kind: KeyEventKind) -> KeyEvent {
        KeyEvent {
            code,
            modifiers,
            kind,
            state: KeyEventState::NONE,
        }
    }

    #[test]
    fn app_handles_keybindings_and_ignores_key_releases() {
        let mut app = test_app(Some("tokyo-night"), 2500.0);
        app.force_refresh = false;
        assert_eq!(app.theme.name, ThemeName::TokyoNight);
        assert!(app.show_graphs);
        assert!(app.is_running());

        // Key release must be ignored
        app.handle_key_press(key_event(
            KeyCode::Char('q'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        ));
        assert!(app.is_running());

        // 'r' triggers refresh
        app.handle_key_press(key_event(
            KeyCode::Char('r'),
            KeyModifiers::NONE,
            KeyEventKind::Press,
        ));
        assert!(app.force_refresh);

        // 'g' toggles graphs
        app.handle_key_press(key_event(
            KeyCode::Char('g'),
            KeyModifiers::NONE,
            KeyEventKind::Press,
        ));
        assert!(!app.show_graphs);

        // 't' and 'T' cycle themes forward and back
        app.handle_key_press(key_event(
            KeyCode::Char('t'),
            KeyModifiers::NONE,
            KeyEventKind::Press,
        ));
        assert_eq!(app.theme.name, ThemeName::TokyoNight.next());
        app.handle_key_press(key_event(
            KeyCode::Char('T'),
            KeyModifiers::SHIFT,
            KeyEventKind::Press,
        ));
        assert_eq!(app.theme.name, ThemeName::TokyoNight);

        // Ctrl+C exits
        app.handle_key_press(key_event(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL,
            KeyEventKind::Press,
        ));
        assert!(!app.is_running());
    }

    #[test]
    fn app_validates_theme_refresh_and_fan_max_rpm_with_warnings() {
        let args = SmArgs {
            refresh: Some(0),
            lm_sensors_config: None,
            lm_sensors_json: Some("testing/sensors-1.json".into()),
            config: "testing/sensors-monitor-odroid-test.conf".into(),
            theme: Some("nonexistent-theme".into()),
        };
        let mut cfg = config::SmConfig::default();
        cfg.defaults.fan_max_rpm = -100.0;
        let app = App::new(&args, cfg, Vec::new()).unwrap();

        assert_eq!(app.refresh_rate, Duration::from_millis(MIN_REFRESH_MS));
        assert_eq!(app.theme.name, DEFAULT_THEME);
        assert!((app.fan_max_rpm - config::DEFAULT_FAN_MAX_RPM).abs() < f64::EPSILON);
        assert_eq!(app.config_warnings.len(), 3);
        assert!(app.config_warnings.iter().any(|w| w.contains("refresh")));
        assert!(app.config_warnings.iter().any(|w| w.contains("fan_max_rpm")));
        assert!(app.config_warnings.iter().any(|w| w.contains("Unknown theme")));
    }
}
