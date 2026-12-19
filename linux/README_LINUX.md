# Vector Control — Linux

Bu rehber, depodaki Rust/Tauri arayüzünü ve Rust CLI aracını anlatır. EC ve UEFI erişimi yalnızca anakart modeli `MS-15M1` olarak okunursa etkinleştirilir. Anakart eşleşmesi, her BIOS/EC firmware sürümünün uyumlu olduğunu garanti etmez.

## Gereksinimler

- Linux, Rust ve Cargo; grafik arayüz için GTK 3, WebKitGTK 4.1, Ayatana AppIndicator ve librsvg geliştirme dosyaları.
- `pkexec` ve oturumda çalışan bir polkit kimlik doğrulama aracısı; ayrıca sistem tepsisi desteği olan bir masaüstü paneli.
- EC erişimi için `ec_sys`, debugfs ve uygun çekirdek/firmware desteği. GPU modu UEFI değişkenlerine erişim gerektirir.
- Güç profilleri için `powerprofilesctl`; ekran yenileme işlemleri mevcut uygulamada `xrandr` kullanır ve Wayland uyumluluğu doğrulanmamıştır.

Arch/Omarchy üzerinde gerekli paketler için örnek:

```bash
sudo pacman -S --needed base-devel rust gtk3 webkit2gtk-4.1 libayatana-appindicator librsvg polkit hyprpolkitagent
systemctl --user start hyprpolkitagent
```

`hyprpolkitagent` Hyprland için bir seçenektir; başka bir polkit aracısı zaten çalışıyorsa ayrıca gerekmez. Bu örnek aracı yalnızca mevcut oturumda başlatır. Kalıcı otomatik başlatma, oturum yöneticisinin yapılandırmasına bağlıdır. Rust mise ile yönetiliyorsa ayrıca sistem Rust paketi kurmak yerine mevcut sürümünüzü etkinleştirebilirsiniz.

Debian/Ubuntu üzerinde CI derlemesi şu geliştirme paketlerini kullanır:

```bash
sudo apt-get install build-essential libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

Ayrıca Rust/Cargo ve çalışan bir polkit aracı gerekir. Dağıtım sürümüne göre paket adları veya kullanılabilirlik değişebilir.

## Derleme ve başlatma

Depo kökünden:

```bash
cargo build --release --locked -p vc-gui -p vc-cli
./target/release/vector-control
```

Grafik arayüzünü **sudo ile başlatmayın**: pencere ve sistem tepsisi normal kullanıcı oturumunda çalışır. Uygulama, EC ve UEFI işlemleri için `pkexec` ile ayrı bir donanım yardımcısı açar ve yönetici kimlik doğrulaması ister. Yardımcı yalnız uygulamanın kullandığı EC adresleri ve GPU modu işlemlerini sunar. Yetki reddedilir veya yardımcı başlatılamazsa donanım erişimi kullanılamaz; yeniden denemek için uygulamayı kapatıp tekrar açın.

Çarpı düğmesi pencereyi gizler. Sistem tepsisi simgesine sol tıklamak veya menüden **Kontrol Panelini Aç** seçeneğini seçmek pencereyi geri getirir; menüdeki **Çıkış** uygulamayı kapatır. Tepsi desteği ve polkit aracısı olmayan oturumlarda bu akış çalışmayabilir.

Terminal sürümünün konumu `target/release/vector-control-cli` dosyasıdır. CLI doğrudan donanım erişimi kullandığı için yetki gerektirebilir:

```bash
sudo ./target/release/vector-control-cli status
sudo ./target/release/vector-control-cli profile balanced
sudo ./target/release/vector-control-cli battery 80
```

CLI diğer komutları argümansız veya geçersiz komutla çağrıldığında gösterir. GUI ve CLI derlemesi sistem geneline kurulum veya masaüstü kısayolu oluşturmaz.

## Donanım notları

Rust sürümü EC erişimi için `/sys/kernel/debug/ec/ec0/io` kullanır ve gerekirse `ec_sys write_support=1` yüklemeyi dener. İlgili register'lar profil için `0xD2`–`0xD4`, pil limiti için `0xD7`, Cooler Boost için `0x98` bit 7 (`0x80`) olarak tanımlanır. Bunlar kodun kullandığı değerlerdir; her firmware sürümünde davranışları doğrulanmış değildir.

Wayland'da tepsiye dönüş, polkit kimlik doğrulaması, ekran yenileme hızı ve gerçek donanım işlemleri bu rehberin güncellendiği sırada uçtan uca doğrulanmamıştır.

## Eski Python sürümü

`linux/install.sh`, `linux/gui.py` ve `linux/vector_control.py` eski Python sürümüne aittir; yukarıdaki Rust uygulamasını kurmaz. Kurucu Debian tabanlı sistemlerde `/opt`, `/usr/local/bin` ve `/etc` altında sistem değişiklikleri yapar. Eski sürüm, Rust sürümündeki anakart modeli doğrulamasını içermez ve donanım register davranışı farklıdır. Bu nedenle güncel Rust sürümünün kurulum adımlarıyla karıştırılmamalıdır.
