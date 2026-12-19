use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::Command;
use vc_core::models::PowerKey;
use vc_core::{BatteryProvider, BatteryTelemetry, DisplayManager, EcBackend, HardwareInfo, PowerManager, VcError};

const EC_SYS_PATH: &str = "/sys/kernel/debug/ec/ec0/io";

pub struct EcSysBackend {
    connected: bool,
    info: HardwareInfo,
}

impl EcSysBackend {
    pub fn new() -> Self {
        let board_model = fs::read_to_string("/sys/class/dmi/id/board_name")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "Unknown".into());
        let bios_version = fs::read_to_string("/sys/class/dmi/id/bios_version")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "Unknown".into());

        Self {
            connected: false,
            info: HardwareInfo {
                board_model,
                bios_version,
                platform: "linux".into(),
            },
        }
    }
}

impl Default for EcSysBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl EcBackend for EcSysBackend {
    fn connect(&mut self) -> Result<(), VcError> {
        crate::ensure_supported_board(&self.info.board_model)?;
        if !Path::new(EC_SYS_PATH).exists() {
            let _ = Command::new("modprobe")
                .args(["ec_sys", "write_support=1"])
                .status();
        }
        if !Path::new(EC_SYS_PATH).exists() {
            return Err(VcError::Io(
                "ec_sys bulunamadı (sudo modprobe ec_sys write_support=1 gerekli).".into(),
            ));
        }
        match OpenOptions::new().read(true).open(EC_SYS_PATH) {
            Ok(_) => {
                self.connected = true;
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err(
                VcError::PermissionDenied("EC erişimi için root/polkit yetkisi gerekiyor.".into()),
            ),
            Err(e) => Err(VcError::Io(e.to_string())),
        }
    }

    fn is_connected(&self) -> bool {
        self.connected
    }

    fn hardware_info(&self) -> HardwareInfo {
        self.info.clone()
    }

    fn read_byte(&mut self, addr: u8) -> Result<u8, VcError> {
        crate::ensure_supported_board(&self.info.board_model)?;
        let mut f = OpenOptions::new()
            .read(true)
            .open(EC_SYS_PATH)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    VcError::PermissionDenied("EC okumak için root yetkisi gerekiyor.".into())
                } else {
                    VcError::Io(e.to_string())
                }
            })?;
        f.seek(SeekFrom::Start(addr as u64))
            .map_err(|e| VcError::Io(e.to_string()))?;
        let mut buf = [0u8; 1];
        f.read_exact(&mut buf)
            .map_err(|e| VcError::Io(e.to_string()))?;
        Ok(buf[0])
    }

    fn write_byte(&mut self, addr: u8, value: u8) -> Result<(), VcError> {
        crate::ensure_supported_board(&self.info.board_model)?;
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(EC_SYS_PATH)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    VcError::PermissionDenied("EC yazmak için root yetkisi gerekiyor.".into())
                } else {
                    VcError::Io(e.to_string())
                }
            })?;
        f.seek(SeekFrom::Start(addr as u64))
            .map_err(|e| VcError::Io(e.to_string()))?;
        f.write_all(&[value])
            .map_err(|e| VcError::Io(e.to_string()))?;
        f.flush().map_err(|e| VcError::Io(e.to_string()))
    }
}

pub struct SysfsBatteryProvider;

impl SysfsBatteryProvider {
    fn find_battery_dir() -> Option<std::path::PathBuf> {
        let entries = fs::read_dir("/sys/class/power_supply").ok()?;
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("BAT") {
                return Some(entry.path());
            }
        }
        None
    }

    fn read_u32(path: &Path) -> u32 {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0)
    }
}

impl BatteryProvider for SysfsBatteryProvider {
    fn read_battery(&mut self) -> BatteryTelemetry {
        let Some(bat_dir) = Self::find_battery_dir() else {
            return BatteryTelemetry::default();
        };

        let percent = Self::read_u32(&bat_dir.join("capacity")).min(100) as u8;
        let status = fs::read_to_string(bat_dir.join("status"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();

        let charging = status == "charging";
        let discharging = status == "discharging";
        let power_online = fs::read_to_string("/sys/class/power_supply/AC/online")
            .or_else(|_| fs::read_to_string("/sys/class/power_supply/ADP1/online"))
            .map(|s| s.trim() == "1")
            .unwrap_or(!discharging);

        let energy_now = Self::read_u32(&bat_dir.join("energy_now")); // uWh
        let energy_full = Self::read_u32(&bat_dir.join("energy_full")); // uWh
        let power_now = Self::read_u32(&bat_dir.join("power_now")); // uW
        let voltage_now = Self::read_u32(&bat_dir.join("voltage_now")); // uV

        BatteryTelemetry {
            available: true,
            percent,
            power_online,
            charging,
            discharging,
            charge_rate_mw: if charging { power_now / 1000 } else { 0 },
            discharge_rate_mw: if discharging { power_now / 1000 } else { 0 },
            remaining_mwh: energy_now / 1000,
            full_capacity_mwh: energy_full / 1000,
            voltage_mv: voltage_now / 1000,
            state: Default::default(),
        }
    }
}

pub struct LinuxPowerManager;

impl PowerManager for LinuxPowerManager {
    fn set_power_profile(&mut self, key: PowerKey) -> Result<String, VcError> {
        let target = match key {
            PowerKey::PowerSaver => "power-saver",
            PowerKey::Balanced => "balanced",
            PowerKey::Performance => "performance",
        };
        let status = Command::new("powerprofilesctl")
            .args(["set", target])
            .status()
            .map_err(|e| VcError::Unsupported(format!("powerprofilesctl çalıştırılamadı: {e}")))?;
        if status.success() {
            Ok(target.into())
        } else {
            Err(VcError::Unsupported(format!(
                "powerprofilesctl '{target}' başarısız."
            )))
        }
    }
}

pub struct LinuxDisplayManager {
    baseline: u32,
}

impl LinuxDisplayManager {
    pub fn new() -> Self {
        Self { baseline: 0 }
    }

    fn primary_output() -> Option<String> {
        let out = Command::new("xrandr").output().ok()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            if line.contains(" connected primary") || line.contains(" connected") {
                return line.split_whitespace().next().map(|s| s.to_string());
            }
        }
        None
    }
}

impl Default for LinuxDisplayManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayManager for LinuxDisplayManager {
    fn current_hz(&self) -> u32 {
        0
    }

