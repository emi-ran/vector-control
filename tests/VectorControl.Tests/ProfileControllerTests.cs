using System;
using System.Collections.Generic;
using VectorControl;
using Xunit;

namespace VectorControl.Tests
{
    public class MockEcAccess : IEcAccess
    {
        public bool IsConnected { get; set; } = true;
        public string BoardModel { get; set; } = "MS-15M1";
        public string BiosVersion { get; set; } = "E15M1IMS.108";
        public string LastError { get; set; } = string.Empty;

        public Dictionary<byte, byte> Registers { get; } = new();
        public List<(byte Address, byte Value)> WrittenBytes { get; } = new();

        public bool Connect() => IsConnected;
        public void Disconnect() => IsConnected = false;

        public byte ReadByte(byte address)
        {
            return Registers.TryGetValue(address, out var val) ? val : (byte)0;
        }

        public void WriteByte(byte address, byte value)
        {
            Registers[address] = value;
            WrittenBytes.Add((address, value));
        }

        public void Dispose() { }
    }

    public class MockKeyboardLightingService : IKeyboardLightingService
    {
        public KeyboardLightingStatus Status { get; set; } = new()
        {
            Kind = KeyboardLightingKind.SteelSeriesUsbHid,
            IsSupportedViaEc = false,
            IsSupportedViaApp = false,
            CurrentState = null,
            Summary = "SteelSeries Per-Key RGB",
            DetailDescription = "SteelSeries USB HID device detected."
        };

        public bool SetBacklightResult { get; set; } = false;
        public string SetBacklightMessage { get; set; } = "SteelSeries USB keyboard does not support EC 0x2C.";
        public bool? LastRequestedEnable { get; private set; }

        public KeyboardLightingStatus GetStatus() => Status;

        public bool TrySetBacklight(bool enable, out string message)
        {
            LastRequestedEnable = enable;
            message = SetBacklightMessage;
            return SetBacklightResult;
        }
    }

    public class MockPowerSchemeManager : IPowerSchemeManager
    {
        public bool ShouldSucceed { get; set; } = true;
        public string ErrorMessage { get; set; } = string.Empty;
        public Guid? LastAppliedScheme { get; private set; }

        public bool SetActiveScheme(Guid schemeGuid, out string error)
        {
            LastAppliedScheme = schemeGuid;
            if (ShouldSucceed)
            {
                error = string.Empty;
                return true;
            }

            error = string.IsNullOrWhiteSpace(ErrorMessage) ? "Win32 error applying power scheme." : ErrorMessage;
            return false;
        }

        public Guid? GetActiveScheme(out string error)
        {
            error = string.Empty;
            return LastAppliedScheme;
        }
    }

    public class MockDisplayRefreshRateManager : IDisplayRefreshRateManager
    {
        public int BaselineRefreshRate { get; set; } = 240;
        public int CurrentRefreshRate { get; set; } = 240;
        public bool ShouldSucceed { get; set; } = true;
        public string ErrorMessage { get; set; } = string.Empty;
        public List<int> RequestedRefreshRates { get; } = new();

        public int GetCurrentRefreshRate() => CurrentRefreshRate;

        public bool SetRefreshRate(int targetHz, out string error)
        {
            RequestedRefreshRates.Add(targetHz);
            if (ShouldSucceed)
            {
                CurrentRefreshRate = targetHz;
                error = string.Empty;
                return true;
            }

            error = string.IsNullOrWhiteSpace(ErrorMessage) ? "Failed to set display refresh rate." : ErrorMessage;
            return false;
        }

        public bool RestoreBaselineRefreshRate(out string error)
        {
            if (CurrentRefreshRate == BaselineRefreshRate)
            {
                error = string.Empty;
                return true;
            }

            return SetRefreshRate(BaselineRefreshRate, out error);
        }
    }

    public class ProfileControllerTests
    {
        [Fact]
        public void ApplyProfile_Silent_SetsEcRegistersCorrectly()
        {
            var ec = new MockEcAccess();
            var kbd = new MockKeyboardLightingService();
            var power = new MockPowerSchemeManager();
            var display = new MockDisplayRefreshRateManager();

            using var controller = new MsiAcpiController(ec, kbd, power, display);

            var result = controller.ApplyProfileDetailed(MsiProfile.Silent);

            Assert.True(result.Success);
            Assert.Equal(0x00, ec.Registers[MsiAcpiController.REG_SCENARIO_MODE]);
            Assert.Equal(0xC2, ec.Registers[MsiAcpiController.REG_SHIFT_MODE]);
            Assert.Equal(0x0D, ec.Registers[MsiAcpiController.REG_FAN_MODE]);
            Assert.Equal(MsiAcpiController.GUID_POWER_SAVER, power.LastAppliedScheme);
            // Verify EC 0x2C was NOT touched for SteelSeries
            Assert.False(ec.Registers.ContainsKey(MsiAcpiController.REG_BACKLIGHT));
        }

