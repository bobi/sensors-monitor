/// Queries ATA drive power state (`active/idle`, `idle`, `standby`)
/// directly via Linux `SG_IO` (ATA PASS-THROUGH 16, command `0xE5` CHECK POWER MODE)
/// with fallback to `HDIO_DRIVE_CMD`, without spawning external commands and without
/// spinning up standby drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum DrivePowerState {
    Active,
    Idle,
    Standby,
}

impl DrivePowerState {
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Active => "● ACT",
            Self::Idle => "◐ IDL",
            Self::Standby => "○ STB",
        }
    }
}

/// Decodes the ATA `CHECK POWER MODE` (`0xE5`) Sector Count return byte.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn decode_ata_power_mode(sector_count: u8) -> Option<DrivePowerState> {
    match sector_count {
        0x00 | 0x40 | 0x41 => Some(DrivePowerState::Standby),
        0x80..=0x83 => Some(DrivePowerState::Idle),
        0xFF => Some(DrivePowerState::Active),
        _ => None,
    }
}

/// Extracts the ATA Sector Count (7:0) byte from a SCSI Descriptor Format sense buffer
/// returned by SAT `ATA PASS-THROUGH (16)` (`0x85`) with `CK_COND=1`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_ata_sense_sector_count(sense: &[u8]) -> Option<u8> {
    if sense.len() < 8 {
        return None;
    }
    // Descriptor format sense data uses response codes 0x72 (current) or 0x73 (deferred).
    if sense[0] != 0x72 && sense[0] != 0x73 {
        return None;
    }
    let additional_len = usize::from(sense[7]);
    let end = (8 + additional_len).min(sense.len());
    let mut pos = 8;

    while pos + 2 <= end {
        let desc_code = sense[pos];
        let desc_len = usize::from(sense[pos + 1]);
        let next = pos + 2 + desc_len;
        if next > end {
            break;
        }
        // Descriptor code 0x09 = ATA Status Return Descriptor (12 additional bytes).
        // Byte 5 of the descriptor is Sector Count (7:0).
        if desc_code == 0x09 && desc_len >= 12 {
            return Some(sense[pos + 5]);
        }
        pos = next;
    }
    None
}

/// Converts a Linux SCSI device directory name (`H:C:I:L`, e.g. `"0:0:0:0"`)
/// into the matching `libsensors` chip id (e.g. `"drivetemp-scsi-0-0"`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn scsi_chip_id_from_sysfs_name(dev_name: &str) -> Option<String> {
    let mut parts = dev_name.split(':');
    let host: u32 = parts.next()?.parse().ok()?;
    let channel: u32 = parts.next()?.parse().ok()?;
    let id: u32 = parts.next()?.parse().ok()?;
    let lun: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let addr = ((channel & 0x0f) << 8) | ((id & 0x0f) << 4) | (lun & 0x0f);
    Some(format!("drivetemp-scsi-{host}-{addr:x}"))
}

/// Caches resolved block device paths (`/dev/sdX`) per `drivetemp` chip so sysfs
/// (`/sys/class/hwmon`) is not rescanned on every refresh tick.
#[derive(Debug, Default)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct DriveStateCache {
    #[cfg(target_os = "linux")]
    devices: std::collections::HashMap<String, Option<std::path::PathBuf>>,
}

impl DriveStateCache {
    #[cfg(target_os = "linux")]
    pub fn query(
        &mut self,
        chip_id: &str,
        configured_device: Option<&str>,
    ) -> Option<DrivePowerState> {
        if !chip_id.starts_with("drivetemp-") && configured_device.is_none() {
            return None;
        }
        let dev_path = self
            .devices
            .entry(chip_id.to_string())
            .or_insert_with(|| linux::resolve_device_path(chip_id, configured_device));
        linux::check_power_mode(dev_path.as_deref()?)
    }

    #[cfg(not(target_os = "linux"))]
    #[allow(dead_code)]
    pub fn query(
        &mut self,
        _chip_id: &str,
        _configured_device: Option<&str>,
    ) -> Option<DrivePowerState> {
        None
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{DrivePowerState, decode_ata_power_mode, parse_ata_sense_sector_count, scsi_chip_id_from_sysfs_name};
    use std::fs::{self, OpenOptions};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};

