using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Management;
using System.Runtime.InteropServices;

namespace VectorControl
{
    public interface IEcAccess : IDisposable
    {
        bool IsConnected { get; }
        string BoardModel { get; }
        string BiosVersion { get; }
        string LastError { get; }

        bool Connect();
        void Disconnect();
        byte ReadByte(byte address);
        void WriteByte(byte address, byte value);
    }

    public class WmiEcAccess : IEcAccess
    {
        private ManagementObject? _acpiInstance;
        private ManagementClass? _packageClass;
        private readonly object _lock = new();

        public bool IsConnected { get; private set; }
        public string BoardModel { get; private set; } = "Unknown";
        public string BiosVersion { get; private set; } = "Unknown";
        public string LastError { get; private set; } = string.Empty;

        public WmiEcAccess()
        {
            DetectHardware();
        }

        private void DetectHardware()
        {
            try
            {
                using var boardSearcher = new ManagementObjectSearcher("SELECT Product FROM Win32_BaseBoard");
                foreach (ManagementObject mo in boardSearcher.Get())
                {
                    BoardModel = mo["Product"]?.ToString() ?? "MSI";
                    break;
                }

                using var biosSearcher = new ManagementObjectSearcher("SELECT SMBIOSBIOSVersion, Name FROM Win32_BIOS");
                foreach (ManagementObject mo in biosSearcher.Get())
                {
                    BiosVersion = mo["SMBIOSBIOSVersion"]?.ToString() ?? mo["Name"]?.ToString() ?? "Unknown";
                    break;
                }
            }
            catch (Exception ex)
            {
                Debug.WriteLine($"Hardware detection error: {ex.Message}");
            }
        }

        public bool Connect()
        {
            lock (_lock)
            {
                try
                {
                    Disconnect();

                    using var searcher = new ManagementObjectSearcher(@"root\wmi", "SELECT * FROM MSI_ACPI");
                    foreach (ManagementObject mo in searcher.Get())
                    {
                        _acpiInstance = mo;
                        break;
                    }

                    if (_acpiInstance == null)
                    {
                        LastError = "MSI_ACPI WMI arayüzü bulunamadı.";
                        IsConnected = false;
                        return false;
                    }

                    _packageClass = new ManagementClass(@"root\wmi", "Package_32", null);
                    IsConnected = true;
                    LastError = string.Empty;
                    return true;
                }
                catch (ManagementException mex)
                {
                    LastError = mex.ErrorCode == ManagementStatus.AccessDenied
                        ? "Yönetici yetkisi gerekiyor (Run as Administrator)."
                        : $"WMI Hatası: {mex.Message}";
                    IsConnected = false;
                    return false;
                }
                catch (Exception ex)
                {
                    LastError = $"Bağlantı hatası: {ex.Message}";
                    IsConnected = false;
                    return false;
                }
            }
        }

        public void Disconnect()
        {
            lock (_lock)
            {
                _acpiInstance?.Dispose();
                _acpiInstance = null;
                _packageClass?.Dispose();
                _packageClass = null;
                IsConnected = false;
            }
        }

        public byte ReadByte(byte address)
        {
            lock (_lock)
            {
                if (!EnsureConnected())
                    throw new InvalidOperationException(LastError);

                using var pkg = _packageClass!.CreateInstance();
                var bytes = new byte[32];
                bytes[0] = address;
                pkg["Bytes"] = bytes;

                using var inParams = _acpiInstance!.GetMethodParameters("Get_Data");
                inParams["Data"] = pkg;

                using var outParams = _acpiInstance.InvokeMethod("Get_Data", inParams, null);
                var outPkg = (ManagementBaseObject)outParams["Data"];
                var resultBytes = (byte[])outPkg["Bytes"];
                return resultBytes[1];
            }
        }

        public void WriteByte(byte address, byte value)
        {
            lock (_lock)
            {
                if (!EnsureConnected())
                    throw new InvalidOperationException(LastError);

                using var pkg = _packageClass!.CreateInstance();
                var bytes = new byte[32];
                bytes[0] = address;
                bytes[1] = value;
                pkg["Bytes"] = bytes;

                using var inParams = _acpiInstance!.GetMethodParameters("Set_Data");
                inParams["Data"] = pkg;

                _acpiInstance.InvokeMethod("Set_Data", inParams, null);
            }
        }

        private bool EnsureConnected()
        {
            if (IsConnected && _acpiInstance != null && _packageClass != null)
                return true;

            return Connect();
        }

        public void Dispose()
        {
            Disconnect();
            GC.SuppressFinalize(this);
        }
    }

    public enum KeyboardLightingKind
    {
        Unknown,
        SteelSeriesUsbHid,
        EcLegacySingleColor,
        None
    }

