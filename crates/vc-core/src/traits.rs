use crate::models::{BatteryTelemetry, HardwareInfo, PowerKey};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VcError {
    #[error("Donanım erişimi başarısız: {0}")]
    Io(String),
    #[error("Yönetici/root yetkisi gerekiyor: {0}")]
    PermissionDenied(String),
    #[error("Geçersiz değer: {0}")]
    InvalidInput(String),
    #[error("Desteklenmiyor: {0}")]
    Unsupported(String),
}

pub trait EcBackend: Send + Sync {
    fn connect(&mut self) -> Result<(), VcError>;
    fn is_connected(&self) -> bool;
    fn hardware_info(&self) -> HardwareInfo;
    fn read_byte(&mut self, addr: u8) -> Result<u8, VcError>;
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<(), VcError>;
}

pub trait BatteryProvider: Send + Sync {
    fn read_battery(&mut self) -> BatteryTelemetry;
}

pub trait PowerManager: Send + Sync {
    fn set_power_profile(&mut self, key: PowerKey) -> Result<String, VcError>;
}

pub trait DisplayManager: Send + Sync {
    fn current_hz(&self) -> u32;
    fn baseline_hz(&self) -> u32;
    fn set_hz(&mut self, hz: u32) -> Result<(), VcError>;
    fn restore_baseline(&mut self) -> Result<Option<u32>, VcError>;
}
