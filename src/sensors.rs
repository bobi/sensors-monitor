use crate::config::SmConfig;
use crate::drive_state::DrivePowerState;
use serde_json::{Map, Value};
use std::time::{Duration, Instant};

// some drives report unrealistically high "max" values that would break the gauge scale
const DRIVE_TEMP_MAX_CAP: f64 = 150.0;

#[derive(Debug, Clone)]
pub struct Temp {
    pub chip_id: String,
    pub chip_label: String,
    pub sensor_label: String,
    pub chip_order: i32,
    pub value: Option<f64>,
    pub high: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct HddTemp {
    pub chip_id: String,
    pub chip_label: String,
    pub sensor_label: String,
    pub chip_order: i32,
    pub value: Option<f64>,
    pub high: Option<f64>,
    pub lowest: Option<f64>,
    pub highest: Option<f64>,
    pub power_state: Option<DrivePowerState>,
}

#[derive(Debug, Clone)]
pub struct Voltage {
    pub chip_id: String,
    pub chip_label: String,
    pub sensor_label: String,
    pub chip_order: i32,
    pub value: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct FanSpeed {
    pub chip_id: String,
    pub chip_label: String,
    pub sensor_label: String,
    pub chip_order: i32,
    pub value: Option<f64>,
    pub min: Option<f64>,
    pub alarm: Option<bool>,
    pub pwm_pct: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct SensorsData {
    pub volts: Vec<Voltage>,
    pub temps: Vec<Temp>,
    pub hdd_temps: Vec<HddTemp>,
    pub fans: Vec<FanSpeed>,
}

enum ChipKind {
    CpuTemp,
    DriveTemp,
    Acpitz,
    Other,
}

fn chip_kind(chip_id: &str) -> ChipKind {
    if chip_id.starts_with("coretemp-")
        || chip_id.starts_with("k10temp-")
        || chip_id.starts_with("zenpower-")
    {
        ChipKind::CpuTemp
    } else if chip_id.starts_with("drivetemp-") || chip_id.starts_with("nvme") {
        ChipKind::DriveTemp
    } else if chip_id.starts_with("acpitz-") {
        ChipKind::Acpitz
    } else {
        ChipKind::Other
    }
}

fn get_chip_order(chip_id: &str) -> i32 {
    match chip_kind(chip_id) {
        ChipKind::CpuTemp => 1,
        ChipKind::DriveTemp => 2,
        ChipKind::Acpitz => 3,
        ChipKind::Other => i32::MAX,
    }
}

fn get_custom_chip_label(chip_id: &str, config: &SmConfig) -> String {
    config
        .sensors
        .get(chip_id)
        .and_then(|c| c.get("label"))
        .cloned()
        .unwrap_or_else(|| chip_id.to_string())
}

fn get_custom_sensor_label(
    chip_id: &str,
    sensor_label: &str,
    raw_sensor_id: Option<&str>,
    config: &SmConfig,
) -> String {
    if let Some(chip_cfg) = config.sensors.get(chip_id) {
        if let Some(custom) = chip_cfg.get(sensor_label) {
            return custom.clone();
        }
        if let Some(raw_id) = raw_sensor_id
            && let Some(custom) = chip_cfg.get(raw_id)
        {
            return custom.clone();
        }
    }
    sensor_label.to_string()
}

fn is_chip_visible(chip_id: &str, config: &SmConfig) -> bool {
    config
        .sensors
        .get(chip_id)
        .and_then(|c| c.get("visible"))
        .and_then(|s| s.parse::<bool>().ok())
        .unwrap_or(true)
}

fn is_sensor_visible(
    chip_id: &str,
    sensor_label: &str,
    raw_sensor_id: Option<&str>,
    config: &SmConfig,
) -> bool {
    !config
        .sensors
        .get(chip_id)
        .and_then(|c| c.get("hidden_sensoers"))
        .is_some_and(|hidden| {
            hidden
                .split(',')
                .any(|h| h == sensor_label || raw_sensor_id.is_some_and(|r| h == r))
        })
}

fn sort_sensors_data(output: &mut SensorsData) {
    macro_rules! sort_by_chip {
        ($v:expr) => {
            $v.sort_by(|a, b| {
                a.chip_order
                    .cmp(&b.chip_order)
                    .then_with(|| a.chip_id.cmp(&b.chip_id))
            });
        };
    }
    sort_by_chip!(output.temps);
    sort_by_chip!(output.hdd_temps);
    sort_by_chip!(output.volts);
    sort_by_chip!(output.fans);
}

// ── JSON fixture backend (used with `-j` / `--lm-sensors-json` and tests) ─────

fn parse_sensor_fields<T>(
    fields: &Map<String, Value>,
    make: impl Fn() -> T,
    mut assign: impl FnMut(&mut T, &str, f64),
) -> Option<T> {
    let mut entry: Option<T> = None;
    for (name, value) in fields {
        let Some(v) = value.as_f64() else { continue };
        let e = entry.get_or_insert_with(&make);
        assign(e, name, v);
    }
    entry
}

fn parse_temp_sensor(
    chip_id: &str,
    sensor_id: &str,
    fields: &Map<String, Value>,
    config: &SmConfig,
) -> Option<Temp> {
    parse_sensor_fields(
        fields,
        || Temp {
            chip_id: chip_id.to_string(),
            chip_label: get_custom_chip_label(chip_id, config),
            sensor_label: get_custom_sensor_label(chip_id, sensor_id, None, config),
            chip_order: get_chip_order(chip_id),
            value: None,
            high: None,
        },
        |e, name, v| {
            if name.ends_with("_input") {
                e.value = Some(v);
            } else if name.ends_with("_max") {
                e.high = Some(v);
            }
        },
    )
}

fn parse_hdd_sensor(
    chip_id: &str,
    sensor_id: &str,
    fields: &Map<String, Value>,
    config: &SmConfig,
) -> Option<HddTemp> {
    parse_sensor_fields(
        fields,
        || HddTemp {
            chip_id: chip_id.to_string(),
            chip_label: get_custom_chip_label(chip_id, config),
            sensor_label: get_custom_sensor_label(chip_id, sensor_id, None, config),
            chip_order: get_chip_order(chip_id),
            value: None,
            high: None,
            lowest: None,
            highest: None,
            power_state: None,
        },
        |e, name, v| {
            if name.ends_with("_input") {
                e.value = Some(v);
            } else if name.ends_with("_max") && v <= DRIVE_TEMP_MAX_CAP {
                e.high = Some(v);
            } else if name.ends_with("_lowest") {
                e.lowest = Some(v);
            } else if name.ends_with("_highest") {
                e.highest = Some(v);
            }
        },
    )
}

fn extract_channel_index(name: &str, prefix: &str) -> Option<u32> {
    let rest = name.strip_prefix(prefix)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn parse_fan_sensor(
    chip_id: &str,
    sensor_id: &str,
    fields: &Map<String, Value>,
    config: &SmConfig,
) -> Option<(FanSpeed, Option<u32>)> {
    let mut channel: Option<u32> = None;
    let fan = parse_sensor_fields(
        fields,
        || FanSpeed {
            chip_id: chip_id.to_string(),
            chip_label: get_custom_chip_label(chip_id, config),
            sensor_label: get_custom_sensor_label(chip_id, sensor_id, None, config),
            chip_order: get_chip_order(chip_id),
            value: None,
            min: None,
            alarm: None,
            pwm_pct: None,
        },
        |e, name, v| {
            if channel.is_none() {
                channel = extract_channel_index(name, "fan");
            }
            if name.ends_with("_input") {
                e.value = Some(v);
            } else if name.ends_with("_min") {
                e.min = Some(v);
            } else if name.ends_with("_alarm") {
                e.alarm = Some(v != 0.0);
            }
        },
    )?;
    Some((fan, channel))
}

fn parse_pwm_field(fields: &Map<String, Value>) -> Option<(u32, f64)> {
    for (name, value) in fields {
        let Some(rest) = name.strip_prefix("pwm") else {
            continue;
        };
        if !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
            && let (Ok(ch), Some(v)) = (rest.parse::<u32>(), value.as_f64())
        {
            return Some((ch, v.clamp(0.0, 100.0)));
        }
    }
    None
}

fn parse_volt_sensor(
    chip_id: &str,
    sensor_id: &str,
    fields: &Map<String, Value>,
    config: &SmConfig,
) -> Option<Voltage> {
    parse_sensor_fields(
        fields,
        || Voltage {
            chip_id: chip_id.to_string(),
            chip_label: get_custom_chip_label(chip_id, config),
            sensor_label: get_custom_sensor_label(chip_id, sensor_id, None, config),
            chip_order: get_chip_order(chip_id),
            value: None,
            min: None,
            max: None,
        },
        |e, name, v| {
            if name.ends_with("_input") {
                e.value = Some(v);
            } else if name.ends_with("_min") {
                e.min = Some(v);
            } else if name.ends_with("_max") {
                e.max = Some(v);
            }
        },
    )
}

fn parse_sensors_json(sensors_json: &Value, config: &SmConfig) -> SensorsData {
    use std::collections::HashMap;

    let mut output = SensorsData::default();
    let Value::Object(sensors_json) = sensors_json else {
        return output;
    };

    let mut fan_channels: Vec<(usize, String, Option<u32>)> = Vec::new();
    let mut pwm_map: HashMap<(String, u32), f64> = HashMap::new();

    for (chip_id, chip_data) in sensors_json {
        if !is_chip_visible(chip_id, config) {
            continue;
        }
        let Value::Object(chip_data) = chip_data else {
            continue;
        };
        let is_drive = matches!(chip_kind(chip_id), ChipKind::DriveTemp);

        for (sensor_id, sensor_values) in chip_data {
            let Value::Object(fields) = sensor_values else {
                continue;
            };
            if !is_sensor_visible(chip_id, sensor_id, None, config) {
                continue;
            }

            if fields.keys().any(|k| k.starts_with("temp")) {
                if is_drive {
                    output
                        .hdd_temps
                        .extend(parse_hdd_sensor(chip_id, sensor_id, fields, config));
                } else {
                    output
                        .temps
                        .extend(parse_temp_sensor(chip_id, sensor_id, fields, config));
                }
            } else if fields.keys().any(|k| k.starts_with("fan")) {
                if let Some((fan, ch)) = parse_fan_sensor(chip_id, sensor_id, fields, config) {
                    let idx = output.fans.len();
                    output.fans.push(fan);
                    fan_channels.push((idx, chip_id.clone(), ch));
                }
            } else if fields.keys().any(|k| k.starts_with("pwm")) {
                if let Some((ch, pct)) = parse_pwm_field(fields) {
                    pwm_map.insert((chip_id.clone(), ch), pct);
                }
            } else if fields.keys().any(|k| {
                k.starts_with("in") && k.as_bytes().get(2).is_some_and(u8::is_ascii_digit)
            }) {
                output
                    .volts
                    .extend(parse_volt_sensor(chip_id, sensor_id, fields, config));
            }
        }
    }

    for (idx, chip_id, ch) in fan_channels {
        if let Some(ch) = ch
            && let Some(&pct) = pwm_map.get(&(chip_id, ch))
        {
            output.fans[idx].pwm_pct = Some(pct);
        }
    }

    sort_sensors_data(&mut output);
    output
}

fn get_sensors_data_from_file(path: &str, config: &SmConfig) -> anyhow::Result<SensorsData> {
    let content = std::fs::read_to_string(path)?;
    let data: Value = serde_json::from_str(&content)?;
    Ok(parse_sensors_json(&data, config))
}

// ── SATA drive polling throttle ───────────────────────────────────────────────

/// Caches SATA `drivetemp-*` readings so non-NCQ SMART/ATA commands are not issued on every
/// fast UI refresh tick (which would repeatedly drain NCQ queues and can interfere with
/// drive standby timers).
#[derive(Debug, Default)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct DriveTempThrottle {
    cached: Vec<HddTemp>,
    last_read: Option<Instant>,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
impl DriveTempThrottle {
    fn should_poll(&self, now: Instant, interval: Duration, force: bool) -> bool {
        if force || interval.is_zero() {
            return true;
        }
        match self.last_read {
            None => true,
            Some(last) => now.saturating_duration_since(last) >= interval,
        }
    }

    fn update(&mut self, now: Instant, entries: Vec<HddTemp>) {
        self.cached = entries;
        self.last_read = Some(now);
    }

    fn cached(&self) -> &[HddTemp] {
        &self.cached
    }
}

// ── Native libsensors backend (Linux) ─────────────────────────────────────────

#[cfg(target_os = "linux")]
fn read_from_libsensors(
    lm: &lm_sensors::LMSensors,
    drive_cache: &mut crate::drive_state::DriveStateCache,
    drive_throttle: &mut DriveTempThrottle,
    config: &SmConfig,
    force_drives: bool,
) -> SensorsData {
    use lm_sensors::{Value as LmValue, feature::Kind as FeatureKind, value::Kind as ValueKind};
    use std::collections::HashMap;

    let now = Instant::now();
    let drive_interval = Duration::from_millis(config.defaults.drive_refresh);
    let poll_sata_drives = drive_throttle.should_poll(now, drive_interval, force_drives);

    let mut output = SensorsData::default();
    let mut fresh_sata_drives: Vec<HddTemp> = Vec::new();
    let mut fan_channels: Vec<(usize, String, Option<u32>)> = Vec::new();
    let mut pwm_map: HashMap<(String, u32), f64> = HashMap::new();

    for chip in lm.chip_iter(None) {
        let Ok(chip_id) = chip.name() else { continue };
        if !is_chip_visible(&chip_id, config) {
            continue;
        }
        let chip_label = get_custom_chip_label(&chip_id, config);
        let chip_order = get_chip_order(&chip_id);
        let is_drive = matches!(chip_kind(&chip_id), ChipKind::DriveTemp);
        let is_sata_drive = chip_id.starts_with("drivetemp-")
            || config
                .sensors
                .get(&chip_id)
                .is_some_and(|c| c.contains_key("device"));

        if is_sata_drive && !poll_sata_drives {
            continue;
        }

        let power_state = if is_drive {
            let configured_device = config
                .sensors
                .get(&chip_id)
                .and_then(|c| c.get("device"))
                .map(String::as_str);
            drive_cache.query(&chip_id, configured_device)
        } else {
            None
        };

        for feature in chip.feature_iter() {
            let Some(kind) = feature.kind() else { continue };
            let raw_name = feature.name().and_then(Result::ok);
            let label = feature
                .label()
                .ok()
                .or_else(|| raw_name.map(str::to_string))
                .unwrap_or_default();

            if !is_sensor_visible(&chip_id, &label, raw_name, config) {
                continue;
            }
            let sensor_label = get_custom_sensor_label(&chip_id, &label, raw_name, config);

            match kind {
                FeatureKind::Temperature if is_drive => {
                    let mut entry = HddTemp {
                        chip_id: chip_id.clone(),
                        chip_label: chip_label.clone(),
                        sensor_label,
                        chip_order,
                        value: None,
                        high: None,
                        lowest: None,
                        highest: None,
                        power_state,
                    };
                    for sf in feature.sub_feature_iter() {
                        match sf.kind() {
                            Some(ValueKind::TemperatureInput) => {
                                if let Ok(LmValue::TemperatureInput(v)) = sf.value() {
                                    entry.value = Some(v);
                                }
                            }
                            Some(ValueKind::TemperatureMaximum) => {
                                if let Ok(LmValue::TemperatureMaximum(v)) = sf.value()
                                    && v <= DRIVE_TEMP_MAX_CAP
                                {
                                    entry.high = Some(v);
                                }
                            }
                            Some(ValueKind::TemperatureLowest) => {
                                if let Ok(LmValue::TemperatureLowest(v)) = sf.value() {
                                    entry.lowest = Some(v);
                                }
                            }
                            Some(ValueKind::TemperatureHighest) => {
                                if let Ok(LmValue::TemperatureHighest(v)) = sf.value() {
                                    entry.highest = Some(v);
                                }
                            }
                            _ => {}
                        }
                    }
                    if is_sata_drive {
                        fresh_sata_drives.push(entry);
                    } else {
                        output.hdd_temps.push(entry);
                    }
                }
                FeatureKind::Temperature => {
                    let mut entry = Temp {
                        chip_id: chip_id.clone(),
                        chip_label: chip_label.clone(),
                        sensor_label,
                        chip_order,
                        value: None,
                        high: None,
                    };
                    let mut has_any = false;
                    for sf in feature.sub_feature_iter() {
                        match sf.kind() {
                            Some(ValueKind::TemperatureInput) => {
                                if let Ok(LmValue::TemperatureInput(v)) = sf.value() {
                                    entry.value = Some(v);
                                    has_any = true;
                                }
                            }
                            Some(ValueKind::TemperatureMaximum) => {
                                if let Ok(LmValue::TemperatureMaximum(v)) = sf.value() {
                                    entry.high = Some(v);
                                    has_any = true;
                                }
                            }
                            _ => {}
                        }
                    }
                    if has_any {
                        output.temps.push(entry);
                    }
                }
                FeatureKind::Fan => {
                    let mut entry = FanSpeed {
                        chip_id: chip_id.clone(),
                        chip_label: chip_label.clone(),
                        sensor_label,
                        chip_order,
                        value: None,
                        min: None,
                        alarm: None,
                        pwm_pct: None,
                    };
                    let mut has_any = false;
                    for sf in feature.sub_feature_iter() {
                        match sf.kind() {
                            Some(ValueKind::FanInput) => {
                                if let Ok(LmValue::FanInput(v)) = sf.value() {
                                    entry.value = Some(v);
                                    has_any = true;
                                }
                            }
                            Some(ValueKind::FanMinimum) => {
                                if let Ok(LmValue::FanMinimum(v)) = sf.value() {
                                    entry.min = Some(v);
                                    has_any = true;
                                }
                            }
                            Some(ValueKind::FanAlarm) => {
                                if let Ok(LmValue::FanAlarm(a)) = sf.value() {
                                    entry.alarm = Some(a);
                                    has_any = true;
                                }
                            }
                            _ => {}
                        }
                    }
                    if has_any {
                        let ch = raw_name.and_then(|n| extract_channel_index(n, "fan"));
                        let idx = output.fans.len();
                        output.fans.push(entry);
                        fan_channels.push((idx, chip_id.clone(), ch));
                    }
                }
                FeatureKind::PulseWidthModulation => {
                    if let Some(ch) = raw_name.and_then(|n| extract_channel_index(n, "pwm")) {
                        for sf in feature.sub_feature_iter() {
                            if matches!(sf.kind(), Some(ValueKind::PulseWidthModulationValue))
                                && let Ok(LmValue::PulseWidthModulationValue(v)) = sf.value()
                            {
                                pwm_map.insert((chip_id.clone(), ch), v.clamp(0.0, 100.0));
                                break;
                            }
                        }
                    }
                }
                FeatureKind::Voltage => {
                    let mut entry = Voltage {
                        chip_id: chip_id.clone(),
                        chip_label: chip_label.clone(),
                        sensor_label,
                        chip_order,
                        value: None,
                        min: None,
                        max: None,
                    };
                    let mut has_any = false;
                    for sf in feature.sub_feature_iter() {
                        match sf.kind() {
                            Some(ValueKind::VoltageInput) => {
                                if let Ok(LmValue::VoltageInput(v)) = sf.value() {
                                    entry.value = Some(v);
                                    has_any = true;
                                }
                            }
                            Some(ValueKind::VoltageMinimum) => {
                                if let Ok(LmValue::VoltageMinimum(v)) = sf.value() {
                                    entry.min = Some(v);
                                    has_any = true;
                                }
                            }
                            Some(ValueKind::VoltageMaximum) => {
                                if let Ok(LmValue::VoltageMaximum(v)) = sf.value() {
                                    entry.max = Some(v);
                                    has_any = true;
                                }
                            }
                            _ => {}
                        }
                    }
                    if has_any {
                        output.volts.push(entry);
                    }
                }
                _ => {}
            }
        }
    }

    for (idx, chip_id, ch) in fan_channels {
        if let Some(ch) = ch
            && let Some(&pct) = pwm_map.get(&(chip_id, ch))
        {
            output.fans[idx].pwm_pct = Some(pct);
        }
    }

    if poll_sata_drives {
        drive_throttle.update(now, fresh_sata_drives.clone());
        output.hdd_temps.extend(fresh_sata_drives);
    } else {
        output
            .hdd_temps
            .extend(drive_throttle.cached().iter().cloned());
    }

    sort_sensors_data(&mut output);
    output
}

// ── Public reader API ─────────────────────────────────────────────────────────

enum ReaderBackend {
    JsonFile(String),
    #[cfg(target_os = "linux")]
    LibSensors {
        lm: lm_sensors::LMSensors,
        drive_cache: crate::drive_state::DriveStateCache,
        drive_throttle: DriveTempThrottle,
    },
}

pub struct SensorsReader {
    backend: ReaderBackend,
}

impl SensorsReader {
    pub fn new(
        lm_sensors_config: Option<&str>,
        lm_sensors_json: Option<&str>,
    ) -> anyhow::Result<Self> {
        if let Some(path) = lm_sensors_json {
            return Ok(Self {
                backend: ReaderBackend::JsonFile(path.to_string()),
            });
        }

        #[cfg(target_os = "linux")]
        {
            let mut init = lm_sensors::Initializer::default();
            if let Some(cfg_path) = lm_sensors_config {
                init = init.config_path(cfg_path);
            }
            let lm = init.initialize()?;
            Ok(Self {
                backend: ReaderBackend::LibSensors {
                    lm,
                    drive_cache: crate::drive_state::DriveStateCache::default(),
                    drive_throttle: DriveTempThrottle::default(),
                },
            })
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = lm_sensors_config;
            anyhow::bail!(
                "Direct libsensors reading is only supported on Linux. Pass --lm-sensors-json (-j) to load a JSON fixture."
            );
        }
    }

    pub fn read(&mut self, config: &SmConfig, force_drives: bool) -> anyhow::Result<SensorsData> {
        match &mut self.backend {
            ReaderBackend::JsonFile(path) => {
                let _ = force_drives;
                get_sensors_data_from_file(path, config)
            }
            #[cfg(target_os = "linux")]
            ReaderBackend::LibSensors {
                lm,
                drive_cache,
                drive_throttle,
            } => Ok(read_from_libsensors(
                lm,
                drive_cache,
                drive_throttle,
                config,
                force_drives,
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    #[test]
    fn parses_all_sensor_categories_and_sorts_by_chip_order() {
        let raw = json!({
            "it8613-isa-0a30": {
                "temp1": { "temp1_input": 42.0, "temp1_max": 90.0 },
                "fan2": { "fan2_input": 1200.0, "fan2_min": 300.0, "fan2_alarm": 0.0 },
                "fan3": { "fan3_input": 0.0, "fan3_min": 100.0, "fan3_alarm": 1.0 },
                "pwm2": { "pwm2": 63.5, "pwm2_freq": 23437.0, "pwm2_enable": 2.0 },
                "in0": { "in0_input": 3.31, "in0_min": 3.13, "in0_max": 3.47 },
                "intrusion0": { "intrusion0_alarm": 1.0 }
            },
            "acpitz-acpi-0": {
                "temp1": { "temp1_input": 28.0 }
            },
            "nvme-pci-0300": {
                "Composite": { "temp1_input": 39.0, "temp1_max": 84.0 },
                "Sensor 1": { "temp2_input": 52.0, "temp2_max": 65261.85 }
            },
            "drivetemp-scsi-0-0": {
                "temp1": {
                    "temp1_input": 31.0,
                    "temp1_max": 55.0,
                    "temp1_lowest": 24.0,
                    "temp1_highest": 35.0
                }
            },
            "coretemp-isa-0000": {
                "Package id 0": { "temp1_input": 48.0, "temp1_max": 105.0 }
            }
        });

        let data = parse_sensors_json(&raw, &SmConfig::default());

        // Temperatures sorted: coretemp (1) -> acpitz (3) -> it8613 (MAX)
        assert_eq!(data.temps.len(), 3);
        assert_eq!(data.temps[0].chip_id, "coretemp-isa-0000");
        assert_eq!(data.temps[1].chip_id, "acpitz-acpi-0");
        assert_eq!(data.temps[2].chip_id, "it8613-isa-0a30");

        // Drives: drivetemp + nvme (2 sensors), unrealistic max > 150 capped to None
        assert_eq!(data.hdd_temps.len(), 3);
        assert_eq!(data.hdd_temps[0].chip_id, "drivetemp-scsi-0-0");
        assert_eq!(data.hdd_temps[0].lowest, Some(24.0));
        assert_eq!(data.hdd_temps[0].highest, Some(35.0));
        let nvme_sensor1 = data
            .hdd_temps
            .iter()
            .find(|t| t.sensor_label == "Sensor 1")
            .unwrap();
        assert_eq!(nvme_sensor1.high, None);

        // Fans: alarm bool and matching PWM channel parsed properly
        assert_eq!(data.fans.len(), 2);
        let fan2 = data.fans.iter().find(|f| f.sensor_label == "fan2").unwrap();
        assert_eq!(fan2.pwm_pct, Some(63.5));
        let fan3 = data.fans.iter().find(|f| f.sensor_label == "fan3").unwrap();
        assert_eq!(fan3.alarm, Some(true));
        assert_eq!(fan3.pwm_pct, None);

        // Voltages: intrusion0 must NOT be included
        assert_eq!(data.volts.len(), 1);
        assert_eq!(data.volts[0].sensor_label, "in0");
    }

    #[test]
    fn respects_visibility_hidden_sensors_and_custom_labels() {
        let raw = json!({
            "hidden-chip-0": {
                "temp1": { "temp1_input": 50.0 }
            },
            "coretemp-isa-0000": {
                "Package id 0": { "temp1_input": 45.0, "temp1_max": 100.0 },
                "Core 0": { "temp2_input": 40.0, "temp2_max": 100.0 }
            }
        });

        let mut cfg = SmConfig::default();
        cfg.sensors.insert(
            "hidden-chip-0".into(),
            HashMap::from([("visible".into(), "false".into())]),
        );
        cfg.sensors.insert(
            "coretemp-isa-0000".into(),
            HashMap::from([
                ("label".into(), "CPU".into()),
                ("hidden_sensoers".into(), "Core 0".into()),
                ("Package id 0".into(), "Pkg".into()),
            ]),
        );

        let data = parse_sensors_json(&raw, &cfg);
        assert_eq!(data.temps.len(), 1);
        assert_eq!(data.temps[0].chip_label, "CPU");
        assert_eq!(data.temps[0].sensor_label, "Pkg");
    }

    #[test]
    fn custom_label_and_visibility_match_either_display_label_or_raw_id() {
        let mut cfg = SmConfig::default();
        cfg.sensors.insert(
            "it8613-isa-0a30".into(),
            HashMap::from([
                ("in0".into(), "+3.3V Always".into()),
                ("hidden_sensoers".into(), "temp2,fan3".into()),
            ]),
        );

        assert_eq!(
            get_custom_sensor_label("it8613-isa-0a30", "in0_label", Some("in0"), &cfg),
            "+3.3V Always"
        );
        assert!(!is_sensor_visible(
            "it8613-isa-0a30",
            "Chipset",
            Some("temp2"),
            &cfg
        ));
        assert!(is_sensor_visible(
            "it8613-isa-0a30",
            "Board",
            Some("temp1"),
            &cfg
        ));
    }

    #[test]
    fn amd_cpu_chips_sort_at_top_like_coretemp() {
        let raw = json!({
            "nct6775-isa-0290": {
                "SYSTIN": { "temp1_input": 35.0 }
            },
            "acpitz-acpi-0": {
                "temp1": { "temp1_input": 30.0 }
            },
            "k10temp-pci-00c3": {
                "Tctl": { "temp1_input": 52.0 }
            },
            "zenpower-pci-00c3": {
                "Tdie": { "temp1_input": 50.0 }
            }
        });
        let data = parse_sensors_json(&raw, &SmConfig::default());
        assert_eq!(data.temps.len(), 4);
        assert_eq!(data.temps[0].chip_id, "k10temp-pci-00c3");
        assert_eq!(data.temps[1].chip_id, "zenpower-pci-00c3");
        assert_eq!(data.temps[2].chip_id, "acpitz-acpi-0");
        assert_eq!(data.temps[3].chip_id, "nct6775-isa-0290");
    }

    #[test]
    fn json_reader_errors_on_missing_file() {
        let mut reader =
            SensorsReader::new(None, Some("/nonexistent/sensors-fixture.json")).unwrap();
        assert!(reader.read(&SmConfig::default(), true).is_err());
    }

    #[test]
    fn drive_temp_throttle_respects_interval_force_and_zero_disable() {
        let mut throttle = DriveTempThrottle::default();
        let t0 = Instant::now();
        let interval = Duration::from_secs(15);

        // First read always polls
        assert!(throttle.should_poll(t0, interval, false));
        throttle.update(
            t0,
            vec![HddTemp {
                chip_id: "drivetemp-scsi-0-0".into(),
                chip_label: "HDD".into(),
                sensor_label: String::new(),
                chip_order: 2,
                value: Some(28.0),
                high: Some(55.0),
                lowest: None,
                highest: None,
                power_state: Some(DrivePowerState::Standby),
            }],
        );
        assert_eq!(throttle.cached().len(), 1);

        // Within interval: skip unless forced or interval == 0
        let t1 = t0 + Duration::from_secs(5);
        assert!(!throttle.should_poll(t1, interval, false));
        assert!(throttle.should_poll(t1, interval, true));
        assert!(throttle.should_poll(t1, Duration::ZERO, false));

        // At/after interval: poll again
        let t2 = t0 + Duration::from_secs(15);
        assert!(throttle.should_poll(t2, interval, false));
    }
}
