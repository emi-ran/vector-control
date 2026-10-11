#!/usr/bin/env python3
"""
Vector Control - Linux Edition for MSI Vector 16 HX (MS-15M1 / E15M1IMS)
Compatible with Kali Linux, Debian, Ubuntu, Arch, Fedora.

Manages:
- Performance Profiles (Extreme, Balanced, ECO-Silent, Super Battery)
- Fan Modes and Cooler Boost
- Battery Charge Threshold (60%, 80%, 100%)
- Live Telemetry (CPU/GPU Temp, Fan RPM, Battery State)
- Linux Power Profiles (powerprofilesctl) & Display Refresh Rate (xrandr)
"""

import os
import sys
import time
import argparse
import subprocess
import glob
from typing import Optional, Tuple, Dict, Any

# EC Registers (MSI MS-15M1 / Gen2 Architecture)
REG_SCENARIO_MODE  = 0xD3  # 0x00 = Manual Mode
REG_SHIFT_MODE     = 0xD2  # Performance Shift Mode
REG_FAN_MODE       = 0xD4  # 0x0D = Auto, 0x1D = Silent
REG_BATTERY_LIMIT  = 0xD7  # 0xBC (60%), 0xD0 (80%), 0xE4 (100%)
REG_COOLER_BOOST   = 0x98  # 0x02 = Boost On, 0x00 = Off
REG_CPU_TEMP       = 0x68  # CPU Temperature (°C)
REG_GPU_TEMP       = 0x80  # GPU Temperature (°C)
REG_CPU_RPM        = 0xC9  # CPU Fan Tachometer (val * 45 RPM)
REG_GPU_RPM        = 0xCB  # GPU Fan Tachometer (val * 45 RPM)

EC_SYS_PATH = "/sys/kernel/debug/ec/ec0/io"

PROFILES = {
    "extreme": {
        "title": "Extreme Performance",
        "shift": 0xC4,
        "fan": 0x0D,
        "power_profile": "performance",
        "refresh_hz": 0,  # Restore max
        "desc": "Maksimum PL1/PL2 güç bütçesi, dinamik auto boost fan."
    },
    "balanced": {
        "title": "Balanced",
        "shift": 0xC1,
        "fan": 0x0D,
        "power_profile": "balanced",
        "refresh_hz": 0,
        "desc": "Günlük denge modu, otomatik fan eğrisi, dinamik frekans ölçekleme."
    },
    "silent": {
        "title": "ECO-Silent",
        "shift": 0xC2,
        "fan": 0x0D,
        "power_profile": "power-saver",
        "refresh_hz": 0,
        "desc": "Kısıtlı güç, sessiz akustik eğri, Linux power-saver."
    },
    "battery": {
        "title": "Super Battery",
        "shift": 0xC6,
        "fan": 0x0D,
        "power_profile": "power-saver",
        "refresh_hz": 60,
        "desc": "Agresif tasarruf modu, 60 Hz ekran yenileme hızı."
    }
}

class Colors:
    HEADER = '\033[95m'
    BLUE = '\033[94m'
    CYAN = '\033[96m'
    GREEN = '\033[92m'
    YELLOW = '\033[93m'
    RED = '\033[91m'
    BOLD = '\033[1m'
    DIM = '\033[2m'
    END = '\033[0m'

