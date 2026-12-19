using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Windows.Forms;

namespace VectorControl
{
    public enum MsiProfile
    {
        Silent,         // ECO-Silent
        Balanced,       // Balanced
        Extreme,        // Extreme Performance
        SuperBattery    // Super Battery
    }

    public class ProfileInfo
    {
        public MsiProfile Profile { get; set; }
        public string Title { get; set; } = string.Empty;
        public string Subtitle { get; set; } = string.Empty;
        public string Description { get; set; } = string.Empty;
        public byte ShiftModeValue { get; set; }
        public byte FanModeValue { get; set; }
        public bool TurnOnBacklight { get; set; }
        public Guid WindowsPowerScheme { get; set; }
        public int TargetRefreshRate { get; set; } // 60 = SuperBattery, 0 = no decrease
        public bool RestoreRefreshRate { get; set; } // true = restore baseline display Hz
    }

    public class ProfileApplyResult
    {
        public bool Success { get; set; }
        public MsiProfile Profile { get; set; }
        public string Summary { get; set; } = string.Empty;
        public List<string> AppliedActions { get; } = new();
        public List<string> Warnings { get; } = new();
        public string? ErrorMessage { get; set; }
    }

    public class HardwareTelemetry
    {
        public byte ShiftMode { get; set; }
        public byte FanMode { get; set; }
        public int CpuTemp { get; set; }
        public int GpuTemp { get; set; }
        public int CpuRpm { get; set; }
        public int GpuRpm { get; set; }
        public int BatteryLimit { get; set; } // 60, 80, 100
        public byte BatteryLimitRaw { get; set; } // actual EC 0xD7 byte
        public bool CoolerBoostEnabled { get; set; }
        public byte CoolerBoostRaw { get; set; } // actual EC 0x98 byte
        public bool BacklightEnabled { get; set; }
        public int BatteryPercent { get; set; }
        public bool PowerOnline { get; set; }
        public bool IsCharging { get; set; }
        public bool IsDischarging { get; set; }
        public int ChargeRateMw { get; set; }
        public int DischargeRateMw { get; set; }
        public int RemainingCapacityMwh { get; set; }
        public int FullChargedCapacityMwh { get; set; }
        public int BatteryVoltageMv { get; set; }
        public bool HasDetailedBatteryTelemetry { get; set; }
        public string GpuMode { get; set; } = "MSHybrid (Optimus)";
    }

    public class MsiAcpiController : IDisposable
    {
        private readonly IEcAccess _ec;
        private readonly IKeyboardLightingService _keyboard;
        private readonly IPowerSchemeManager _power;
        private readonly IDisplayRefreshRateManager _display;
        private readonly IBatteryTelemetryProvider _battery;
        private readonly object _lock = new();

        public bool IsConnected => _ec.IsConnected;
        public string BoardModel => _ec.BoardModel;
        public string BiosVersion => _ec.BiosVersion;
        public string LastError { get; private set; } = string.Empty;

        // MSI EC Registers for Vector 16 HX (MS-15M1)
        public const byte REG_SCENARIO_MODE  = 0xD3; // 0x00 = Manual Mode
        public const byte REG_SHIFT_MODE     = 0xD2; // Performance Shift Mode
        public const byte REG_FAN_MODE       = 0xD4; // 0x0D = Auto, 0x1D = Silent Fan
        public const byte REG_BACKLIGHT      = 0x2C; // Legacy EC Backlight (Not connected to SteelSeries Per-Key RGB)
        public const byte REG_BATTERY_LIMIT  = 0xD7; // 0xBC (60%), 0xD0 (80%), 0xE4 (100%)
        public const byte REG_COOLER_BOOST   = 0x98; // 0x02 = Cooler Boost
        public const byte REG_CPU_TEMP       = 0x68; // CPU Temperature
        public const byte REG_GPU_TEMP       = 0x80; // GPU Temperature
        public const byte REG_CPU_RPM        = 0xC9; // CPU Fan RPM tachometer
        public const byte REG_GPU_RPM        = 0xCB; // GPU Fan RPM tachometer

