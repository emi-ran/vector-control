use vc_core::{BatteryProvider, DisplayManager, EcBackend, PowerManager, VectorController};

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

pub fn backend_ready<E, B, P, D>(_: &VectorController<E, B, P, D>) -> bool
where
    E: EcBackend,
    B: BatteryProvider,
    P: PowerManager,
    D: DisplayManager,
{
    true
}