    const SG_IO: libc::Ioctl = 0x2285;
    const SG_DXFER_NONE: libc::c_int = -1;
    const SAT_ATA_PASS_THROUGH_16: u8 = 0x85;
    const ATA_CHECK_POWER_MODE: u8 = 0xE5;
    const HDIO_DRIVE_CMD: libc::Ioctl = 0x031F;

    #[repr(C)]
    struct SgIoHdr {
        interface_id: libc::c_int,
        dxfer_direction: libc::c_int,
        cmd_len: u8,
        mx_sb_len: u8,
        iovec_count: u16,
        dxfer_len: u32,
        dxferp: *mut libc::c_void,
        cmdp: *const u8,
        sbp: *mut u8,
        timeout: u32,
        flags: u32,
        pack_id: i32,
        usr_ptr: *mut libc::c_void,
        status: u8,
        masked_status: u8,
        msg_status: u8,
        sb_len_wr: u8,
        host_status: u16,
        driver_status: u16,
        resid: i32,
        duration: u32,
        info: u32,
    }

    pub(super) fn resolve_device_path(
        chip_id: &str,
        configured_device: Option<&str>,
    ) -> Option<PathBuf> {
        if let Some(dev) = configured_device.filter(|s| !s.trim().is_empty()) {
            let trimmed = dev.trim();
            return Some(if trimmed.starts_with('/') {
                PathBuf::from(trimmed)
            } else {
                Path::new("/dev").join(trimmed)
            });
        }
        find_block_device_for_chip(chip_id)
    }

    fn find_block_device_for_chip(chip_id: &str) -> Option<PathBuf> {
        let entries = fs::read_dir("/sys/class/hwmon").ok()?;
        for entry in entries.flatten() {
            let hwmon_path = entry.path();
            let Ok(name) = fs::read_to_string(hwmon_path.join("name")) else {
                continue;
            };
            if name.trim() != "drivetemp" {
                continue;
            }
            let Ok(device_link) = fs::read_link(hwmon_path.join("device")) else {
                continue;
            };
            let Some(dev_basename) = device_link.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if scsi_chip_id_from_sysfs_name(dev_basename).as_deref() != Some(chip_id) {
                continue;
            }
            let block_dir = hwmon_path.join("device").join("block");
            let Ok(mut block_entries) = fs::read_dir(block_dir) else {
                continue;
            };
            if let Some(Ok(block_entry)) = block_entries.next() {
                return Some(Path::new("/dev").join(block_entry.file_name()));
            }
        }
        None
    }

    pub(super) fn check_power_mode(dev_path: &Path) -> Option<DrivePowerState> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(dev_path)
            .ok()?;
        let fd = file.as_raw_fd();

