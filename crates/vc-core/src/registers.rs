/// MSI Vector 16 HX (MS-15M1 / Gen2 EC) register map.
pub const REG_SCENARIO_MODE: u8 = 0xD3; // 0x00 = Manual Mode
pub const REG_SHIFT_MODE: u8 = 0xD2; // Performance Shift Mode
pub const REG_FAN_MODE: u8 = 0xD4; // 0x0D = Auto, 0x1D = Silent
pub const REG_BATTERY_LIMIT: u8 = 0xD7; // 0xBC (60%), 0xD0 (80%), 0xE4 (100%)
pub const REG_COOLER_BOOST: u8 = 0x98; // Bit 7 (0x80) = Cooler Boost (read-modify-write)
pub const REG_CPU_TEMP: u8 = 0x68; // CPU Temperature (°C)
pub const REG_GPU_TEMP: u8 = 0x80; // GPU Temperature (°C)
pub const REG_CPU_RPM: u8 = 0xC9; // CPU Fan Tachometer raw
pub const REG_GPU_RPM: u8 = 0xCB; // GPU Fan Tachometer raw

pub const SHIFT_BALANCED: u8 = 0xC1;
pub const SHIFT_SILENT: u8 = 0xC2;
pub const SHIFT_EXTREME: u8 = 0xC4;
pub const SHIFT_SUPER_BATTERY: u8 = 0xC6;

pub const FAN_AUTO: u8 = 0x0D;
pub const FAN_SILENT: u8 = 0x1D;

pub const COOLER_BOOST_MASK: u8 = 0x80; // Bit 7 of EC 0x98

pub const LIMIT_RAW_60: u8 = 0xBC; // 0x80 | 60
pub const LIMIT_RAW_80: u8 = 0xD0; // 0x80 | 80
pub const LIMIT_RAW_100: u8 = 0xE4; // 0x80 | 100

pub fn limit_percent_to_raw(percent: u8) -> Option<u8> {
    match percent {
        60 => Some(LIMIT_RAW_60),
        80 => Some(LIMIT_RAW_80),
        100 => Some(LIMIT_RAW_100),
        _ => None,
    }
}

pub fn parse_limit_raw(val: u8) -> u8 {
    let raw = val & 0x7F;
    if (55..=65).contains(&raw) {
        60
    } else if (75..=85).contains(&raw) {
        80
    } else {
        100
    }
}