    fn baseline_hz(&self) -> u32 {
        self.baseline
    }

    fn set_hz(&mut self, hz: u32) -> Result<(), VcError> {
        let Some(output) = Self::primary_output() else {
            return Err(VcError::Unsupported("xrandr ekran çıkışı bulunamadı.".into()));
        };
        let status = Command::new("xrandr")
            .args(["--output", &output, "--rate", &hz.to_string()])
            .status()
            .map_err(|e| VcError::Io(e.to_string()))?;
        if status.success() {
            Ok(())
        } else {
            Err(VcError::Io(format!("xrandr --rate {hz} başarısız.")))
        }
    }

    fn restore_baseline(&mut self) -> Result<Option<u32>, VcError> {
        let Some(output) = Self::primary_output() else {
            return Ok(None);
        };
        let _ = Command::new("xrandr")
            .args(["--output", &output, "--auto"])
            .status();
        Ok(None)
    }
}

/// Read-only access to MSI's UEFI variable `MsiDCVarData` via Linux efivarfs.
pub fn read_uefi_gpu_var() -> Result<(Vec<u8>, u32), VcError> {
    crate::ensure_supported_board(&EcSysBackend::new().info.board_model)?;
    let path = "/sys/firmware/efi/efivars/MsiDCVarData-dd96baaf-145e-4f56-b1cf-193256298e99";
    let raw = fs::read(path).map_err(|e| VcError::Io(format!("{path} okunamadı: {e}")))?;
    if raw.len() < 4 {
        return Err(VcError::Io("MsiDCVarData boyutu geçersiz.".into()));
    }
    let attrs = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    Ok((raw[4..].to_vec(), attrs))
}

/// Safely updates bits 1:0 of offset 5 in `MsiDCVarData` via Linux efivarfs.
pub fn write_uefi_gpu_var(mode: vc_core::GpuMode) -> Result<u8, VcError> {
    crate::ensure_supported_board(&EcSysBackend::new().info.board_model)?;
    use vc_core::apply_gpu_mode_byte;
    let path = "/sys/firmware/efi/efivars/MsiDCVarData-dd96baaf-145e-4f56-b1cf-193256298e99";
    let (mut buf, attrs) = read_uefi_gpu_var()?;
    if buf.len() < 6 {
        return Err(VcError::Io("MsiDCVarData beklenenden kısa (<6 byte).".into()));
    }
    let expected = apply_gpu_mode_byte(&mut buf, mode)
        .ok_or_else(|| VcError::Io("Offset 5 güncellenemedi.".into()))?;

    let mut out = Vec::with_capacity(4 + buf.len());
    out.extend_from_slice(&attrs.to_le_bytes());
    out.extend_from_slice(&buf);
    fs::write(path, &out).map_err(|e| {
        VcError::PermissionDenied(format!(
            "{path} yazılamadı ({e}). Root veya chattr -i gerekebilir."
        ))
    })?;

    let (verify_buf, _) = read_uefi_gpu_var()?;
    let actual = verify_buf.get(5).copied().unwrap_or(expected);
    Ok(actual)
}

pub fn get_gpu_status() -> vc_core::GpuStatus {
    match read_uefi_gpu_var() {
        Ok((buf, _)) if buf.len() >= 6 => {
            let b5 = buf[5];
            vc_core::GpuStatus {
                supported: true,
                mode: vc_core::GpuMode::from_bits(b5),
                raw_byte5: b5,
                error: None,
            }
        }
        Ok(_) => vc_core::GpuStatus {
            supported: false,
            mode: None,
            raw_byte5: 0,
            error: Some("MsiDCVarData boyutu beklenenden kısa.".into()),
        },
        Err(e) => vc_core::GpuStatus {
            supported: false,
            mode: None,
            raw_byte5: 0,
            error: Some(e.to_string()),
        },
    }
}
