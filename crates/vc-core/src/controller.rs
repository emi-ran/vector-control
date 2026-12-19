use crate::models::{ApplyResult, HardwareInfo, PowerKey, Profile, Telemetry};
use crate::registers::{
    limit_percent_to_raw, parse_limit_raw, COOLER_BOOST_MASK, FAN_AUTO, FAN_SILENT,
    REG_BATTERY_LIMIT, REG_COOLER_BOOST, REG_CPU_RPM, REG_CPU_TEMP, REG_FAN_MODE, REG_GPU_RPM,
    REG_GPU_TEMP, REG_SCENARIO_MODE, REG_SHIFT_MODE, SHIFT_BALANCED, SHIFT_EXTREME, SHIFT_SILENT,
    SHIFT_SUPER_BATTERY,
};
use crate::traits::{BatteryProvider, DisplayManager, EcBackend, PowerManager, VcError};

pub struct VectorController<E, B, P, D> {
    ec: E,
    battery: B,
    power: P,
    display: D,
}

impl<E, B, P, D> VectorController<E, B, P, D>
where
    E: EcBackend,
    B: BatteryProvider,
    P: PowerManager,
    D: DisplayManager,
{
    pub fn new(ec: E, battery: B, power: P, display: D) -> Self {
        Self {
            ec,
            battery,
            power,
            display,
        }
    }

    pub fn connect(&mut self) -> Result<(), VcError> {
        self.ec.connect()
    }

    pub fn hardware_info(&self) -> HardwareInfo {
        self.ec.hardware_info()
    }

    fn ensure_connected(&mut self) -> Result<(), VcError> {
        if self.ec.is_connected() {
            Ok(())
        } else {
            self.ec.connect()
        }
    }

    pub fn read_ec(&mut self, addr: u8) -> Result<u8, VcError> {
        self.ensure_connected()?;
        self.ec.read_byte(addr)
    }

    pub fn write_ec(&mut self, addr: u8, val: u8) -> Result<(), VcError> {
        self.ensure_connected()?;
        self.ec.write_byte(addr, val)
    }

    pub fn detect_profile(shift: u8, fan: u8) -> Option<Profile> {
        match shift {
            SHIFT_EXTREME => Some(Profile::Extreme),
            SHIFT_SUPER_BATTERY => Some(Profile::SuperBattery),
            SHIFT_SILENT => Some(Profile::Silent),
            SHIFT_BALANCED if fan == FAN_AUTO || fan == FAN_SILENT => Some(Profile::Balanced),
            _ => None,
        }
    }

    pub fn active_profile(&mut self) -> Result<Option<Profile>, VcError> {
        self.ensure_connected()?;
        let shift = self.ec.read_byte(REG_SHIFT_MODE)?;
        let fan = self.ec.read_byte(REG_FAN_MODE)?;
        Ok(Self::detect_profile(shift, fan))
    }

    pub fn set_battery_limit(&mut self, percent: u8) -> Result<u8, VcError> {
        let target = limit_percent_to_raw(percent)
            .ok_or_else(|| VcError::InvalidInput("Pil limiti yalnızca 60, 80 veya 100 olabilir.".into()))?;
        self.ensure_connected()?;
        self.ec.write_byte(REG_BATTERY_LIMIT, target)?;
        let verified = self.ec.read_byte(REG_BATTERY_LIMIT).unwrap_or(target);
        Ok(verified)
    }

    pub fn set_cooler_boost(&mut self, enable: bool) -> Result<u8, VcError> {
        self.ensure_connected()?;
        let cur = self.ec.read_byte(REG_COOLER_BOOST)?;
        let target = if enable {
            cur | COOLER_BOOST_MASK
        } else {
            cur & !COOLER_BOOST_MASK
        };
        self.ec.write_byte(REG_COOLER_BOOST, target)?;
        let verified = self.ec.read_byte(REG_COOLER_BOOST).unwrap_or(target);
        Ok(verified)
    }

    pub fn apply_profile(&mut self, profile: Profile) -> ApplyResult {
        let spec = profile.spec();
        let mut actions = Vec::new();
        let mut warnings = Vec::new();

        if let Err(err) = self.ensure_connected() {
            return ApplyResult {
                success: false,
                profile,
                actions,
                warnings,
                error: Some(err.to_string()),
            };
        }

        // 1. Manuel senaryo modu (MSI AI devralınır)
        if let Err(e) = self.ec.write_byte(REG_SCENARIO_MODE, 0x00) {
            return ApplyResult {
                success: false,
                profile,
                actions,
                warnings,
                error: Some(e.to_string()),
            };
        }
        actions.push("Manuel Mod (0xD3=0x00)".into());

        // 2. Shift modu
        if let Err(e) = self.ec.write_byte(REG_SHIFT_MODE, spec.shift_value) {
            return ApplyResult {
                success: false,
                profile,
                actions,
                warnings,
                error: Some(e.to_string()),
            };
        }
        actions.push(format!("Shift 0x{:02X}", spec.shift_value));

        // 3. Fan modu
        if let Err(e) = self.ec.write_byte(REG_FAN_MODE, spec.fan_value) {
            return ApplyResult {
                success: false,
                profile,
                actions,
                warnings,
                error: Some(e.to_string()),
            };
        }
        actions.push(format!("Fan 0x{:02X}", spec.fan_value));

        // 4. İşletim sistemi güç planı (PowerSaver yoksa Balanced fallback)
        match self.power.set_power_profile(spec.power_key) {
            Ok(label) => actions.push(format!("Güç Planı: {label}")),
            Err(err) if spec.power_key == PowerKey::PowerSaver => {
                if let Ok(fallback) = self.power.set_power_profile(PowerKey::Balanced) {
                    actions.push(format!("Güç Planı: {fallback} (Power Saver yok)"));
                } else {
                    warnings.push(format!("Güç planı: {err}"));
                }
            }
            Err(err) => warnings.push(format!("Güç planı: {err}")),
        }

        // 5. Ekran yenileme hızı
        if let Some(hz) = spec.target_refresh_hz {
            match self.display.set_hz(hz) {
                Ok(()) => actions.push(format!("Ekran: {hz} Hz")),
                Err(e) => warnings.push(format!("Ekran: {e}")),
            }
        } else if spec.restore_refresh_hz {
            match self.display.restore_baseline() {
                Ok(Some(hz)) => actions.push(format!("Ekran: {hz} Hz (geri yüklendi)")),
                Ok(None) => {}
                Err(e) => warnings.push(format!("Ekran geri yükleme: {e}")),
            }
        }

        ApplyResult {
            success: true,
            profile,
            actions,
            warnings,
            error: None,
        }
    }

    pub fn telemetry(&mut self) -> Telemetry {
        let hardware = self.ec.hardware_info();
        let mut battery = self.battery.read_battery();
        let refresh_hz = self.display.current_hz();

        if let Err(err) = self.ensure_connected() {
            battery.classify(100);
            return Telemetry {
                hardware,
                refresh_hz,
                battery,
                connected: false,
                last_error: Some(err.to_string()),
                ..Default::default()
            };
        }

        let shift_raw = self.ec.read_byte(REG_SHIFT_MODE).unwrap_or(0);
        let fan_raw = self.ec.read_byte(REG_FAN_MODE).unwrap_or(0);
        let cpu_temp = self.ec.read_byte(REG_CPU_TEMP).unwrap_or(0);
        let gpu_temp = self.ec.read_byte(REG_GPU_TEMP).unwrap_or(0);
        let raw_cpu_rpm = self.ec.read_byte(REG_CPU_RPM).unwrap_or(0);
        let raw_gpu_rpm = self.ec.read_byte(REG_GPU_RPM).unwrap_or(0);
        let battery_limit_raw = self.ec.read_byte(REG_BATTERY_LIMIT).unwrap_or(0);
        let cooler_boost_raw = self.ec.read_byte(REG_COOLER_BOOST).unwrap_or(0);

        let battery_limit = if battery_limit_raw == 0 {
            100
        } else {
            parse_limit_raw(battery_limit_raw)
        };
        battery.classify(battery_limit);

        let cooler_boost = (cooler_boost_raw & COOLER_BOOST_MASK) != 0;
        let active_profile = Self::detect_profile(shift_raw, fan_raw);

        Telemetry {
            hardware,
            active_profile,
            shift_raw,
            fan_raw,
            battery_limit_raw,
            battery_limit,
            cooler_boost_raw,
            cooler_boost,
            cpu_temp,
            gpu_temp,
            cpu_rpm: if raw_cpu_rpm > 0 { raw_cpu_rpm as u32 * 45 } else { 0 },
            gpu_rpm: if raw_gpu_rpm > 0 { raw_gpu_rpm as u32 * 45 } else { 0 },
            refresh_hz,
            battery,
            connected: true,
            last_error: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BatteryState, BatteryTelemetry};
    use std::collections::HashMap;

    #[derive(Default)]
    struct MockEc {
        connected: bool,
        regs: HashMap<u8, u8>,
    }

    impl EcBackend for MockEc {
        fn connect(&mut self) -> Result<(), VcError> {
            self.connected = true;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn hardware_info(&self) -> HardwareInfo {
            HardwareInfo {
                board_model: "MS-15M1".into(),
                bios_version: "TEST".into(),
                platform: "mock".into(),
            }
        }
        fn read_byte(&mut self, addr: u8) -> Result<u8, VcError> {
            Ok(*self.regs.get(&addr).unwrap_or(&0))
        }
        fn write_byte(&mut self, addr: u8, value: u8) -> Result<(), VcError> {
            self.regs.insert(addr, value);
            Ok(())
        }
    }

    struct MockBat(BatteryTelemetry);
    impl BatteryProvider for MockBat {
        fn read_battery(&mut self) -> BatteryTelemetry {
            self.0.clone()
        }
    }

    struct MockPower {
        fail_saver: bool,
        last: Option<PowerKey>,
    }
    impl PowerManager for MockPower {
        fn set_power_profile(&mut self, key: PowerKey) -> Result<String, VcError> {
            if self.fail_saver && key == PowerKey::PowerSaver {
                return Err(VcError::Unsupported("Power Saver missing".into()));
            }
            self.last = Some(key);
            Ok(format!("{key:?}"))
        }
    }

    struct MockDisplay {
        baseline: u32,
        current: u32,
    }
    impl DisplayManager for MockDisplay {
        fn current_hz(&self) -> u32 {
            self.current
        }
        fn baseline_hz(&self) -> u32 {
            self.baseline
        }
        fn set_hz(&mut self, hz: u32) -> Result<(), VcError> {
            self.current = hz;
            Ok(())
        }
        fn restore_baseline(&mut self) -> Result<Option<u32>, VcError> {
            if self.current != self.baseline && self.baseline > 60 {
                self.current = self.baseline;
                return Ok(Some(self.baseline));
            }
            Ok(None)
        }
    }

    #[test]
    fn apply_super_battery_and_restore_hz() {
        let ec = MockEc { connected: true, ..Default::default() };
        let bat = MockBat(BatteryTelemetry::default());
        let power = MockPower { fail_saver: true, last: None };
        let display = MockDisplay { baseline: 240, current: 240 };

        let mut ctrl = VectorController::new(ec, bat, power, display);
        let r1 = ctrl.apply_profile(Profile::SuperBattery);
        assert!(r1.success);
        assert_eq!(ctrl.display.current_hz(), 60);
        assert_eq!(ctrl.power.last, Some(PowerKey::Balanced));
        assert_eq!(ctrl.ec.regs[&REG_SHIFT_MODE], SHIFT_SUPER_BATTERY);

        let r2 = ctrl.apply_profile(Profile::Balanced);
        assert!(r2.success);
        assert_eq!(ctrl.display.current_hz(), 240);
        assert_eq!(ctrl.ec.regs[&REG_SHIFT_MODE], SHIFT_BALANCED);
    }

    #[test]
    fn detect_profile_checks_fan_for_balanced() {
        assert_eq!(VectorController::<MockEc, MockBat, MockPower, MockDisplay>::detect_profile(SHIFT_BALANCED, FAN_AUTO), Some(Profile::Balanced));
        assert_eq!(VectorController::<MockEc, MockBat, MockPower, MockDisplay>::detect_profile(SHIFT_BALANCED, FAN_SILENT), Some(Profile::Balanced));
        assert_eq!(VectorController::<MockEc, MockBat, MockPower, MockDisplay>::detect_profile(SHIFT_BALANCED, 0x55), None);
        assert_eq!(VectorController::<MockEc, MockBat, MockPower, MockDisplay>::detect_profile(0x00, 0x00), None);
    }

    #[test]
    fn battery_limit_and_cooler_boost_verify_readback() {
        let ec = MockEc { connected: true, ..Default::default() };
        let bat = MockBat(BatteryTelemetry {
            available: true,
            power_online: true,
            charging: false,
            discharging: false,
            remaining_mwh: 38_254,
            full_capacity_mwh: 60_045,
            ..Default::default()
        });
        let power = MockPower { fail_saver: false, last: None };
        let display = MockDisplay { baseline: 240, current: 240 };

        let mut ctrl = VectorController::new(ec, bat, power, display);
        assert_eq!(ctrl.set_battery_limit(60).unwrap(), 0xBC);
        assert_eq!(ctrl.set_battery_limit(80).unwrap(), 0xD0);
        assert_eq!(ctrl.set_battery_limit(100).unwrap(), 0xE4);
        assert!(ctrl.set_battery_limit(75).is_err());

        // Preserve unrelated lower bits in 0x98 (read-modify-write on bit 7)
        ctrl.ec.regs.insert(REG_COOLER_BOOST, 0x02);
        assert_eq!(ctrl.set_cooler_boost(true).unwrap(), 0x82);
        assert_eq!(ctrl.set_cooler_boost(false).unwrap(), 0x02);

        ctrl.set_battery_limit(60).unwrap();
        let t = ctrl.telemetry();
        assert_eq!(t.battery.percent, 64);
        assert_eq!(t.battery.state, BatteryState::AtThreshold);
    }

    #[test]
    fn gpu_mode_preserves_upper_bits_of_byte5() {
        use crate::models::{apply_gpu_mode_byte, GpuMode};
        let mut buf = [0x01u8, 0x01, 0x00, 0x04, 0x00, 0x35, 0x00];
        assert_eq!(GpuMode::from_bits(buf[5]), Some(GpuMode::Discrete));
        assert_eq!(apply_gpu_mode_byte(&mut buf, GpuMode::MsHybrid), Some(0x34));
        assert_eq!(apply_gpu_mode_byte(&mut buf, GpuMode::Integrated), Some(0x36));
        assert_eq!(apply_gpu_mode_byte(&mut buf, GpuMode::Discrete), Some(0x35));
    }
}