        // Windows Power Scheme GUIDs
        public static readonly Guid GUID_HIGH_PERFORMANCE = new("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c");
        public static readonly Guid GUID_BALANCED         = new("381b4222-f694-41f0-9685-ff5bb260f2e0");
        public static readonly Guid GUID_POWER_SAVER      = new("a1841308-3541-4fab-bc81-f71556f20b4a");

        public static readonly ProfileInfo[] Profiles = new[]
        {
            new ProfileInfo
            {
                Profile = MsiProfile.Silent,
                Title = "ECO-Silent",
                Subtitle = "Quiet & Efficient",
                Description = "Restricted power (0xC2), auto thermal curves (0x0D), Windows power saver.",
                ShiftModeValue = 0xC2,
                FanModeValue = 0x0D,
                TurnOnBacklight = false,
                WindowsPowerScheme = GUID_POWER_SAVER,
                TargetRefreshRate = 0,
                RestoreRefreshRate = true
            },
            new ProfileInfo
            {
                Profile = MsiProfile.Balanced,
                Title = "Balanced",
                Subtitle = "Optimal Daily Use",
                Description = "Dynamic clock scaling (0xC1), auto thermal curves (0x0D), balanced power scheme.",
                ShiftModeValue = 0xC1,
                FanModeValue = 0x0D,
                TurnOnBacklight = true,
                WindowsPowerScheme = GUID_BALANCED,
                TargetRefreshRate = 0,
                RestoreRefreshRate = true
            },
            new ProfileInfo
            {
                Profile = MsiProfile.Extreme,
                Title = "Extreme Performance",
                Subtitle = "Maximum Clock & Power",
                Description = "Maximum power budgets (PL1/PL2, 0xC4), auto boost fan, high performance.",
                ShiftModeValue = 0xC4,
                FanModeValue = 0x0D,
                TurnOnBacklight = true,
                WindowsPowerScheme = GUID_HIGH_PERFORMANCE,
                TargetRefreshRate = 0,
                RestoreRefreshRate = true
            },
            new ProfileInfo
            {
                Profile = MsiProfile.SuperBattery,
                Title = "Super Battery",
                Subtitle = "Extended Off-Grid",
                Description = "Aggressive energy saving (0xC6), 60 Hz display, power saver scheme.",
                ShiftModeValue = 0xC6,
                FanModeValue = 0x0D,
                TurnOnBacklight = false,
                WindowsPowerScheme = GUID_POWER_SAVER,
                TargetRefreshRate = 60,
                RestoreRefreshRate = false
            }
        };

        public MsiAcpiController()
            : this(null, null, null, null, null)
        {
        }

        public MsiAcpiController(
            IEcAccess? ecAccess = null,
            IKeyboardLightingService? keyboardService = null,
            IPowerSchemeManager? powerManager = null,
            IDisplayRefreshRateManager? displayManager = null,
            IBatteryTelemetryProvider? batteryProvider = null)
        {
            _ec = ecAccess ?? new WmiEcAccess();
            _keyboard = keyboardService ?? new SteelSeriesKeyboardLightingService();
            _power = powerManager ?? new WindowsPowerSchemeManager();
            _display = displayManager ?? new WindowsDisplayRefreshRateManager();
            _battery = batteryProvider ?? new WmiBatteryTelemetryProvider();
        }

        public bool Connect()
        {
            bool ok = _ec.Connect();
            if (!ok)
            {
                LastError = _ec.LastError;
            }
            return ok;
        }

        public void Disconnect()
        {
            _ec.Disconnect();
        }

        public byte ReadEcByte(byte address)
        {
            return _ec.ReadByte(address);
        }

        public void WriteEcByte(byte address, byte value)
        {
            _ec.WriteByte(address, value);
        }

        public KeyboardLightingStatus GetKeyboardLightingStatus()
        {
            return _keyboard.GetStatus();
        }

        public bool SetKeyboardBacklight(bool enable, out string message)
        {
            bool result = _keyboard.TrySetBacklight(enable, out message);
            if (!result)
            {
                LastError = message;
            }
            return result;
        }

        public void SetKeyboardBacklight(bool enable)
        {
            SetKeyboardBacklight(enable, out _);
        }

        public bool GetKeyboardBacklight()
        {
            var status = _keyboard.GetStatus();
            return status.CurrentState ?? false;
        }

