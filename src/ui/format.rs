use std::time::Duration;

pub(super) fn fmt_temp(v: f64) -> String {
    format!("{v:.1}°C")
}

pub(super) fn fmt_temp_compact_range(lo: f64, hi: f64) -> String {
    format!("({lo:.0}–{hi:.0}°C)")
}

pub(super) fn fmt_rpm(v: f64) -> String {
    format!("{v:.0} RPM")
}

pub(super) fn fmt_pwm(v: f64) -> String {
    format!("{v:.0}%")
}

pub(super) fn fmt_volts(v: f64) -> String {
    format!("{v:.2}V")
}

pub(super) fn fmt_duration(d: Duration) -> String {
    let total_ms = d.as_millis();
    if total_ms == 0 {
        return "0s".to_string();
    }
    let hours = total_ms / 3_600_000;
    let mins = (total_ms % 3_600_000) / 60_000;
    let secs = (total_ms % 60_000) / 1_000;
    let ms = total_ms % 1_000;

    let mut parts = Vec::new();
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if mins > 0 {
        parts.push(format!("{mins}m"));
    }
    if secs > 0 {
        parts.push(format!("{secs}s"));
    }
    if ms > 0 {
        parts.push(format!("{ms}ms"));
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sensor_units_consistently() {
        assert_eq!(fmt_temp(39.85), "39.9°C");
        assert_eq!(fmt_temp(0.0), "0.0°C");
        assert_eq!(fmt_temp_compact_range(23.0, 34.4), "(23–34°C)");
        assert_eq!(fmt_rpm(1167.4), "1167 RPM");
        assert_eq!(fmt_pwm(63.5), "64%");
        assert_eq!(fmt_volts(3.322), "3.32V");
    }

    #[test]
    fn formats_refresh_durations() {
        assert_eq!(fmt_duration(Duration::ZERO), "0s");
        assert_eq!(fmt_duration(Duration::from_millis(200)), "200ms");
        assert_eq!(fmt_duration(Duration::from_secs(1)), "1s");
        assert_eq!(fmt_duration(Duration::from_millis(1500)), "1s 500ms");
        assert_eq!(fmt_duration(Duration::from_secs(60)), "1m");
        assert_eq!(fmt_duration(Duration::from_secs(90)), "1m 30s");
        assert_eq!(fmt_duration(Duration::from_secs(3661)), "1h 1m 1s");
    }
}