        query_via_sg_io(fd)
            .or_else(|| query_via_hdio(fd))
            .and_then(decode_ata_power_mode)
    }

    fn query_via_sg_io(fd: libc::c_int) -> Option<u8> {
        let mut cdb = [0u8; 16];
        cdb[0] = SAT_ATA_PASS_THROUGH_16;
        cdb[1] = 3 << 1; // Non-data protocol, 28-bit (EXTEND=0)
        cdb[2] = 0x20; // CK_COND=1 so SAT populates the ATA Status Return descriptor
        cdb[14] = ATA_CHECK_POWER_MODE;

        let mut sense = [0u8; 32];
        let mut hdr = SgIoHdr {
            interface_id: i32::from(b'S'),
            dxfer_direction: SG_DXFER_NONE,
            cmd_len: cdb.len() as u8,
            mx_sb_len: sense.len() as u8,
            iovec_count: 0,
            dxfer_len: 0,
            dxferp: std::ptr::null_mut(),
            cmdp: cdb.as_ptr(),
            sbp: sense.as_mut_ptr(),
            timeout: 2000,
            flags: 0,
            pack_id: 0,
            usr_ptr: std::ptr::null_mut(),
            status: 0,
            masked_status: 0,
            msg_status: 0,
            sb_len_wr: 0,
            host_status: 0,
            driver_status: 0,
            resid: 0,
            duration: 0,
            info: 0,
        };

        // SAFETY: `hdr` points to valid stack-allocated `cdb` and `sense` buffers for the duration of the ioctl.
        let rc = unsafe { libc::ioctl(fd, SG_IO, &mut hdr) };
        if rc < 0 || hdr.host_status != 0 {
            return None;
        }
        let sense_len = usize::from(hdr.sb_len_wr).min(sense.len());
        parse_ata_sense_sector_count(&sense[..sense_len])
    }

    fn query_via_hdio(fd: libc::c_int) -> Option<u8> {
        let mut args = [ATA_CHECK_POWER_MODE, 0u8, 0u8, 0u8];
        // SAFETY: `args` is a valid 4-byte buffer expected by `HDIO_DRIVE_CMD` with no data transfer.
        let rc = unsafe { libc::ioctl(fd, HDIO_DRIVE_CMD, args.as_mut_ptr()) };
        if rc < 0 {
            return None;
        }
        Some(args[2])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_ata_power_modes() {
        assert_eq!(decode_ata_power_mode(0x00), Some(DrivePowerState::Standby));
        assert_eq!(decode_ata_power_mode(0x40), Some(DrivePowerState::Standby));
        assert_eq!(decode_ata_power_mode(0x41), Some(DrivePowerState::Standby));
        assert_eq!(decode_ata_power_mode(0x80), Some(DrivePowerState::Idle));
        assert_eq!(decode_ata_power_mode(0x83), Some(DrivePowerState::Idle));
        assert_eq!(decode_ata_power_mode(0xFF), Some(DrivePowerState::Active));
        assert_eq!(decode_ata_power_mode(0x12), None);
    }

    #[test]
    fn parses_sat_descriptor_sense_sector_count() {
        // Descriptor format sense (0x72) with ATA Status Return Descriptor (0x09, len 0x0C)
        let mut sense = [0u8; 22];
        sense[0] = 0x72;
        sense[7] = 14; // additional sense length
        sense[8] = 0x09; // ATA Status Return descriptor
        sense[9] = 0x0C; // descriptor length = 12
        sense[13] = 0xFF; // byte 5 of descriptor = Sector Count (7:0)
        assert_eq!(parse_ata_sense_sector_count(&sense), Some(0xFF));

        // Standby return
        sense[13] = 0x00;
        assert_eq!(parse_ata_sense_sector_count(&sense), Some(0x00));

        // Non-descriptor sense returns None
        sense[0] = 0x70;
        assert_eq!(parse_ata_sense_sector_count(&sense), None);
    }

    #[test]
    fn converts_scsi_sysfs_name_to_libsensors_chip_id() {
        assert_eq!(
            scsi_chip_id_from_sysfs_name("0:0:0:0").as_deref(),
            Some("drivetemp-scsi-0-0")
        );
        assert_eq!(
            scsi_chip_id_from_sysfs_name("1:0:0:0").as_deref(),
            Some("drivetemp-scsi-1-0")
        );
        assert_eq!(
            scsi_chip_id_from_sysfs_name("2:0:1:0").as_deref(),
            Some("drivetemp-scsi-2-10")
        );
        assert_eq!(
            scsi_chip_id_from_sysfs_name("0:1:2:3").as_deref(),
            Some("drivetemp-scsi-0-123")
        );
        assert_eq!(scsi_chip_id_from_sysfs_name("invalid"), None);
        assert_eq!(scsi_chip_id_from_sysfs_name("0:0:0"), None);
        assert_eq!(scsi_chip_id_from_sysfs_name("0:0:0:0:1"), None);
    }

    #[test]
    fn parses_ata_descriptor_after_preceding_descriptor_and_handles_truncation() {
        // Deferred sense (0x73) with a 4-byte dummy descriptor (0x01, len 2) followed by 0x09 (len 12)
        let mut sense = [0u8; 26];
        sense[0] = 0x73;
        sense[7] = 18;
        sense[8] = 0x01; // dummy descriptor
        sense[9] = 0x02;
        sense[12] = 0x09; // ATA Status Return descriptor
        sense[13] = 0x0C;
        sense[17] = 0x80; // byte 5 of descriptor = Idle
        assert_eq!(parse_ata_sense_sector_count(&sense), Some(0x80));

        // Truncated buffer returns None safely
        assert_eq!(parse_ata_sense_sector_count(&sense[..16]), None);
        assert_eq!(parse_ata_sense_sector_count(&[0x72, 0x00]), None);
    }

    #[test]
    fn power_state_badges_are_distinct() {
        assert_eq!(DrivePowerState::Active.badge(), "● ACT");
        assert_eq!(DrivePowerState::Idle.badge(), "◐ IDL");
        assert_eq!(DrivePowerState::Standby.badge(), "○ STB");
    }
}