class MsiEcLinux:
    def __init__(self):
        self._ensure_ec_sys()

    def _ensure_ec_sys(self):
        """Ensures debugfs is mounted and ec_sys kernel module is loaded with write_support."""
        if os.geteuid() != 0:
            sys.exit(f"{Colors.RED}[HATA]{Colors.END} Bu araç donanıma erişebilmek için root (sudo) yetkisi gerektirir.\nLütfen 'sudo vector-control ...' olarak çalıştırın.")

        if not os.path.exists("/sys/kernel/debug"):
            subprocess.run(["mount", "-t", "debugfs", "none", "/sys/kernel/debug"], check=False)

        if not os.path.exists(EC_SYS_PATH):
            # ec_sys modülünü write_support=1 parametresi ile yükle
            subprocess.run(["modprobe", "ec_sys", "write_support=1"], check=False)
            time.sleep(0.1)

        if not os.path.exists(EC_SYS_PATH):
            sys.exit(
                f"{Colors.RED}[HATA]{Colors.END} '{EC_SYS_PATH}' bulunamadı.\n"
                f"Lütfen şu komutu çalıştırıp tekrar deneyin:\n"
                f"  sudo modprobe ec_sys write_support=1"
            )

    def read_byte(self, address: int) -> int:
        with open(EC_SYS_PATH, "rb") as f:
            f.seek(address)
            b = f.read(1)
            if not b:
                raise IOError(f"EC adresi 0x{address:02X} okunamadı.")
            return b[0]

    def write_byte(self, address: int, value: int):
        with open(EC_SYS_PATH, "r+b") as f:
            f.seek(address)
            f.write(bytes([value]))
            f.flush()

    def get_hardware_info(self) -> Tuple[str, str]:
        board = "MS-15M1"
        bios = "Unknown"
        try:
            with open("/sys/class/dmi/id/board_name", "r") as f:
                board = f.read().strip()
        except:
            pass
        try:
            with open("/sys/class/dmi/id/bios_version", "r") as f:
                bios = f.read().strip()
        except:
            pass
        return board, bios

    def get_battery_limit(self) -> int:
        try:
            val = self.read_byte(REG_BATTERY_LIMIT)
            raw = val & 0x7F
            if 55 <= raw <= 65:
                return 60
            elif 75 <= raw <= 85:
                return 80
            return 100
        except:
            return 100

    def set_battery_limit(self, percent: int) -> bool:
        val_map = {60: 0xBC, 80: 0xD0, 100: 0xE4}
        if percent not in val_map:
            raise ValueError("Pil limiti yalnızca 60, 80 veya 100 olabilir.")
        self.write_byte(REG_BATTERY_LIMIT, val_map[percent])
        return True

    def get_cooler_boost(self) -> bool:
        try:
            val = self.read_byte(REG_COOLER_BOOST)
            return val == 0x02
        except:
            return False

    def set_cooler_boost(self, enable: bool):
        self.write_byte(REG_COOLER_BOOST, 0x02 if enable else 0x00)

    def get_active_profile(self) -> Optional[str]:
        try:
            shift = self.read_byte(REG_SHIFT_MODE)
            if shift == 0xC4:
                return "extreme"
            elif shift == 0xC1:
                return "balanced"
            elif shift == 0xC2:
                return "silent"
            elif shift == 0xC6:
                return "battery"
            return None
        except:
            return None

    def apply_profile(self, name: str) -> bool:
        name = name.lower()
        if name not in PROFILES:
            raise ValueError(f"Geçersiz profil: {name}. Geçerli olanlar: {list(PROFILES.keys())}")

        p = PROFILES[name]

        # 1. Manuel senaryo modu (MSI AI devreden çıkar)
        self.write_byte(REG_SCENARIO_MODE, 0x00)

        # 2. Shift modu
        self.write_byte(REG_SHIFT_MODE, p["shift"])

        # 3. Fan modu
        self.write_byte(REG_FAN_MODE, p["fan"])

        # 4. Linux OS Güç Profili (powerprofilesctl)
        self._apply_linux_power(p["power_profile"])

        # 5. Ekran Yenileme Hızı
        if p["refresh_hz"] > 0:
            self._set_display_hz(p["refresh_hz"])
        elif name != "battery":
            self._restore_display_hz()

        return True

    def _apply_linux_power(self, profile: str):
        try:
            subprocess.run(["powerprofilesctl", "set", profile], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except:
            pass

    def _set_display_hz(self, target_hz: int):
        # X11 xrandr desteği
        if os.environ.get("DISPLAY"):
            try:
                # Birincil ekranı bul
                out = subprocess.check_output(["xrandr"], text=True, stderr=subprocess.DEVNULL)
                for line in out.splitlines():
                    if " connected primary" in line or " connected" in line:
                        disp_name = line.split()[0]
                        subprocess.run(["xrandr", "--output", disp_name, "--rate", str(target_hz)], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                        break
            except:
                pass

    def _restore_display_hz(self):
        # Varsayılan yüksek yenileme hızına geri dön (örn. 240 veya 144)
        if os.environ.get("DISPLAY"):
            try:
                out = subprocess.check_output(["xrandr"], text=True, stderr=subprocess.DEVNULL)
                for line in out.splitlines():
                    if " connected primary" in line or " connected" in line:
                        disp_name = line.split()[0]
                        # Otomatik en yüksek moda geri al
                        subprocess.run(["xrandr", "--output", disp_name, "--auto"], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                        break
            except:
                pass

    def get_telemetry(self) -> Dict[str, Any]:
        cpu_temp = self.read_byte(REG_CPU_TEMP)
        gpu_temp = self.read_byte(REG_GPU_TEMP)
        raw_cpu_rpm = self.read_byte(REG_CPU_RPM)
        raw_gpu_rpm = self.read_byte(REG_GPU_RPM)

        cpu_rpm = raw_cpu_rpm * 45 if raw_cpu_rpm > 0 else 0
        gpu_rpm = raw_gpu_rpm * 45 if raw_gpu_rpm > 0 else 0

        shift = self.read_byte(REG_SHIFT_MODE)
        fan = self.read_byte(REG_FAN_MODE)
        bat_limit = self.get_battery_limit()
        boost = self.get_cooler_boost()

        # Linux power supply telemetrisi
        bat_percent = 0
        is_charging = False
        bat_dirs = glob.glob("/sys/class/power_supply/BAT*")
        if bat_dirs:
            try:
                with open(os.path.join(bat_dirs[0], "capacity"), "r") as f:
                    bat_percent = int(f.read().strip())
                with open(os.path.join(bat_dirs[0], "status"), "r") as f:
                    status = f.read().strip().lower()
                    is_charging = (status in ["charging", "full"])
            except:
                pass

        return {
            "cpu_temp": cpu_temp,
            "gpu_temp": gpu_temp,
            "cpu_rpm": cpu_rpm,
            "gpu_rpm": gpu_rpm,
            "shift_raw": shift,
            "fan_raw": fan,
            "battery_limit": bat_limit,
            "cooler_boost": boost,
            "battery_percent": bat_percent,
            "is_charging": is_charging,
            "active_profile": self.get_active_profile()
        }


def print_status(ec: MsiEcLinux):
    board, bios = ec.get_hardware_info()
    t = ec.get_telemetry()
    prof = t["active_profile"] or "Özel / Tanımsız"

    p_badge = Colors.GREEN + prof.upper() + Colors.END
    bat_state = "Prizde (Şarj)" if t["is_charging"] else "Pilde"
    boost_state = f"{Colors.RED}AÇIK{Colors.END}" if t["cooler_boost"] else f"{Colors.DIM}Kapalı{Colors.END}"

    print(f"\n{Colors.BOLD}{Colors.CYAN}=== VECTOR CONTROL (Linux / Kali) ==={Colors.END}")
    print(f"{Colors.DIM}Donanım:{Colors.END} {board}  •  {Colors.DIM}BIOS:{Colors.END} {bios}\n")

    print(f"  {Colors.BOLD}Aktif Profil  :{Colors.END} [{p_badge}]")
    print(f"  {Colors.BOLD}Cooler Boost  :{Colors.END} {boost_state}")
    print(f"  {Colors.BOLD}Pil Şarj Limiti:{Colors.END} %{t['battery_limit']}  {Colors.DIM}(Pil: %{t['battery_percent']} - {bat_state}){Colors.END}")
    print("-" * 45)
    print(f"  {Colors.BOLD}İşlemci (CPU) :{Colors.END} {t['cpu_temp']} °C  |  {t['cpu_rpm']} RPM")
    print(f"  {Colors.BOLD}Ekran K. (GPU):{Colors.END} {t['gpu_temp']} °C  |  {t['gpu_rpm']} RPM")
    print("-" * 45)
    print(f"  {Colors.DIM}Canlı EC       : 0xD2=0x{t['shift_raw']:02X}  0xD4=0x{t['fan_raw']:02X}  0xD7=0x{(0xBC if t['battery_limit']==60 else 0xD0 if t['battery_limit']==80 else 0xE4):02X}{Colors.END}\n")


def watch_status(ec: MsiEcLinux):
    try:
        while True:
            os.system('clear')
            print_status(ec)
            print(f"{Colors.DIM}Canlı izleniyor... Çıkmak için Ctrl+C tuşlayın.{Colors.END}")
            time.sleep(1.0)
    except KeyboardInterrupt:
        print("\nİzleme durduruldu.")


def main():
    parser = argparse.ArgumentParser(
        description="Vector Control - MSI Vector 16 HX (MS-15M1) Linux Management Tool",
        formatter_class=argparse.RawTextHelpFormatter
    )
    subparsers = parser.add_subparsers(dest="command")

    # status
    subparsers.add_parser("status", help="Mevcut donanım telemetrisini ve profilini gösterir.")

    # watch
    subparsers.add_parser("watch", help="Canlı telemetriyi 1 saniye aralıklarla ekranda tazeler.")

    # profile
    p_prof = subparsers.add_parser("profile", help="Performans profilini değiştirir.")
    p_prof.add_argument("name", choices=["extreme", "balanced", "silent", "battery"], help="extreme | balanced | silent | battery")

    # battery
    p_bat = subparsers.add_parser("battery", help="Pil şarj koruma sınırını ayarlar.")
    p_bat.add_argument("limit", type=int, choices=[60, 80, 100], help="60, 80 veya 100")

    # boost
    p_boost = subparsers.add_parser("boost", help="Cooler Boost fan modunu açar/kapatır.")
    p_boost.add_argument("state", choices=["on", "off"], help="on | off")

    # ec raw
    p_ec = subparsers.add_parser("ec", help="Ham EC register okuma/yazma (debug)")
    p_ec.add_argument("action", choices=["read", "write"])
    p_ec.add_argument("addr", help="Register adresi (örn. 0xD2 veya D2)")
    p_ec.add_argument("val", nargs="?", help="Yazılacak değer (örn. 0xC4 veya C4)")

    args = parser.parse_args()

    ec = MsiEcLinux()

    if args.command == "status" or args.command is None:
        print_status(ec)

    elif args.command == "watch":
        watch_status(ec)

    elif args.command == "profile":
        ec.apply_profile(args.name)
        p_info = PROFILES[args.name]
        print(f"{Colors.GREEN}[BAŞARILI]{Colors.END} Profil uygulandı: {Colors.BOLD}{p_info['title']}{Colors.END}")
        print(f"Shift: 0x{p_info['shift']:02X} | {p_info['desc']}")

    elif args.command == "battery":
        ec.set_battery_limit(args.limit)
        print(f"{Colors.GREEN}[BAŞARILI]{Colors.END} Pil şarj limiti %{args.limit} olarak ayarlandı (EC 0xD7 yazıldı).")

    elif args.command == "boost":
        enable = (args.state == "on")
        ec.set_cooler_boost(enable)
        state_str = f"{Colors.RED}AÇIK{Colors.END}" if enable else "KAPALI"
        print(f"{Colors.GREEN}[BAŞARILI]{Colors.END} Cooler Boost: {state_str}")

    elif args.command == "ec":
        addr = int(args.addr, 16)
        if args.action == "read":
            val = ec.read_byte(addr)
            print(f"EC 0x{addr:02X} = 0x{val:02X} ({val})")
        elif args.action == "write":
            if not args.val:
                print("Hata: Yazılacak değer belirtilmedi.")
                sys.exit(1)
            val = int(args.val, 16)
            ec.write_byte(addr, val)
            print(f"EC 0x{addr:02X} <- 0x{val:02X} yazıldı.")


if __name__ == "__main__":
    main()
