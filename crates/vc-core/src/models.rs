use crate::registers::{FAN_AUTO, SHIFT_BALANCED, SHIFT_EXTREME, SHIFT_SILENT, SHIFT_SUPER_BATTERY};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Profile {
    Silent,
    Balanced,
    Extreme,
    SuperBattery,
}

impl Profile {
    pub const ALL: [Profile; 4] = [
        Profile::Silent,
        Profile::Balanced,
        Profile::Extreme,
        Profile::SuperBattery,
    ];

    pub fn spec(self) -> ProfileSpec {
        match self {
            Profile::Silent => ProfileSpec {
                profile: self,
                id: "silent",
                title: "ECO-Silent",
                description: "Kısıtlı güç limiti, otomatik fan eğrisi ve tasarruf planı.",
                shift_value: SHIFT_SILENT,
                fan_value: FAN_AUTO,
                power_key: PowerKey::PowerSaver,
                target_refresh_hz: None,
                restore_refresh_hz: true,
            },
            Profile::Balanced => ProfileSpec {
                profile: self,
                id: "balanced",
                title: "Balanced",
                description: "Günlük denge modu. Otomatik termal eğriler ve dinamik frekans ölçekleme.",
                shift_value: SHIFT_BALANCED,
                fan_value: FAN_AUTO,
                power_key: PowerKey::Balanced,
                target_refresh_hz: None,
                restore_refresh_hz: true,
            },
            Profile::Extreme => ProfileSpec {
                profile: self,
                id: "extreme",
                title: "Extreme Performance",
                description: "Maksimum güç bütçesi (PL1/PL2). Oyun, render ve derleme için tam güç.",
                shift_value: SHIFT_EXTREME,
                fan_value: FAN_AUTO,
                power_key: PowerKey::Performance,
                target_refresh_hz: None,
                restore_refresh_hz: true,
            },
            Profile::SuperBattery => ProfileSpec {
                profile: self,
                id: "super-battery",
                title: "Super Battery",
                description: "Maksimum pil süresi. Ekran 60 Hz'e indirilir, agresif tasarruf uygulanır.",
                shift_value: SHIFT_SUPER_BATTERY,
                fan_value: FAN_AUTO,
                power_key: PowerKey::PowerSaver,
                target_refresh_hz: Some(60),
                restore_refresh_hz: false,
            },
        }
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.spec().title)
    }
}

impl FromStr for Profile {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "silent" | "eco" | "eco-silent" => Ok(Profile::Silent),
            "balanced" | "balance" => Ok(Profile::Balanced),
            "extreme" | "perf" | "performance" => Ok(Profile::Extreme),
            "battery" | "superbattery" | "super-battery" => Ok(Profile::SuperBattery),
            other => Err(format!("Bilinmeyen profil: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PowerKey {
    PowerSaver,
    Balanced,
    Performance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSpec {
    pub profile: Profile,
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub shift_value: u8,
    pub fan_value: u8,
    pub power_key: PowerKey,
    pub target_refresh_hz: Option<u32>,
    pub restore_refresh_hz: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HardwareInfo {
    pub board_model: String,
    pub bios_version: String,
    pub platform: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum BatteryState {
    Charging,
    AtThreshold,
    Full,
    Discharging,
    #[default]
    IdleOnAc,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BatteryTelemetry {
    pub available: bool,
    pub percent: u8,
    pub power_online: bool,
    pub charging: bool,
    pub discharging: bool,
    pub charge_rate_mw: u32,
    pub discharge_rate_mw: u32,
    pub remaining_mwh: u32,
    pub full_capacity_mwh: u32,
    pub voltage_mv: u32,
    pub state: BatteryState,
}

impl BatteryTelemetry {
    pub fn classify(&mut self, limit_percent: u8) {
        if self.full_capacity_mwh > 0 && self.remaining_mwh > 0 {
            let pct = ((self.remaining_mwh as f64 / self.full_capacity_mwh as f64) * 100.0)
                .round()
                .clamp(0.0, 100.0);
            self.percent = pct as u8;
        }

        self.state = if self.charging {
            BatteryState::Charging
        } else if self.power_online
            && !self.discharging
            && limit_percent < 100
            && self.percent + 5 >= limit_percent
        {
            BatteryState::AtThreshold
        } else if self.power_online && !self.discharging && self.percent >= 98 {
            BatteryState::Full
        } else if self.discharging || !self.power_online {
            BatteryState::Discharging
        } else {
            BatteryState::IdleOnAc
        };
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Telemetry {
    pub hardware: HardwareInfo,
    pub active_profile: Option<Profile>,
    pub shift_raw: u8,
    pub fan_raw: u8,
    pub battery_limit_raw: u8,
    pub battery_limit: u8,
    pub cooler_boost_raw: u8,
    pub cooler_boost: bool,
    pub cpu_temp: u8,
    pub gpu_temp: u8,
    pub cpu_rpm: u32,
    pub gpu_rpm: u32,
    pub refresh_hz: u32,
    pub battery: BatteryTelemetry,
    pub connected: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResult {
    pub success: bool,
    pub profile: Profile,
    pub actions: Vec<String>,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

/// MSI UEFI NVRAM (`MsiDCVarData`, offset 5, bits 1:0) GPU MUX mode.
/// Verified live on MS-15M1 (E15M1IMS.912): `1` = Discrete (`buf[5] = 0x35`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GpuMode {
    MsHybrid,
    Discrete,
    Integrated,
}

impl GpuMode {
    pub fn to_bits(self) -> u8 {
        match self {
            GpuMode::MsHybrid => 0,
            GpuMode::Discrete => 1,
            GpuMode::Integrated => 2,
        }
    }

    pub fn from_bits(bits: u8) -> Option<Self> {
        match bits & 0x03 {
            0 => Some(GpuMode::MsHybrid),
            1 => Some(GpuMode::Discrete),
            2 => Some(GpuMode::Integrated),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GpuMode::MsHybrid => "MSHybrid",
            GpuMode::Discrete => "Discrete",
            GpuMode::Integrated => "Integrated",
        }
    }
}

impl fmt::Display for GpuMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for GpuMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mshybrid" | "hybrid" | "ms-hybrid" => Ok(GpuMode::MsHybrid),
            "discrete" | "dgpu" | "nvidia" => Ok(GpuMode::Discrete),
            "integrated" | "igpu" | "uma" => Ok(GpuMode::Integrated),
            other => Err(format!("Bilinmeyen GPU modu: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GpuStatus {
    pub supported: bool,
    pub mode: Option<GpuMode>,
    pub raw_byte5: u8,
    pub error: Option<String>,
}

/// Safely updates only bits 1:0 of byte offset 5 in `MsiDCVarData`.
pub fn apply_gpu_mode_byte(buf: &mut [u8], mode: GpuMode) -> Option<u8> {
    let b = buf.get_mut(5)?;
    *b = (*b & 0xFC) | mode.to_bits();
    Some(*b)
}
