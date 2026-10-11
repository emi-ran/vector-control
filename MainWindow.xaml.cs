using System;
using System.Diagnostics;
using System.Drawing;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using Forms = System.Windows.Forms;

namespace VectorControl
{
    public partial class MainWindow : Window
    {
        private readonly MsiAcpiController _controller;
        private Forms.NotifyIcon? _notifyIcon;
        private MsiProfile? _currentProfile;
        private DispatcherTimer? _pollTimer;

        private readonly SolidColorBrush _brushCardDefault;
        private readonly SolidColorBrush _brushBorderDefault;
        private readonly SolidColorBrush _brushBorderActive;
        private readonly SolidColorBrush _brushSuccess;
        private readonly SolidColorBrush _brushError;
        private readonly SolidColorBrush _brushAccent;
        private readonly SolidColorBrush _brushPillDefault;

        public MainWindow()
        {
            InitializeComponent();

            _brushCardDefault = (SolidColorBrush)FindResource("BgCard");
            _brushBorderDefault = (SolidColorBrush)FindResource("BorderSubtle");
            _brushBorderActive = (SolidColorBrush)FindResource("BorderActive");
            _brushSuccess = (SolidColorBrush)FindResource("StatusSuccess");
            _brushError = (SolidColorBrush)FindResource("StatusError");
            _brushAccent = (SolidColorBrush)FindResource("AccentBlue");
            _brushPillDefault = new SolidColorBrush(System.Windows.Media.Color.FromRgb(0x1E, 0x1E, 0x28));

            _controller = new MsiAcpiController();

            Loaded += MainWindow_Loaded;
            Closed += MainWindow_Closed;
        }

        private void MainWindow_Loaded(object sender, RoutedEventArgs e)
        {
            SetupTrayIcon();
            InitHardware();
            StartPollTimer();
        }

        private void InitHardware()
        {
            TxtHardwareBadge.Text = $"{_controller.BoardModel} • {_controller.BiosVersion}";

            bool connected = _controller.Connect();
            if (connected)
            {
                DotStatus.Fill = _brushSuccess;

                var active = _controller.GetActiveProfile();
                if (active.HasValue)
                {
                    HighlightProfileCard(active.Value);
                    TxtFooterFeedback.Text = $"Aktif profil yüklendi: {active.Value}.";
                }
                else
                {
                    ResetAllProfileCards();
                    TxtFooterFeedback.Text = "Donanım hazır. Mevcut mod: Özel / MSI AI modu; bir profil seçin.";
                }

                UpdateTelemetry();
            }
            else
            {
                DotStatus.Fill = _brushError;
                TxtFooterFeedback.Text = string.IsNullOrWhiteSpace(_controller.LastError)
                    ? "Yönetici izni gerekiyor (Run as Administrator)."
                    : _controller.LastError;
            }
        }

        private void StartPollTimer()
        {
            _pollTimer = new DispatcherTimer
            {
                Interval = TimeSpan.FromSeconds(1.5)
            };
            _pollTimer.Tick += (s, e) => UpdateTelemetry();
            _pollTimer.Start();
        }

        private void UpdateTelemetry()
        {
            if (!_controller.IsConnected) return;

            var t = _controller.GetTelemetry();
            if (t == null) return;

            // 1. CPU Telemetry
            TxtCpuTemp.Text = t.CpuTemp > 0 ? $"{t.CpuTemp} °C" : "-- °C";
            TxtCpuRpm.Text = t.CpuRpm > 0 ? $" • {t.CpuRpm} RPM" : " • Sessiz";

            // 2. GPU Telemetry
            TxtGpuTemp.Text = t.GpuTemp > 0 ? $"{t.GpuTemp} °C" : "-- °C";
            TxtGpuRpm.Text = t.GpuRpm > 0 ? $" • {t.GpuRpm} RPM" : " • Sessiz";

            // 3. Battery Telemetry
            TxtBatteryPercent.Text = $"{t.BatteryPercent} %";
            TxtBatteryState.Text = t.IsCharging ? " • Prizde" : " • Pilde";

            // 4. Backlight Telemetry
            var kbdStatus = _controller.GetKeyboardLightingStatus();
            TxtBacklightState.Text = kbdStatus.Summary;
            TxtBacklightState.Foreground = (SolidColorBrush)FindResource("TextSecondary");

            // 5. Battery Charge Limit Buttons
            HighlightBatteryPill(t.BatteryLimit);

            // 6. Live EC Register Readout
            TxtLiveEc.Text = $"EC: 0xD2=0x{t.ShiftMode:X2} 0xD4=0x{t.FanMode:X2} 0xD7=0x{(t.BatteryLimit == 60 ? "BC" : t.BatteryLimit == 80 ? "D0" : "E4")}";

            // 7. Sync Profile Card if changed
            var active = _controller.GetActiveProfile();
            if (active != _currentProfile)
            {
                if (active.HasValue)
                {
                    HighlightProfileCard(active.Value);
                }
                else
                {
                    ResetAllProfileCards();
                }
            }
        }

