# Sensors Monitor

A terminal-based system monitor for Linux, displaying system temperatures, fan speeds, and voltages using the `lm_sensors` utility and a rich TUI.

## Features

- Displays CPU, drive, and other hardware temperatures
- Shows fan speeds and voltages
- Supports custom labels and visibility via config file
- Color-coded output for easy status recognition
- Uses [ratatui](https://ratatui.rs/) for a modern terminal UI

## Building and Running

### Building

To build the project, use the Cargo build command:

```sh
cargo build
```

To build an optimized release version, use:

```sh
cargo build --release
```

### Running

To run the application, use the Cargo run command:

```sh
cargo run -- -c sensors-monitor-odroid.conf
```

### Options

- `-r`, `--refresh <MS>`: Refresh interval in milliseconds (default: 2000)
- `-t`, `--theme <NAME>`: Color theme name (e.g. `tokyo-night`, `catppuccin-mocha`, `dracula`, `nord`, `gruvbox-dark`)
- `-l`, `--lm-sensors-config <PATH>`: lm-sensors config file
- `-j`, `--lm-sensors-json <PATH>`: lm-sensors JSON output file path
- `-c`, `--config <PATH>`: Config file path [default: /etc/sensors-monitor.conf]
- `-h`, `--help`: Print help
- `-V`, `--version`: Print version

### Keybindings

- `r`: Force immediate sensor refresh
- `g`: Toggle CPU/GPU live graphs row
- `t` / `T`: Cycle to next / previous color theme
- `q` / `Esc`: Quit

## Configuration

The app reads `/etc/sensors-monitor.conf` for customization. Example:

```ini
[defaults]
refresh = 2000
drive_refresh = 15000
theme = tokyo-night
fan_max_rpm = 2500

[coretemp-isa-0000]
label = CPU
visible = true
hidden_sensoers = temp3

[drivetemp-scsi-0-0]
label = Seagate ST2000DM008
; optional override if auto-detection from /sys/class/hwmon does not match
; device = /dev/sda
```

- `refresh`: UI & sensor polling interval in milliseconds (default `2000`)
- `drive_refresh`: Polling interval for SATA `drivetemp-*` drives (temperature + power state) in milliseconds (default `15000`, set `0` to match `refresh`; pressing `r` always refreshes drives immediately)
- `label`: Custom chip label
- `visible`: Show/hide chip
- `hidden_sensoers`: Comma-separated list of sensor IDs to hide
- `device`: Optional block device path (e.g. `/dev/sda`) for ATA power-state detection

### Drive Power State (Linux)

On Linux, `sensors-monitor` queries SATA drive power states (`● ACT`, `◐ IDL`, `○ STB`) directly via `SG_IO` / `HDIO_DRIVE_CMD` (`CHECK POWER MODE`, `0xE5`) without waking sleeping drives. To allow querying without running as `root`, grant `CAP_SYS_RAWIO` and `CAP_DAC_READ_SEARCH` to the binary:

```sh
sudo setcap cap_sys_rawio,cap_dac_read_search+ep target/release/sensors-monitor
```
