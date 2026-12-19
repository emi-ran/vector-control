# Vector Control (MSI Vector 16 HX Control Utility)

Hafif, modern ve MSI Center arka plan yükünü ortadan kaldıran MSI Vector 16 HX (MS-15M1 / A13VHG) yönetim aracı.

---

## Güncel Rust/Tauri sürümü

[GitHub Releases](https://github.com/emi-ran/vector-control/releases) üzerinden ön sürüm paketlerine ulaşılabilir. Etiketle tetiklenen CI, Linux ve Windows derlemeleri başarılı olduğunda ön sürümü yayınlar; Rust derleme önbelleği sonraki çalışmalarda yeniden kullanılır. İlk çalışma soğuk önbellekle başlar.

Depoda Windows ve Linux için Rust/Tauri arayüzü ve Rust CLI bulunur. Linux için bağımlılıklar, derleme, polkit yetkisi ve sistem tepsisi kullanımı [Linux rehberinde](linux/README_LINUX.md) anlatılır. Bu sürümde EC ve UEFI erişimi yalnızca `MS-15M1` anakartına açıktır; firmware uyumluluğu ayrıca değerlendirilmelidir.

Aşağıdaki mimari ve `dotnet` derleme bölümleri depodaki eski Windows WPF uygulamasını anlatır; Rust/Tauri derleme adımları değildir.

---

## 1. Donanım Mimarisi ve Kök Neden Analizi

### Klavye Aydınlatması (SteelSeries RGB)
- **Sorun:** Önceki sürüm, klavye ışığını Embedded Controller (EC) üzerindeki `0x2C` register'ının 3. bitini (0x08) değiştirerek kontrol etmeye çalışıyordu. Hatalar sessizce yutuluyor ve arayüzde gerçek dışı şekilde "Açık/Kapalı" gösteriliyordu.
- **Kök Neden:** MSI Vector 16 HX (A13VHG) modelinde klavye aydınlatması anakart EC `0x2C` hattına bağlı **değildir**. Klavye, dahili bir USB HID kontrolcüsü olan **SteelSeries Per-Key RGB (VID: `0x1038`, PID: `0x1122`)** donanımı üzerinden çalışır.
- **Çözüm ve Güvenlik:** 
  - `MsiAcpiController`, `IKeyboardLightingService` soyutlaması üzerinden donanımı doğrular.
  - SteelSeries donanımı tespit edildiğinde arayüzde dürüstçe `SteelSeries Per-Key RGB` durumu gösterilir.
  - EC `0x2C` register'ına sahte yazım yapılması engellenmiştir.
  - Donanım yazılımının (firmware) bozulmasını önlemek amacıyla doğrulanmamış doğrudan USB yazımı yerine, kullanıcının SteelSeries GG yazılımını kullanması veya doğrulanmış HID protokolünün sağlanması gerektiği açıkça belirtilir.

### Kullanıcı Senaryoları ve Profiller (MSI Center Paritesi)
- **Sorun:** 
  1. `Silent` ve `Balanced` profillerinin her ikisi de `0xC1` shift değerine sahipti; aralarındaki fan eğrisi farkı net değildi.
  2. Windows güç planı (`PowerSetActiveScheme`) ve ekran yenileme hızı (`ChangeDisplaySettings`) çağrılarının Win32 hata kodları kontrol edilmiyordu.
  3. `Super Battery` modundan çıkıldığında ekran 60 Hz'de takılı kalıyor, orijinal yüksek tazeleme hızına (144 Hz / 240 Hz) geri dönemiyordu.
  4. Donanım MSI AI Engine veya harici bir moddayken arayüz sahte bir şekilde `Balanced` kartını seçili gösteriyordu.
- **Çözüm:**
  - **EC Senaryo Modu (`0xD3`):** Kullanıcı profil seçtiğinde manuel mod (`0x00`) atanır.
  - **Shift & Fan Modları (`0xD2` / `0xD4`):**
    - `ECO-Silent`: Shift `0xC1`, Fan `0x1D` (Sessiz akustik eğri), Güç Planı `GUID_POWER_SAVER`.
    - `Balanced`: Shift `0xC1` (veya `0xC2`), Fan `0x0D` (Otomatik eğri), Güç Planı `GUID_BALANCED`.
    - `Extreme Performance`: Shift `0xC4` (Maksimum PL1/PL2 güç bütçesi), Fan `0x0D` (Boost hazır), Güç Planı `GUID_HIGH_PERFORMANCE`.
    - `Super Battery`: Shift `0xC6` (Agresif tasarruf), Fan `0x0D`, Güç Planı `GUID_POWER_SAVER`, Ekran: 60 Hz.
  - **Ekran Yenileme Hızının Korunması ve Geri Yüklenmesi:** Başlangıçta sistemin desteklediği temel hız (örn. 240 Hz) kaydedilir. `Super Battery` modundan çıkıldığında ekran yenileme hızı otomatik olarak temel hıza geri yüklenir.
  - **Dürüst Durum Tespiti:** Tanımlı 4 profile uymayan veya MSI AI Engine tarafından yönetilen durumlarda (`0xD2` != bilinen değerler), arayüz sahte seçim yapmaz; tüm kartlar nötr kalır ve durum çubuğunda ham register bilgisi bildirilir.

---

## 2. Eski Windows WPF Proje Yapısı

```
MSICenter/
├── App.xaml / App.xaml.cs                 # Uygulama yaşam döngüsü
├── app.manifest                           # Yönetici yetkisi (requireAdministrator)
├── HardwareInterfaces.cs                  # IEcAccess, IKeyboardLightingService, IPowerSchemeManager, IDisplayRefreshRateManager
├── MsiAcpiController.cs                   # EC, Güç ve Ekran koordinatörü, profil yöneticisi
├── MainWindow.xaml / MainWindow.xaml.cs   # Modern WPF kullanıcı arayüzü ve sistem tepsisi
├── VectorControl.csproj                   # Ana proje dosyası (.NET 8 WPF)
├── README.md                              # Mimari ve teknik dokümantasyon
└── tests/
    └── VectorControl.Tests/               # Donanım sahteleme (mock) ile birim testleri (21 test)
```

---

## 3. Eski Windows WPF Derleme ve Çalıştırma

### Gereksinimler
- Windows 10 / 11 (64-bit)
- .NET 8 SDK
- `root\wmi:MSI_ACPI` erişimi için Yönetici Yetkisi (Run as Administrator)

### Derleme
```powershell
dotnet build VectorControl.csproj
```

### Testleri Çalıştırma
Donanıma herhangi bir canlı yazım yapmadan tüm durumlar izole mock sınıflarıyla test edilir:
```powershell
dotnet test tests/VectorControl.Tests/VectorControl.Tests.csproj
```

---

## 4. Bilinen Sınırlar ve Güvenlik Notları
1. **WMI İzni:** `root\wmi:MSI_ACPI` arayüzü yalnızca yönetici yetkisiyle açılabilir. Yetkisiz çalıştırmada arayüz hata durumunu açıkça raporlar.
2. **Klavye RGB:** SteelSeries Per-Key RGB donanımına doğrulanmamış USB Feature Report yazımı donanım güvenliği gerekçesiyle yapılmaz. Renk ve efekt yönetimi SteelSeries GG yazılımı üzerinden yapılmalıdır.
