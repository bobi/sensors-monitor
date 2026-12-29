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
}