        private void HighlightBatteryPill(int limit)
        {
            ResetPill(BtnBat60);
            ResetPill(BtnBat80);
            ResetPill(BtnBat100);

            switch (limit)
            {
                case 60:
                    SetActivePill(BtnBat60);
                    break;
                case 80:
                    SetActivePill(BtnBat80);
                    break;
                default:
                    SetActivePill(BtnBat100);
                    break;
            }
        }

        private void ResetPill(System.Windows.Controls.Button btn)
        {
            btn.Background = _brushPillDefault;
            btn.BorderBrush = _brushBorderDefault;
            btn.Foreground = (SolidColorBrush)FindResource("TextSecondary");
        }

        private void SetActivePill(System.Windows.Controls.Button btn)
        {
            btn.Background = new SolidColorBrush(System.Windows.Media.Color.FromRgb(0x1E, 0x29, 0x3B));
            btn.BorderBrush = _brushAccent;
            btn.Foreground = (SolidColorBrush)FindResource("TextPrimary");
        }

        private void SetupTrayIcon()
        {
            try
            {
                _notifyIcon = new Forms.NotifyIcon
                {
                    Text = "Vector Control",
                    Visible = true,
                    Icon = SystemIcons.Application
                };

                var contextMenu = new Forms.ContextMenuStrip();

                var itemSilent = new Forms.ToolStripMenuItem("ECO-Silent (Sessiz)", null, (s, e) => SwitchProfile(MsiProfile.Silent));
                var itemBalanced = new Forms.ToolStripMenuItem("Balanced (Dengeli)", null, (s, e) => SwitchProfile(MsiProfile.Balanced));
                var itemExtreme = new Forms.ToolStripMenuItem("Extreme Performance (Tam Güç)", null, (s, e) => SwitchProfile(MsiProfile.Extreme));
                var itemSuperBattery = new Forms.ToolStripMenuItem("Super Battery (60 Hz)", null, (s, e) => SwitchProfile(MsiProfile.SuperBattery));

                contextMenu.Items.Add(itemSilent);
                contextMenu.Items.Add(itemBalanced);
                contextMenu.Items.Add(itemExtreme);
                contextMenu.Items.Add(itemSuperBattery);
                contextMenu.Items.Add(new Forms.ToolStripSeparator());

                var itemBat60 = new Forms.ToolStripMenuItem("Pil Limiti: %60", null, (s, e) => ApplyBatLimit(60));
                var itemBat80 = new Forms.ToolStripMenuItem("Pil Limiti: %80", null, (s, e) => ApplyBatLimit(80));
                var itemBat100 = new Forms.ToolStripMenuItem("Pil Limiti: %100", null, (s, e) => ApplyBatLimit(100));

                contextMenu.Items.Add(itemBat60);
                contextMenu.Items.Add(itemBat80);
                contextMenu.Items.Add(itemBat100);
                contextMenu.Items.Add(new Forms.ToolStripSeparator());

                var itemOpen = new Forms.ToolStripMenuItem("Kontrol Panelini Aç", null, (s, e) => RestoreWindow());
                var itemExit = new Forms.ToolStripMenuItem("Çıkış", null, (s, e) => FullyExit());

                contextMenu.Items.Add(itemOpen);
                contextMenu.Items.Add(itemExit);

                _notifyIcon.ContextMenuStrip = contextMenu;
                _notifyIcon.DoubleClick += (s, e) => RestoreWindow();
            }
            catch (Exception ex)
            {
                Debug.WriteLine($"Tray setup error: {ex.Message}");
            }
        }

        private void Card_Click(object sender, MouseButtonEventArgs e)
        {
            if (sender is Border border && border.Tag is string tag)
            {
                if (Enum.TryParse<MsiProfile>(tag, out var profile))
                {
                    SwitchProfile(profile);
                }
            }
        }

