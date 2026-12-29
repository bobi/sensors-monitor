use clap::Parser;

#[derive(Parser, Debug, Clone)]
#[clap(author, version, about, long_about = None)]
pub struct SmArgs {
    #[clap(
        short = 'r',
        long = "refresh",
        value_name = "MS",
        help = "Refresh interval in milliseconds"
    )]
    pub refresh: Option<u64>,
    #[clap(
        short = 'l',
        long = "lm-sensors-config",
        value_name = "PATH",
        help = "lm-sensors config file"
    )]
    pub lm_sensors_config: Option<String>,
    #[clap(
        short = 'j',
        long = "lm-sensors-json",
        value_name = "PATH",
        help = "lm-sensors JSON output file path"
    )]
    pub lm_sensors_json: Option<String>,
    #[clap(
        short = 'c',
        long = "config",
        value_name = "PATH",
        default_value = "/etc/sensors-monitor.conf",
        help = "Config file path"
    )]
    pub config: String,
    #[clap(
        short = 't',
        long = "theme",
        value_name = "NAME",
        help = "Color theme name (e.g. tokyo-night, dracula, nord, catppuccin-mocha)"
    )]
    pub theme: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_when_no_flags_passed() {
        let args = SmArgs::try_parse_from(["sensors-monitor"]).unwrap();
        assert_eq!(args.refresh, None);
        assert_eq!(args.lm_sensors_config, None);
        assert_eq!(args.lm_sensors_json, None);
        assert_eq!(args.config, "/etc/sensors-monitor.conf");
        assert_eq!(args.theme, None);
    }

    #[test]
    fn parses_all_short_and_long_flags() {
        let args = SmArgs::try_parse_from([
            "sensors-monitor",
            "-r",
            "500",
            "-l",
            "/etc/sensors.d/custom.conf",
            "-j",
            "testing/sensors-1.json",
            "-c",
            "custom.conf",
            "-t",
            "catppuccin-mocha",
        ])
        .unwrap();
        assert_eq!(args.refresh, Some(500));
        assert_eq!(
            args.lm_sensors_config.as_deref(),
            Some("/etc/sensors.d/custom.conf")
        );
        assert_eq!(
            args.lm_sensors_json.as_deref(),
            Some("testing/sensors-1.json")
        );
        assert_eq!(args.config, "custom.conf");
        assert_eq!(args.theme.as_deref(), Some("catppuccin-mocha"));
    }
}