    public class KeyboardLightingStatus
    {
        public KeyboardLightingKind Kind { get; init; }
        public bool IsSupportedViaEc { get; init; }
        public bool IsSupportedViaApp { get; init; }
        public bool? CurrentState { get; init; }
        public string Summary { get; init; } = string.Empty;
        public string DetailDescription { get; init; } = string.Empty;
    }

    public interface IKeyboardLightingService
    {
        KeyboardLightingStatus GetStatus();
        bool TrySetBacklight(bool enable, out string message);
    }

    public class SteelSeriesKeyboardLightingService : IKeyboardLightingService
    {
        private readonly KeyboardLightingStatus _cachedStatus;

        public SteelSeriesKeyboardLightingService()
        {
            _cachedStatus = DetectKeyboardHardware();
        }

        private static KeyboardLightingStatus DetectKeyboardHardware()
        {
            bool hasSteelSeriesUsb = false;
            try
            {
                using var searcher = new ManagementObjectSearcher(
                    "SELECT DeviceID, Name FROM Win32_PnPEntity WHERE DeviceID LIKE '%VID_1038&PID_1122%' OR DeviceID LIKE '%VID_1038%'");
                foreach (ManagementObject mo in searcher.Get())
                {
                    string devId = mo["DeviceID"]?.ToString() ?? string.Empty;
                    if (devId.Contains("VID_1038", StringComparison.OrdinalIgnoreCase))
                    {
                        hasSteelSeriesUsb = true;
                        break;
                    }
                }
            }
            catch (Exception ex)
            {
                Debug.WriteLine($"SteelSeries probe error: {ex.Message}");
            }

            bool hasGgInstalled = File.Exists(@"C:\ProgramData\SteelSeries\GG\coreProps.json");

            if (hasSteelSeriesUsb)
            {
                return new KeyboardLightingStatus
                {
                    Kind = KeyboardLightingKind.SteelSeriesUsbHid,
                    IsSupportedViaEc = false,
                    IsSupportedViaApp = false,
                    CurrentState = null,
                    Summary = "SteelSeries Per-Key RGB",
                    DetailDescription = "Vector 16 HX modelinde klavye aydınlatması dahili SteelSeries USB HID kontrolcüsü (VID: 0x1038, PID: 0x1122) üzerinden yönetilmektedir. " +
                                        "Anakart EC 0x2C aydınlatma hattı bu modelde bağlı değildir.\n\n" +
                                        (hasGgInstalled
                                            ? "SteelSeries GG altyapısı tespit edildi, aydınlatma SteelSeries GG üzerinden kontrol edilebilir."
                                            : "Aydınlatma animasyonları ve renk profilleri için SteelSeries GG yazılımı veya doğrulanmış HID protokolü gereklidir. Donanım güvenliği için doğrulanmamış USB yazımları engellenmiştir.")
                };
            }

            return new KeyboardLightingStatus
            {
                Kind = KeyboardLightingKind.Unknown,
                IsSupportedViaEc = false,
                IsSupportedViaApp = false,
                CurrentState = null,
                Summary = "Bilinmeyen / Desteklenmiyor",
                DetailDescription = "Klavye aydınlatma denetleyicisi tespit edilemedi."
            };
        }

        public KeyboardLightingStatus GetStatus() => _cachedStatus;

        public bool TrySetBacklight(bool enable, out string message)
        {
            if (_cachedStatus.Kind == KeyboardLightingKind.SteelSeriesUsbHid)
            {
                message = "Vector 16 HX klavye aydınlatması SteelSeries USB donanımı üzerinden çalışır. " +
                          "EC 0x2C register yazımı donanımı kontrol etmez; doğrulanmamış ham USB yazımı engellenmiştir.";
                return false;
            }

            message = "Klavye aydınlatması desteklenmeyen donanım.";
            return false;
        }
    }

    public interface IPowerSchemeManager
    {
        bool SetActiveScheme(Guid schemeGuid, out string error);
        Guid? GetActiveScheme(out string error);
    }

    public class WindowsPowerSchemeManager : IPowerSchemeManager
    {
        [DllImport("powrprof.dll")]
        private static extern uint PowerSetActiveScheme(IntPtr userRootPowerKey, ref Guid schemeGuid);

        [DllImport("powrprof.dll")]
        private static extern uint PowerGetActiveScheme(IntPtr userRootPowerKey, out IntPtr activePolicyGuid);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr LocalFree(IntPtr hMem);

