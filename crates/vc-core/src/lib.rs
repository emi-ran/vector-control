pub mod controller;
pub mod models;
pub mod registers;
pub mod traits;

pub use controller::VectorController;
pub use models::{
    ApplyResult, BatteryState, BatteryTelemetry, HardwareInfo, Profile, ProfileSpec, Telemetry,
};
pub use registers::*;
pub use traits::{BatteryProvider, DisplayManager, EcBackend, PowerManager, VcError};