        private void SwitchProfile(MsiProfile profile)
        {
            Dispatcher.Invoke(() =>
            {
                var result = _controller.ApplyProfileDetailed(profile);
                if (result.Success)
                {
                    HighlightProfileCard(profile);
                    string warn = result.Warnings.Count > 0 ? $" [{string.Join("; ", result.Warnings)}]" : string.Empty;
                    TxtFooterFeedback.Text = $"Profil uygulandı: {profile}. {string.Join(", ", result.AppliedActions)}{warn}";
                    UpdateTelemetry();
                    _notifyIcon?.ShowBalloonTip(1200, "Vector Control", $"Geçildi: {profile}", Forms.ToolTipIcon.Info);
                }
                else
                {
                    TxtFooterFeedback.Text = $"Hata: {result.ErrorMessage}";
                }
            });
        }

        private void BtnBatLimit_Click(object sender, RoutedEventArgs e)
        {
            if (sender is System.Windows.Controls.Button btn && btn.Tag is string tag && int.TryParse(tag, out int limit))
            {
                ApplyBatLimit(limit);
            }
        }

        private void ApplyBatLimit(int limit)
        {
            _controller.SetBatteryChargeLimit(limit);
            HighlightBatteryPill(limit);
            TxtFooterFeedback.Text = $"Pil şarj limiti %{limit} olarak ayarlandı (EC 0xD7 yazıldı).";
            UpdateTelemetry();
        }

        private void BtnToggleBacklight_Click(object sender, RoutedEventArgs e)
        {
            var status = _controller.GetKeyboardLightingStatus();
            System.Windows.MessageBox.Show(
                this,
                status.DetailDescription,
                "Klavye Aydınlatma Durumu",
                MessageBoxButton.OK,
                MessageBoxImage.Information);
            TxtFooterFeedback.Text = status.Summary;
        }

        private void ResetAllProfileCards()
        {
            _currentProfile = null;
            ResetCard(CardSilent, BadgeSilent);
            ResetCard(CardBalanced, BadgeBalanced);
            ResetCard(CardExtreme, BadgeExtreme);
            ResetCard(CardSuperBattery, BadgeSuperBattery);
        }

        private void HighlightProfileCard(MsiProfile profile)
        {
            _currentProfile = profile;

            ResetCard(CardSilent, BadgeSilent);
            ResetCard(CardBalanced, BadgeBalanced);
            ResetCard(CardExtreme, BadgeExtreme);
            ResetCard(CardSuperBattery, BadgeSuperBattery);

            switch (profile)
            {
                case MsiProfile.Silent:
                    SetActiveCard(CardSilent, BadgeSilent);
                    break;
                case MsiProfile.Balanced:
                    SetActiveCard(CardBalanced, BadgeBalanced);
                    break;
                case MsiProfile.Extreme:
                    SetActiveCard(CardExtreme, BadgeExtreme);
                    break;
                case MsiProfile.SuperBattery:
                    SetActiveCard(CardSuperBattery, BadgeSuperBattery);
                    break;
            }
        }

        private void ResetCard(Border card, Border badge)
        {
            card.BorderBrush = _brushBorderDefault;
            badge.Visibility = Visibility.Collapsed;
        }

        private void SetActiveCard(Border card, Border badge)
        {
            card.BorderBrush = _brushBorderActive;
            badge.Visibility = Visibility.Visible;
        }

        private void Header_MouseDown(object sender, MouseButtonEventArgs e)
        {
            if (e.ChangedButton == MouseButton.Left)
            {
                DragMove();
            }
        }

        private void BtnMinimize_Click(object sender, RoutedEventArgs e)
        {
            Hide();
        }

        private void BtnClose_Click(object sender, RoutedEventArgs e)
        {
            Hide();
        }

        private void RestoreWindow()
        {
            Dispatcher.Invoke(() =>
            {
                Show();
                WindowState = WindowState.Normal;
                Activate();
            });
        }

        private void FullyExit()
        {
            _pollTimer?.Stop();
            _notifyIcon?.Dispose();
            _controller.Dispose();
            System.Windows.Application.Current.Shutdown();
        }

        private void MainWindow_Closed(object? sender, EventArgs e)
        {
            _pollTimer?.Stop();
            _notifyIcon?.Dispose();
            _controller.Dispose();
        }
    }
}