        [Fact]
        public void ApplyProfile_Balanced_SetsEcRegistersCorrectly()
        {
            var ec = new MockEcAccess();
            var kbd = new MockKeyboardLightingService();
            var power = new MockPowerSchemeManager();
            var display = new MockDisplayRefreshRateManager();

            using var controller = new MsiAcpiController(ec, kbd, power, display);

            var result = controller.ApplyProfileDetailed(MsiProfile.Balanced);

            Assert.True(result.Success);
            Assert.Equal(0x00, ec.Registers[MsiAcpiController.REG_SCENARIO_MODE]);
            Assert.Equal(0xC1, ec.Registers[MsiAcpiController.REG_SHIFT_MODE]);
            Assert.Equal(0x0D, ec.Registers[MsiAcpiController.REG_FAN_MODE]);
            Assert.Equal(MsiAcpiController.GUID_BALANCED, power.LastAppliedScheme);
        }

        [Fact]
        public void ApplyProfile_Extreme_SetsEcRegistersCorrectly()
        {
            var ec = new MockEcAccess();
            var kbd = new MockKeyboardLightingService();
            var power = new MockPowerSchemeManager();
            var display = new MockDisplayRefreshRateManager();

            using var controller = new MsiAcpiController(ec, kbd, power, display);

            var result = controller.ApplyProfileDetailed(MsiProfile.Extreme);

            Assert.True(result.Success);
            Assert.Equal(0x00, ec.Registers[MsiAcpiController.REG_SCENARIO_MODE]);
            Assert.Equal(0xC4, ec.Registers[MsiAcpiController.REG_SHIFT_MODE]);
            Assert.Equal(0x0D, ec.Registers[MsiAcpiController.REG_FAN_MODE]);
            Assert.Equal(MsiAcpiController.GUID_HIGH_PERFORMANCE, power.LastAppliedScheme);
        }

        [Fact]
        public void ApplyProfile_SuperBattery_LowersRefreshRateTo60Hz()
        {
            var ec = new MockEcAccess();
            var kbd = new MockKeyboardLightingService();
            var power = new MockPowerSchemeManager();
            var display = new MockDisplayRefreshRateManager { BaselineRefreshRate = 240, CurrentRefreshRate = 240 };

            using var controller = new MsiAcpiController(ec, kbd, power, display);

            var result = controller.ApplyProfileDetailed(MsiProfile.SuperBattery);

            Assert.True(result.Success);
            Assert.Equal(0xC6, ec.Registers[MsiAcpiController.REG_SHIFT_MODE]);
            Assert.Equal(60, display.CurrentRefreshRate);
            Assert.Contains(60, display.RequestedRefreshRates);
        }

        [Fact]
        public void ApplyProfile_LeavingSuperBattery_RestoresBaselineRefreshRate()
        {
            var ec = new MockEcAccess();
            var kbd = new MockKeyboardLightingService();
            var power = new MockPowerSchemeManager();
            var display = new MockDisplayRefreshRateManager { BaselineRefreshRate = 240, CurrentRefreshRate = 240 };

            using var controller = new MsiAcpiController(ec, kbd, power, display);

            // 1. Enter SuperBattery -> 60 Hz
            controller.ApplyProfileDetailed(MsiProfile.SuperBattery);
            Assert.Equal(60, display.CurrentRefreshRate);

            // 2. Switch to Balanced -> should restore 240 Hz
            var result = controller.ApplyProfileDetailed(MsiProfile.Balanced);
            Assert.True(result.Success);
            Assert.Equal(240, display.CurrentRefreshRate);
            Assert.Contains(display.RequestedRefreshRates, hz => hz == 240);
        }