        public void SetBatteryChargeLimit(int percent)
        {
            lock (_lock)
            {
                try
                {
                    if (!EnsureConnected()) return;
                    byte val = percent switch
                    {
                        60 => 0xBC,  // 0x80 | 60
                        80 => 0xD0,  // 0x80 | 80
                        _  => 0xE4   // 0x80 | 100
                    };
                    WriteEcByte(REG_BATTERY_LIMIT, val);
                }
                catch (Exception ex)
                {
                    LastError = $"Pil şarj limiti ayarlanamadı: {ex.Message}";
                    Debug.WriteLine(LastError);
                }
            }
        }

        public int GetBatteryChargeLimit()
        {
            byte val = GetBatteryChargeLimitRaw();
            if (val == 0) return 100;
            return ParseBatteryLimit(val);
        }

        public byte GetBatteryChargeLimitRaw()
        {
            lock (_lock)
            {
                try
                {
                    if (!EnsureConnected()) return 0;
                    return ReadEcByte(REG_BATTERY_LIMIT);
                }
                catch
                {
                    return 0;
                }
            }
        }

        private static int ParseBatteryLimit(byte val)
        {
            int raw = val & 0x7F;
            if (raw <= 65 && raw >= 55) return 60;
            if (raw <= 85 && raw >= 75) return 80;
            return 100;
        }

        public bool GetCoolerBoost()
        {
            return (GetCoolerBoostRaw() & 0x02) != 0;
        }

        public byte GetCoolerBoostRaw()
        {
            lock (_lock)
            {
                try
                {
                    if (!EnsureConnected()) return 0;
                    return ReadEcByte(REG_COOLER_BOOST);
                }
                catch
                {
                    return 0;
                }
            }
        }

        public bool SetCoolerBoost(bool enable, out byte verifiedRaw)
        {
            verifiedRaw = 0;
            lock (_lock)
            {
                try
                {
                    if (!EnsureConnected()) return false;
                    byte target = enable ? (byte)0x02 : (byte)0x00;
                    WriteEcByte(REG_COOLER_BOOST, target);
                    try { verifiedRaw = ReadEcByte(REG_COOLER_BOOST); } catch { verifiedRaw = target; }
                    return true;
                }
                catch (Exception ex)
                {
                    LastError = $"Cooler Boost ayarlanamadı: {ex.Message}";
                    Debug.WriteLine(LastError);
                    return false;
                }
            }
        }

        public bool ApplyWindowsPowerScheme(Guid scheme, out string error)
        {
            return _power.SetActiveScheme(scheme, out error);
        }

        public void ApplyWindowsPowerScheme(Guid scheme)
        {
            ApplyWindowsPowerScheme(scheme, out _);
        }

        public bool SetDisplayRefreshRate(int targetHz, out string error)
        {
            return _display.SetRefreshRate(targetHz, out error);
        }

        public void SetDisplayRefreshRate(int targetHz)
        {
            SetDisplayRefreshRate(targetHz, out _);
        }

