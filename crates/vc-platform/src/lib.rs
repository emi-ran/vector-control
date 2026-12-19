use vc_core::{BatteryProvider, DisplayManager, EcBackend, PowerManager, VectorController};

pub(crate) fn ensure_supported_board(board: &str) -> Result<(), vc_core::VcError> {
    if board.trim().eq_ignore_ascii_case("MS-15M1") {
        Ok(())
    } else {
        Err(vc_core::VcError::Unsupported(format!("Bu cihaz desteklenmiyor veya modeli belirlenemedi ({board}). Yalnızca MS-15M1 desteklenir; donanım işlemi engellendi.")))
    }
}

#[cfg(test)]
mod compatibility_tests {
    #[test]
    fn only_the_known_board_is_allowed() {
        assert!(super::ensure_supported_board("MS-15M1").is_ok());
        assert!(super::ensure_supported_board(" ms-15m1 ").is_ok());
        for board in ["", "Unknown", "MS-15M2", "MS-15M1X"] {
            assert!(super::ensure_supported_board(board).is_err(), "{board}");
        }
    }
}

#[cfg(windows)]
pub mod windows;
#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(windows)]
pub type DefaultController = VectorController<
    windows::WmiEcBackend,
    windows::WmiBatteryProvider,
    windows::WindowsPowerManager,
    windows::WindowsDisplayManager,
>;

#[cfg(target_os = "linux")]
pub type DefaultController = VectorController<
    linux::EcSysBackend,
    linux::SysfsBatteryProvider,
    linux::LinuxPowerManager,
    linux::LinuxDisplayManager,
>;

#[cfg(windows)]
pub fn create_default_controller() -> DefaultController {
    VectorController::new(
        windows::WmiEcBackend::new(),
        windows::WmiBatteryProvider::new(),
        windows::WindowsPowerManager,
        windows::WindowsDisplayManager::new(),
    )
}

#[cfg(target_os = "linux")]
pub fn create_default_controller() -> DefaultController {
    VectorController::new(
        linux::EcSysBackend::new(),
        linux::SysfsBatteryProvider,
        linux::LinuxPowerManager,
        linux::LinuxDisplayManager::new(),
    )
}

#[cfg(windows)]
pub fn read_uefi_gpu_var() -> Result<(Vec<u8>, u32), vc_core::VcError> {
    windows::read_uefi_gpu_var()
}

#[cfg(target_os = "linux")]
pub fn read_uefi_gpu_var() -> Result<(Vec<u8>, u32), vc_core::VcError> {
    linux::read_uefi_gpu_var()
}

#[cfg(windows)]
pub fn get_gpu_status() -> vc_core::GpuStatus {
    windows::get_gpu_status()
}

#[cfg(target_os = "linux")]
pub fn get_gpu_status() -> vc_core::GpuStatus {
    linux::get_gpu_status()
}

#[cfg(windows)]
pub fn set_gpu_mode(mode: vc_core::GpuMode) -> Result<u8, vc_core::VcError> {
    windows::write_uefi_gpu_var(mode)
}

#[cfg(target_os = "linux")]
pub fn set_gpu_mode(mode: vc_core::GpuMode) -> Result<u8, vc_core::VcError> {
    linux::write_uefi_gpu_var(mode)
}

pub fn backend_ready<E, B, P, D>(_: &VectorController<E, B, P, D>) -> bool
where
    E: EcBackend,
    B: BatteryProvider,
    P: PowerManager,
    D: DisplayManager,
{
    true
}