        public bool SetActiveScheme(Guid schemeGuid, out string error)
        {
            try
            {
                var guid = schemeGuid;
                uint result = PowerSetActiveScheme(IntPtr.Zero, ref guid);
                if (result == 0)
                {
                    error = string.Empty;
                    return true;
                }

                error = $"Windows güç planı uygulanamadı (Win32 Hata Kodu: 0x{result:X}).";
                return false;
            }
            catch (Exception ex)
            {
                error = $"Windows güç planı hatası: {ex.Message}";
                return false;
            }
        }

        public Guid? GetActiveScheme(out string error)
        {
            error = string.Empty;
            try
            {
                uint result = PowerGetActiveScheme(IntPtr.Zero, out IntPtr pGuid);
                if (result == 0 && pGuid != IntPtr.Zero)
                {
                    try
                    {
                        var guid = Marshal.PtrToStructure<Guid>(pGuid);
                        return guid;
                    }
                    finally
                    {
                        LocalFree(pGuid);
                    }
                }

                error = $"Aktif güç planı sorgulanamadı (Hata: 0x{result:X}).";
                return null;
            }
            catch (Exception ex)
            {
                error = $"Güç planı okuma hatası: {ex.Message}";
                return null;
            }
        }
    }

    public interface IDisplayRefreshRateManager
    {
        int BaselineRefreshRate { get; }
        int GetCurrentRefreshRate();
        bool SetRefreshRate(int targetHz, out string error);
        bool RestoreBaselineRefreshRate(out string error);
    }

    public class WindowsDisplayRefreshRateManager : IDisplayRefreshRateManager
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct DEVMODE
        {
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
            public string dmDeviceName;
            public short dmSpecVersion;
            public short dmDriverVersion;
            public short dmSize;
            public short dmDriverExtra;
            public int dmFields;
            public int dmPositionX;
            public int dmPositionY;
            public int dmDisplayOrientation;
            public int dmDisplayFixedOutput;
            public short dmColor;
            public short dmDuplex;
            public short dmYResolution;
            public short dmTTOption;
            public short dmCollate;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
            public string dmFormName;
            public short dmLogPixels;
            public short dmBitsPerPel;
            public int dmPelsWidth;
            public int dmPelsHeight;
            public int dmDisplayFlags;
            public int dmDisplayFrequency;
            public int dmICMMethod;
            public int dmICMIntent;
            public int dmMediaType;
            public int dmDitherType;
            public int dmReserved1;
            public int dmReserved2;
            public int dmPanningWidth;
            public int dmPanningHeight;
        }

        private const int ENUM_CURRENT_SETTINGS = -1;
        private const int CDS_UPDATEREGISTRY = 0x01;
        private const int DISP_CHANGE_SUCCESSFUL = 0;
        private const int DM_DISPLAYFREQUENCY = 0x400000;

        [DllImport("user32.dll")]
        private static extern int EnumDisplaySettings(string? deviceName, int modeNum, ref DEVMODE devMode);

        [DllImport("user32.dll")]
        private static extern int ChangeDisplaySettings(ref DEVMODE devMode, int flags);

        public int BaselineRefreshRate { get; private set; }

        public WindowsDisplayRefreshRateManager()
        {
            BaselineRefreshRate = GetCurrentRefreshRate();
            if (BaselineRefreshRate <= 60)
            {
                // Ekran daha yüksek bir hızı destekliyorsa tespit etmeye çalış
                int maxHz = DetectMaxRefreshRate();
                if (maxHz > BaselineRefreshRate)
                    BaselineRefreshRate = maxHz;
            }
        }

        private static int DetectMaxRefreshRate()
        {
            int maxHz = 60;
            try
            {
                var devMode = new DEVMODE { dmSize = (short)Marshal.SizeOf(typeof(DEVMODE)) };
                int modeNum = 0;
                while (EnumDisplaySettings(null, modeNum, ref devMode) != 0)
                {
                    if (devMode.dmDisplayFrequency > maxHz)
                        maxHz = devMode.dmDisplayFrequency;
                    modeNum++;
                }
            }
            catch
            {
                // ignore
            }
            return maxHz;
        }

        public int GetCurrentRefreshRate()
        {
            try
            {
                var devMode = new DEVMODE { dmSize = (short)Marshal.SizeOf(typeof(DEVMODE)) };
                if (EnumDisplaySettings(null, ENUM_CURRENT_SETTINGS, ref devMode) != 0)
                {
                    return devMode.dmDisplayFrequency;
                }
            }
            catch (Exception ex)
            {
                Debug.WriteLine($"Display query error: {ex.Message}");
            }
            return 0;
        }