        public ProfileApplyResult ApplyProfileDetailed(MsiProfile profile)
        {
            var result = new ProfileApplyResult { Profile = profile };
            ProfileInfo? info = Array.Find(Profiles, p => p.Profile == profile);
            if (info == null)
            {
                result.Success = false;
                result.ErrorMessage = "Bilinmeyen profil seçimi.";
                return result;
            }

            lock (_lock)
            {
                try
                {
                    if (!EnsureConnected())
                    {
                        result.Success = false;
                        result.ErrorMessage = string.IsNullOrWhiteSpace(LastError) ? _ec.LastError : LastError;
                        return result;
                    }

                    // 1. Manuel Senaryo Modu (MSI AI Engine'i kullanıcı seçimiyle devralır)
                    WriteEcByte(REG_SCENARIO_MODE, 0x00);
                    result.AppliedActions.Add("Manuel Mod (0xD3=0x00)");

                    // 2. Performans Shift Modu
                    WriteEcByte(REG_SHIFT_MODE, info.ShiftModeValue);
                    result.AppliedActions.Add($"Shift 0x{info.ShiftModeValue:X2}");

                    // 3. Fan Eğrisi Modu
                    WriteEcByte(REG_FAN_MODE, info.FanModeValue);
                    result.AppliedActions.Add(info.FanModeValue == 0x1D ? "Fan: Sessiz" : "Fan: Otomatik");

                    // 4. Klavye Işığı Durumu: Donanım destekliyorsa uygula, aksi halde dürüstçe uyar
                    var kbdStatus = _keyboard.GetStatus();
                    if (kbdStatus.IsSupportedViaApp || kbdStatus.IsSupportedViaEc)
                    {
                        if (_keyboard.TrySetBacklight(info.TurnOnBacklight, out var kbdMsg))
                        {
                            result.AppliedActions.Add($"Klavye Işığı: {(info.TurnOnBacklight ? "Açık" : "Kapalı")}");
                        }
                        else
                        {
                            result.Warnings.Add($"Klavye ışığı: {kbdMsg}");
                        }
                    }
                    else
                    {
                        result.Warnings.Add("Klavye ışığı: SteelSeries USB (EC bypass atlandı)");
                    }

                    // 5. Windows Güç Planı (Power Saver planı bu sistemde yoksa Balanced'a düş)
                    if (_power.SetActiveScheme(info.WindowsPowerScheme, out var powerError))
                    {
                        result.AppliedActions.Add($"Windows Güç: {profile}");
                    }
                    else if (info.WindowsPowerScheme == GUID_POWER_SAVER && _power.SetActiveScheme(GUID_BALANCED, out _))
                    {
                        result.AppliedActions.Add("Windows Güç: Balanced (Power Saver yok)");
                    }
                    else
                    {
                        result.Warnings.Add($"Güç planı: {powerError}");
                    }

                    // 6. Ekran Yenileme Hızı
                    if (info.TargetRefreshRate > 0)
                    {
                        if (_display.SetRefreshRate(info.TargetRefreshRate, out var dispError))
                        {
                            result.AppliedActions.Add($"Ekran: {info.TargetRefreshRate} Hz");
                        }
                        else
                        {
                            result.Warnings.Add($"Ekran: {dispError}");
                        }
                    }
                    else if (info.RestoreRefreshRate)
                    {
                        if (_display.RestoreBaselineRefreshRate(out var restoreError))
                        {
                            if (_display.BaselineRefreshRate > 60)
                            {
                                result.AppliedActions.Add($"Ekran: {_display.BaselineRefreshRate} Hz (geri yüklendi)");
                            }
                        }
                        else
                        {
                            result.Warnings.Add($"Ekran geri yükleme: {restoreError}");
                        }
                    }

                    result.Success = true;
                    string actionStr = string.Join(", ", result.AppliedActions);
                    string warnStr = result.Warnings.Count > 0 ? $" [Uyarı: {string.Join("; ", result.Warnings)}]" : string.Empty;
                    result.Summary = $"{info.Title} uygulandı ({actionStr}){warnStr}";
                    return result;
                }
                catch (Exception ex)
                {
                    result.Success = false;
                    result.ErrorMessage = $"Profil uygulanamadı: {ex.Message}";
                    LastError = result.ErrorMessage;
                    return result;
                }
            }
        }

        public bool ApplyProfile(MsiProfile profile, out string error)
        {
            var res = ApplyProfileDetailed(profile);
            error = res.Success ? string.Empty : (res.ErrorMessage ?? "Profil uygulanamadı.");
            return res.Success;
        }

