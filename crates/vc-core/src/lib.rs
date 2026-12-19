pub mod controller;
pub mod models;
pub mod registers;
pub mod traits;

pub use controller::VectorController;
pub use models::{
    apply_gpu_mode_byte, ApplyResult, BatteryState, BatteryTelemetry, GpuMode, GpuStatus,
    HardwareInfo, Profile, ProfileSpec, Telemetry,
};
pub use registers::*;
pub use traits::{BatteryProvider, DisplayManager, EcBackend, PowerManager, VcError};
