use config::{Config, ConfigError, Environment, File, FileFormat, Source};
use serde::Deserialize;
use std::collections::HashMap;

pub const DEFAULT_FAN_MAX_RPM: f64 = 2500.0;
pub const DEFAULT_DRIVE_REFRESH_MS: u64 = 15_000;

#[derive(Debug, Deserialize, Clone)]
pub struct SmConfigDefaults {
    #[serde(default = "default_refresh")]
    pub refresh: u64,
    #[serde(default = "default_drive_refresh")]
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub drive_refresh: u64,
    pub lm_sensors_json: Option<String>,
    pub lm_sensors_config: Option<String>,
    pub theme: Option<String>,
    #[serde(default = "default_fan_max_rpm")]
    pub fan_max_rpm: f64,
}

fn default_refresh() -> u64 {
    2000
}

fn default_drive_refresh() -> u64 {
    DEFAULT_DRIVE_REFRESH_MS
}

fn default_fan_max_rpm() -> f64 {
    DEFAULT_FAN_MAX_RPM
}

#[derive(Debug, Clone, Default)]
pub struct SmConfig {
    pub defaults: SmConfigDefaults,
    pub sensors: HashMap<String, HashMap<String, String>>,
}

impl Default for SmConfigDefaults {
    fn default() -> Self {
        Self {
            refresh: default_refresh(),
            drive_refresh: default_drive_refresh(),
            lm_sensors_json: None,
            lm_sensors_config: None,
            theme: None,
            fan_max_rpm: default_fan_max_rpm(),
        }
    }
}

const DEFAULTS_SECTION: &str = "defaults";

pub fn load_config(config_file: &str) -> Result<(SmConfig, Vec<String>), ConfigError> {
    let config = Config::builder()
        .add_source(
            File::with_name(config_file)
                .format(FileFormat::Ini)
                .required(false),
        )
        .add_source(Environment::with_prefix("SM_"))
        .build()?;

    let mut sm_config = SmConfig::default();
    let mut warnings: Vec<String> = Vec::new();

    match config.collect() {
        Ok(config_table) => {
            for (key, value) in config_table {
                if key == DEFAULTS_SECTION {
                    match value.try_deserialize::<SmConfigDefaults>() {
                        Ok(defaults) => sm_config.defaults = defaults,
                        Err(e) => warnings.push(format!("Failed to parse [defaults] section: {e}")),
                    }
                } else if let Ok(section_table) = value.into_table() {
                    let mut section = HashMap::new();
                    for (sub_key, sub_value) in section_table {
                        section.insert(sub_key, sub_value.into_string().unwrap_or_default());
                    }
                    sm_config.sensors.insert(key, section);
                }
            }
        }
        Err(e) => warnings.push(format!("Failed to read config: {e}")),
    }

    Ok((sm_config, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_config_path(suffix: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "sensors_monitor_test_{}_{}_{}.conf",
            std::process::id(),
            nanos,
            suffix
        ))
    }

    #[test]
    fn missing_config_file_uses_defaults_without_warnings() {
        let path = temp_config_path("missing");
        let (cfg, warnings) = load_config(path.to_str().unwrap()).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(cfg.defaults.refresh, 2000);
        assert_eq!(cfg.defaults.drive_refresh, DEFAULT_DRIVE_REFRESH_MS);
        assert!((cfg.defaults.fan_max_rpm - DEFAULT_FAN_MAX_RPM).abs() < f64::EPSILON);
        assert_eq!(cfg.defaults.theme, None);
        assert!(cfg.sensors.is_empty());
    }

    #[test]
    fn parses_defaults_and_sensor_sections_from_ini() {
        let path = temp_config_path("valid");
        std::fs::write(
            &path,
            "[defaults]\nrefresh = 750\ndrive_refresh = 30000\nfan_max_rpm = 3000\ntheme = nord\n\n[drivetemp-scsi-0-0]\nlabel = Main HDD\ndevice = /dev/sda\nvisible = true\n",
        )
        .unwrap();

        let (cfg, warnings) = load_config(path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);

        assert!(warnings.is_empty());
        assert_eq!(cfg.defaults.refresh, 750);
        assert_eq!(cfg.defaults.drive_refresh, 30000);
        assert!((cfg.defaults.fan_max_rpm - 3000.0).abs() < f64::EPSILON);
        assert_eq!(cfg.defaults.theme.as_deref(), Some("nord"));

        let drive = cfg.sensors.get("drivetemp-scsi-0-0").unwrap();
        assert_eq!(drive.get("label").map(String::as_str), Some("Main HDD"));
        assert_eq!(drive.get("device").map(String::as_str), Some("/dev/sda"));
    }

    #[test]
    fn invalid_defaults_section_produces_warning_and_keeps_defaults() {
        let path = temp_config_path("invalid_defaults");
        std::fs::write(&path, "[defaults]\nrefresh = not_a_number\n").unwrap();

        let (cfg, warnings) = load_config(path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("[defaults]"));
        assert_eq!(cfg.defaults.refresh, 2000);
    }

    #[test]
    fn loads_repo_odroid_test_config_cleanly() {
        let (cfg, warnings) = load_config("testing/sensors-monitor-odroid-test.conf").unwrap();
        assert!(warnings.is_empty());
        assert_eq!(cfg.defaults.refresh, 200);
        assert_eq!(
            cfg.defaults.lm_sensors_json.as_deref(),
            Some("testing/sensors-1.json")
        );
        assert!(cfg.sensors.contains_key("coretemp-isa-0000"));
        assert!(cfg.sensors.contains_key("it8613-isa-0a30"));
    }

    #[test]
    fn loads_repo_odroid_config_cleanly() {
        let (cfg, warnings) = load_config("sensors-monitor-odroid.conf").unwrap();
        assert!(warnings.is_empty());
        assert_eq!(cfg.defaults.refresh, 1000);
        assert_eq!(cfg.defaults.drive_refresh, 15_000);
        assert_eq!(cfg.defaults.theme.as_deref(), Some("tokyo-night"));
        assert!((cfg.defaults.fan_max_rpm - 2500.0).abs() < f64::EPSILON);

        let it8613 = cfg.sensors.get("it8613-isa-0a30").unwrap();
        let hidden = it8613.get("hidden_sensoers").unwrap();
        for ch in ["in4", "in5", "temp2", "temp3", "fan1", "fan3", "fan4", "fan5", "pwm3", "pwm4", "pwm5"] {
            assert!(hidden.split(',').any(|h| h == ch), "missing {ch} in hidden_sensoers");
        }
        assert_eq!(it8613.get("fan2").map(String::as_str), Some("System Fan"));
        assert_eq!(it8613.get("in9").map(String::as_str), Some("AVCC +3.3V"));

        let nic_active = cfg.sensors.get("r8169_0_200:00-mdio-0").unwrap();
        assert_eq!(nic_active.get("label").map(String::as_str), Some("RTL8125"));
        let nic_unused = cfg.sensors.get("r8169_0_100:00-mdio-0").unwrap();
        assert_eq!(nic_unused.get("visible").map(String::as_str), Some("false"));
    }
}