        public bool SetRefreshRate(int targetHz, out string error)
        {
            error = string.Empty;
            if (targetHz <= 0) return true;

            try
            {
                var devMode = new DEVMODE { dmSize = (short)Marshal.SizeOf(typeof(DEVMODE)) };
                if (EnumDisplaySettings(null, ENUM_CURRENT_SETTINGS, ref devMode) == 0)
                {
                    error = "Mevcut ekran ayarları okunamadı.";
                    return false;
                }

                if (devMode.dmDisplayFrequency == targetHz)
                {
                    return true;
                }

                devMode.dmDisplayFrequency = targetHz;
                devMode.dmFields = DM_DISPLAYFREQUENCY;

                int result = ChangeDisplaySettings(ref devMode, CDS_UPDATEREGISTRY);
                if (result == DISP_CHANGE_SUCCESSFUL)
                {
                    return true;
                }

                error = $"Ekran yenileme hızı {targetHz} Hz olarak değiştirilemedi (Win32 kod: {result}).";
                return false;
            }
            catch (Exception ex)
            {
                error = $"Ekran yenileme hızı değiştirme hatası: {ex.Message}";
                return false;
            }
        }

        public bool RestoreBaselineRefreshRate(out string error)
        {
            error = string.Empty;
            if (BaselineRefreshRate <= 60) return true;

            int current = GetCurrentRefreshRate();
            if (current == BaselineRefreshRate) return true;

            return SetRefreshRate(BaselineRefreshRate, out error);
        }
    }

    public class LiveBatteryStatus
    {
        public bool Available { get; init; }
        public bool PowerOnline { get; init; }
        public bool Charging { get; init; }
        public bool Discharging { get; init; }
        public int ChargeRateMw { get; init; }
        public int DischargeRateMw { get; init; }
        public int RemainingCapacityMwh { get; init; }
        public int FullChargedCapacityMwh { get; init; }
        public int VoltageMv { get; init; }
    }

    public interface IBatteryTelemetryProvider
    {
        LiveBatteryStatus Read();
    }

    public class WmiBatteryTelemetryProvider : IBatteryTelemetryProvider
    {
        private int _cachedFullCapacityMwh;
        private DateTime _lastFullCapRead = DateTime.MinValue;

        public LiveBatteryStatus Read()
        {
            try
            {
                bool powerOnline = false;
                bool charging = false;
                bool discharging = false;
                int chargeRate = 0;
                int dischargeRate = 0;
                int remaining = 0;
                int voltage = 0;
                bool found = false;

                using (var statusSearcher = new ManagementObjectSearcher(@"root\wmi", "SELECT PowerOnline, Charging, Discharging, ChargeRate, DischargeRate, RemainingCapacity, Voltage FROM BatteryStatus"))
                {
                    foreach (ManagementObject mo in statusSearcher.Get())
                    {
                        powerOnline = ToBool(mo["PowerOnline"]);
                        charging = ToBool(mo["Charging"]);
                        discharging = ToBool(mo["Discharging"]);
                        chargeRate = ToInt(mo["ChargeRate"]);
                        dischargeRate = ToInt(mo["DischargeRate"]);
                        remaining = ToInt(mo["RemainingCapacity"]);
                        voltage = ToInt(mo["Voltage"]);
                        found = true;
                        break;
                    }
                }

                if ((DateTime.UtcNow - _lastFullCapRead).TotalSeconds > 30 || _cachedFullCapacityMwh <= 0)
                {
                    try
                    {
                        using var capSearcher = new ManagementObjectSearcher(@"root\wmi", "SELECT FullChargedCapacity FROM BatteryFullChargedCapacity");
                        foreach (ManagementObject mo in capSearcher.Get())
                        {
                            _cachedFullCapacityMwh = ToInt(mo["FullChargedCapacity"]);
                            _lastFullCapRead = DateTime.UtcNow;
                            break;
                        }
                    }
                    catch
                    {
                        // Keep previous cached value if any
                    }
                }

                return new LiveBatteryStatus
                {
                    Available = found,
                    PowerOnline = powerOnline,
                    Charging = charging,
                    Discharging = discharging,
                    ChargeRateMw = chargeRate,
                    DischargeRateMw = dischargeRate,
                    RemainingCapacityMwh = remaining,
                    FullChargedCapacityMwh = _cachedFullCapacityMwh,
                    VoltageMv = voltage
                };
            }
            catch (Exception ex)
            {
                Debug.WriteLine($"Battery WMI query error: {ex.Message}");
                return new LiveBatteryStatus { Available = false };
            }
        }

        private static bool ToBool(object? value)
        {
            if (value is bool b) return b;
            return false;
        }

        private static int ToInt(object? value)
        {
            if (value == null) return 0;
            try
            {
                long v = Convert.ToInt64(value);
                if (v < 0 || v > int.MaxValue) return 0;
                return (int)v;
            }
            catch
            {
                return 0;
            }
        }
    }
}
