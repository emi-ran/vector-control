use std::env;
use std::process;
use std::str::FromStr;
use vc_core::{BatteryState, Profile};
use vc_platform::create_default_controller;

fn print_usage() {
    eprintln!(
        "vector-control-cli — MSI Vector 16 HX (Windows & Linux)

Kullanım:
  vector-control-cli status [--json]
  vector-control-cli profile <silent|balanced|extreme|battery>
  vector-control-cli battery <60|80|100>
  vector-control-cli boost <on|off>
  vector-control-cli ec read <hex_addr>
  vector-control-cli ec write <hex_addr> <hex_val>"
    );
}

fn parse_hex(s: &str) -> Result<u8, String> {
    let clean = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u8::from_str_radix(clean, 16).map_err(|_| format!("Geçersiz hex değer: {s}"))
}

fn state_label(s: BatteryState) -> &'static str {
    match s {
        BatteryState::Charging => "Şarj Oluyor",
        BatteryState::AtThreshold => "Eşikte (Şarj Almıyor)",
        BatteryState::Full => "Dolu (Prizde)",
        BatteryState::Discharging => "Pilde (Deşarj)",
        BatteryState::IdleOnAc => "Prizde (Bekliyor)",
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    let pos: Vec<&str> = args
        .iter()
        .filter(|a| *a != "--json")
        .map(String::as_str)
        .collect();

    let mut ctrl = create_default_controller();
    let cmd = pos.first().copied().unwrap_or("status");

    match cmd {
        "status" => {
            let t = ctrl.telemetry();
            if json {
                println!("{}", serde_json::to_string_pretty(&t).unwrap());
                return;
            }
            println!(
                "=== VECTOR CONTROL ({}) ===",
                t.hardware.platform.to_uppercase()
            );
            println!("Donanım : {} • {}", t.hardware.board_model, t.hardware.bios_version);
            if !t.connected {
                eprintln!(
                    "Durum   : Bağlanılamadı ({})",
                    t.last_error.as_deref().unwrap_or("bilinmeyen hata")
                );
                process::exit(1);
            }
            println!(
                "Profil  : {}",
                t.active_profile
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| "Özel / MSI AI".into())
            );
            println!(
                "CPU     : {} °C • {} RPM",
                t.cpu_temp, t.cpu_rpm
            );
            println!(
                "GPU     : {} °C • {} RPM",
                t.gpu_temp, t.gpu_rpm
            );
            println!(
                "Pil     : {}% • {} • Limit %{} (0x{:02X})",
                t.battery.percent,
                state_label(t.battery.state),
                t.battery_limit,
                t.battery_limit_raw
            );
            if t.battery.full_capacity_mwh > 0 {
                let w = if t.battery.charging {
                    t.battery.charge_rate_mw as f64 / 1000.0
                } else {
                    -(t.battery.discharge_rate_mw as f64 / 1000.0)
                };
                println!(
                    "          {:.1} W • {:.1}/{:.1} Wh • {:.1} V",
                    w,
                    t.battery.remaining_mwh as f64 / 1000.0,
                    t.battery.full_capacity_mwh as f64 / 1000.0,
                    t.battery.voltage_mv as f64 / 1000.0
                );
            }
            println!(
                "Boost   : {} (0x98=0x{:02X})",
                if t.cooler_boost { "AÇIK" } else { "KAPALI" },
                t.cooler_boost_raw
            );
            println!(
                "EC      : 0xD2=0x{:02X} 0xD4=0x{:02X} 0xD7=0x{:02X} 0x98=0x{:02X}",
                t.shift_raw, t.fan_raw, t.battery_limit_raw, t.cooler_boost_raw
            );
        }
        "profile" => {
            let Some(name) = pos.get(1) else {
                print_usage();
                process::exit(2);
            };
            let profile = match Profile::from_str(name) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    process::exit(2);
                }
            };
            let res = ctrl.apply_profile(profile);
            if json {
                println!("{}", serde_json::to_string_pretty(&res).unwrap());
            } else if res.success {
                println!("Profil uygulandı: {} ({})", res.profile, res.actions.join(", "));
                if !res.warnings.is_empty() {
                    println!("Uyarı: {}", res.warnings.join("; "));
                }
            } else {
                eprintln!("Hata: {}", res.error.unwrap_or_default());
                process::exit(1);
            }
        }
        "battery" => {
            let Some(val) = pos.get(1).and_then(|v| v.parse::<u8>().ok()) else {
                print_usage();
                process::exit(2);
            };
            match ctrl.set_battery_limit(val) {
                Ok(raw) => println!("Pil limiti %{val} olarak ayarlandı (0xD7=0x{raw:02X})."),
                Err(e) => {
                    eprintln!("Hata: {e}");
                    process::exit(1);
                }
            }
        }
        "boost" => {
            let enable = match pos.get(1).copied() {
                Some("on") => true,
                Some("off") => false,
                _ => {
                    print_usage();
                    process::exit(2);
                }
            };
            match ctrl.set_cooler_boost(enable) {
                Ok(raw) => println!(
                    "Cooler Boost {} (0x98=0x{raw:02X}).",
                    if enable { "açıldı" } else { "kapatıldı" }
                ),
                Err(e) => {
                    eprintln!("Hata: {e}");
                    process::exit(1);
                }
            }
        }
        "ec" => match (pos.get(1).copied(), pos.get(2)) {
            (Some("read"), Some(addr_s)) => {
                let addr = parse_hex(addr_s).unwrap_or_else(|e| {
                    eprintln!("{e}");
                    process::exit(2);
                });
                match ctrl.read_ec(addr) {
                    Ok(v) => println!("EC 0x{addr:02X} = 0x{v:02X} ({v})"),
                    Err(e) => {
                        eprintln!("Hata: {e}");
                        process::exit(1);
                    }
                }
            }
            (Some("write"), Some(addr_s)) if pos.len() >= 4 => {
                let addr = parse_hex(addr_s).unwrap_or_else(|e| {
                    eprintln!("{e}");
                    process::exit(2);
                });
                let val = parse_hex(pos[3]).unwrap_or_else(|e| {
                    eprintln!("{e}");
                    process::exit(2);
                });
                match ctrl.write_ec(addr, val) {
                    Ok(()) => println!("EC 0x{addr:02X} <- 0x{val:02X} yazıldı."),
                    Err(e) => {
                        eprintln!("Hata: {e}");
                        process::exit(1);
                    }
                }
            }
            (Some("dump"), _) => {
                for row in (0u16..=0xFF).step_by(16) {
                    print!("{row:02X}: ");
                    for col in 0u16..16 {
                        let addr = (row + col) as u8;
                        match ctrl.read_ec(addr) {
                            Ok(v) => print!("{v:02X} "),
                            Err(_) => print!("-- "),
                        }
                    }
                    println!();
                }
            }
            _ => {
                print_usage();
                process::exit(2);
            }
        },
        "gpu" => {
            if pos.get(1).copied() == Some("set") {
                let Some(mode_s) = pos.get(2) else {
                    eprintln!("Kullanım: vector-control-cli gpu set <mshybrid|discrete|integrated>");
                    process::exit(2);
                };
                let mode = vc_core::GpuMode::from_str(mode_s).unwrap_or_else(|e| {
                    eprintln!("{e}");
                    process::exit(2);
                });
                match vc_platform::set_gpu_mode(mode) {
                    Ok(raw5) => println!(
                        "GPU modu {} olarak ayarlandı (MsiDCVarData[5]=0x{raw5:02X}). Geçerli olması için yeniden başlatın.",
                        mode.label()
                    ),
                    Err(e) => {
                        eprintln!("Hata: {e}");
                        process::exit(1);
                    }
                }
            } else {
                match vc_platform::read_uefi_gpu_var() {
                    Ok((buf, attrs)) => {
                        let b5 = buf.get(5).copied().unwrap_or(0);
                        let mode_bits = b5 & 0x03;
                        let mode_name = vc_core::GpuMode::from_bits(b5)
                            .map(|m| m.label())
                            .unwrap_or("Bilinmiyor");
                        println!("MsiDCVarData: len={} bytes, attrs=0x{attrs:08X}", buf.len());
                        println!("buf[5] = 0x{b5:02X} (bits 1:0 = {mode_bits} -> {mode_name})");
                        let preview_len = buf.len().min(32);
                        print!("bytes[0..{preview_len}]: ");
                        for b in &buf[..preview_len] {
                            print!("{b:02X} ");
                        }
                        println!();
                    }
                    Err(e) => {
                        eprintln!("Hata: {e}");
                        process::exit(1);
                    }
                }
            }
        }
        _ => {
            print_usage();
            process::exit(2);
        }
    }
}