        public HardwareTelemetry? GetTelemetry()
        {
            lock (_lock)
            {
                try
                {
                    if (!EnsureConnected()) return null;

                    byte shift = ReadEcByte(REG_SHIFT_MODE);
                    byte fan = ReadEcByte(REG_FAN_MODE);
                    byte cpuTemp = 0;
                    byte gpuTemp = 0;
                    int cpuRpm = 0;
                    int gpuRpm = 0;

                    try { cpuTemp = ReadEcByte(REG_CPU_TEMP); } catch { }
                    try { gpuTemp = ReadEcByte(REG_GPU_TEMP); } catch { }
                    try
                    {
                        byte rawCpuRpm = ReadEcByte(REG_CPU_RPM);
                        if (rawCpuRpm > 0) cpuRpm = rawCpuRpm * 45;
                        byte rawGpuRpm = ReadEcByte(REG_GPU_RPM);
                        if (rawGpuRpm > 0) gpuRpm = rawGpuRpm * 45;
                    }
                    catch { }

                    bool kbd = GetKeyboardBacklight();
                    byte batLimitRaw = 0;
                    byte coolerBoostRaw = 0;
                    try { batLimitRaw = ReadEcByte(REG_BATTERY_LIMIT); } catch { }
                    try { coolerBoostRaw = ReadEcByte(REG_COOLER_BOOST); } catch { }
                    int batLimit = batLimitRaw == 0 ? 100 : ParseBatteryLimit(batLimitRaw);
                    bool coolerBoost = (coolerBoostRaw & 0x02) != 0;

                    int batPercent = (int)Math.Round(SystemInformation.PowerStatus.BatteryLifePercent * 100);
                    bool powerOnline = SystemInformation.PowerStatus.PowerLineStatus == PowerLineStatus.Online;
                    bool isCharging = powerOnline;
                    bool isDischarging = !powerOnline;
                    int chargeRateMw = 0;
                    int dischargeRateMw = 0;
                    int remainingMwh = 0;
                    int fullMwh = 0;
                    int voltageMv = 0;
                    bool hasDetailed = false;

                    var liveBat = _battery.Read();
                    if (liveBat.Available)
                    {
                        hasDetailed = true;
                        powerOnline = liveBat.PowerOnline;
                        isCharging = liveBat.Charging;
                        isDischarging = liveBat.Discharging;
                        chargeRateMw = liveBat.ChargeRateMw;
                        dischargeRateMw = liveBat.DischargeRateMw;
                        remainingMwh = liveBat.RemainingCapacityMwh;
                        fullMwh = liveBat.FullChargedCapacityMwh;
                        voltageMv = liveBat.VoltageMv;
                        if (fullMwh > 0 && remainingMwh >= 0)
                        {
                            batPercent = Math.Clamp((int)Math.Round(remainingMwh * 100.0 / fullMwh), 0, 100);
                        }
                    }

                    return new HardwareTelemetry
                    {
                        ShiftMode = shift,
                        FanMode = fan,
                        CpuTemp = cpuTemp,
                        GpuTemp = gpuTemp,
                        CpuRpm = cpuRpm,
                        GpuRpm = gpuRpm,
                        BacklightEnabled = kbd,
                        BatteryLimit = batLimit,
                        BatteryLimitRaw = batLimitRaw,
                        CoolerBoostEnabled = coolerBoost,
                        CoolerBoostRaw = coolerBoostRaw,
                        BatteryPercent = batPercent,
                        PowerOnline = powerOnline,
                        IsCharging = isCharging,
                        IsDischarging = isDischarging,
                        ChargeRateMw = chargeRateMw,
                        DischargeRateMw = dischargeRateMw,
                        RemainingCapacityMwh = remainingMwh,
                        FullChargedCapacityMwh = fullMwh,
                        BatteryVoltageMv = voltageMv,
                        HasDetailedBatteryTelemetry = hasDetailed
                    };
                }
                catch
                {
                    return null;
                }
            }
        }

        public MsiProfile? GetActiveProfile()
        {
            lock (_lock)
            {
                try
                {
                    if (!EnsureConnected()) return null;

                    byte shift = ReadEcByte(REG_SHIFT_MODE);
                    byte fan = ReadEcByte(REG_FAN_MODE);

                    if (shift == 0xC4)
                        return MsiProfile.Extreme;
                    if (shift == 0xC6)
                        return MsiProfile.SuperBattery;
                    if (shift == 0xC2)
                        return MsiProfile.Silent;
                    if (shift == 0xC1 && (fan == 0x0D || fan == 0x1D))
                        return MsiProfile.Balanced;

                    return null;
                }
                catch
                {
                    return null;
                }
            }
        }

        private bool EnsureConnected()
        {
            if (IsConnected)
                return true;

            return Connect();
        }

        public void Dispose()
        {
            Disconnect();
            _ec.Dispose();
            GC.SuppressFinalize(this);
        }
    }
}