        [Theory]
        [InlineData(0xC4, 0x0D, MsiProfile.Extreme)]
        [InlineData(0xC6, 0x0D, MsiProfile.SuperBattery)]
        [InlineData(0xC2, 0x0D, MsiProfile.Silent)]
        [InlineData(0xC2, 0x1D, MsiProfile.Silent)]
        [InlineData(0xC1, 0x0D, MsiProfile.Balanced)]
        public void GetActiveProfile_RecognizesConfiguredProfiles(byte shift, byte fan, MsiProfile expected)
        {
            var ec = new MockEcAccess();
            ec.Registers[MsiAcpiController.REG_SHIFT_MODE] = shift;
            ec.Registers[MsiAcpiController.REG_FAN_MODE] = fan;

            using var controller = new MsiAcpiController(ec, new MockKeyboardLightingService(), new MockPowerSchemeManager(), new MockDisplayRefreshRateManager());

            var active = controller.GetActiveProfile();

            Assert.Equal(expected, active);
        }

        [Theory]
        [InlineData(0x00, 0x00)] // MSI AI Engine mode
        [InlineData(0x88, 0x0D)] // Unknown shift register
        [InlineData(0xC1, 0x55)] // Shift C1 with non-standard fan curve
        public void GetActiveProfile_ReturnsNullForUnknownOrCustomEcMode(byte shift, byte fan)
        {
            var ec = new MockEcAccess();
            ec.Registers[MsiAcpiController.REG_SHIFT_MODE] = shift;
            ec.Registers[MsiAcpiController.REG_FAN_MODE] = fan;

            using var controller = new MsiAcpiController(ec, new MockKeyboardLightingService(), new MockPowerSchemeManager(), new MockDisplayRefreshRateManager());

            var active = controller.GetActiveProfile();

            Assert.Null(active);
        }

        [Fact]
        public void KeyboardLighting_SteelSeriesUsb_RejectsBogusEcWrite()
        {
            var ec = new MockEcAccess();
            var kbd = new MockKeyboardLightingService
            {
                Status = new KeyboardLightingStatus
                {
                    Kind = KeyboardLightingKind.SteelSeriesUsbHid,
                    IsSupportedViaEc = false,
                    IsSupportedViaApp = false,
                    Summary = "SteelSeries Per-Key RGB"
                },
                SetBacklightResult = false,
                SetBacklightMessage = "EC 0x2C writing rejected: SteelSeries USB hardware required."
            };

            using var controller = new MsiAcpiController(ec, kbd, new MockPowerSchemeManager(), new MockDisplayRefreshRateManager());

            bool success = controller.SetKeyboardBacklight(true, out string msg);

            Assert.False(success);
            Assert.Contains("rejected", msg);
            // Ensure no byte was written to EC 0x2C
            Assert.False(ec.Registers.ContainsKey(MsiAcpiController.REG_BACKLIGHT));
        }

        [Theory]
        [InlineData(60, 0xBC)]
        [InlineData(80, 0xD0)]
        [InlineData(100, 0xE4)]
        public void BatteryChargeLimit_MapsPercentToCorrectEcByte(int percent, byte expectedEcByte)
        {
            var ec = new MockEcAccess();
            using var controller = new MsiAcpiController(ec, new MockKeyboardLightingService(), new MockPowerSchemeManager(), new MockDisplayRefreshRateManager());

            controller.SetBatteryChargeLimit(percent);

            Assert.Equal(expectedEcByte, ec.Registers[MsiAcpiController.REG_BATTERY_LIMIT]);
        }

        [Theory]
        [InlineData(0xBC, 60)]
        [InlineData(0xD0, 80)]
        [InlineData(0xE4, 100)]
        public void BatteryChargeLimit_ReadsEcByteCorrectly(byte rawEcByte, int expectedPercent)
        {
            var ec = new MockEcAccess();
            ec.Registers[MsiAcpiController.REG_BATTERY_LIMIT] = rawEcByte;

            using var controller = new MsiAcpiController(ec, new MockKeyboardLightingService(), new MockPowerSchemeManager(), new MockDisplayRefreshRateManager());

            int readPercent = controller.GetBatteryChargeLimit();

            Assert.Equal(expectedPercent, readPercent);
        }

        [Fact]
        public void ApplyProfile_WhenDisconnected_ReturnsFalseWithError()
        {
            var ec = new MockEcAccess { IsConnected = false, LastError = "Yönetici yetkisi gerekiyor." };
            using var controller = new MsiAcpiController(ec, new MockKeyboardLightingService(), new MockPowerSchemeManager(), new MockDisplayRefreshRateManager());

            var result = controller.ApplyProfileDetailed(MsiProfile.Balanced);

            Assert.False(result.Success);
            Assert.Contains("Yönetici yetkisi", result.ErrorMessage);
        }
    }
}
