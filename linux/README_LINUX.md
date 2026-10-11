# Vector Control - Linux Sürümü (Kali Linux / Debian / Ubuntu)

MSI Vector 16 HX (MS-15M1 / E15M1IMS) ve benzeri 13./14. Nesil MSI laptoplar için geliştirilmiş, **resmi MSI Center gereksinimini tamamen ortadan kaldıran** yerel Linux yönetim aracı.

---

## 🚀 Özellikler

- **MSI Center Bağımsızlığı:** Linux üzerinde hiçbir resmi MSI yazılımı olmamasına rağmen donanımı tam kapasite yönetir.
- **Canlı Donanım Telemetrisi:** CPU & GPU gerçek sıcaklıkları, fan devirleri (RPM), pil şarj durumu.
- **Performans Profilleri:**
  - `extreme` (0xC4): Maksimum PL1/PL2 güç bütçesi, dinamik auto boost fan.
  - `balanced` (0xC1): Günlük denge, otomatik termal eğri, frekans ölçekleme.
  - `silent` (0xC2): Kısıtlı güç bütçesi, fısıltı sessizliğinde akustik eğri.
  - `battery` (0xC6): Agresif tasarruf modu + ekranı 60 Hz'e sabitleme.
- **Pil Şarj Koruma Limiti (Battery Master):**
  - `%60` (Maksimum koruma / Prizde sürekli kullanım)
  - `%80` (Dengeli)
  - `%100` (Tam kapasite)
- **Cooler Boost Desteği:** Tek komutla fanları %100 tam devire kilitleme.
- **Çift Arayüz:** Hem terminal severler için renkli **CLI**, hem de masaüstü için koyu temalı **GUI**.

---

## 🛠️ Kurulum (Kali Linux / Debian / Ubuntu)

Linux terminalinizi açın ve bu klasörün içine girip tek komutla kurun:

```bash
cd linux/
sudo chmod +x install.sh
sudo ./install.sh
```

Kurulum betiği şunları otomatik olarak yapar:
1. Gerekli kütüphaneleri (`python3-tk`, `x11-xserver-utils`, `power-profiles-daemon`) yükler.
2. Çekirdeğin EC okuma/yazma modülünü (`ec_sys write_support=1`) yapılandırır ve açılışa ekler.
3. `/usr/local/bin/vector-control` ve `vector-control-gui` komutlarını global olarak sisteme tanıtır.
4. Kali uygulama menüsüne "Vector Control" simgesini ekler.

---

## 💻 Kullanım Rehberi

### 1. Terminal (CLI) Kullanımı

#### Mevcut Durumu Görme
```bash
sudo vector-control status
```

#### Canlı İzleme (1 saniyelik aralıklarla otomatik tazelenen panel)
```bash
sudo vector-control watch
```

#### Profil Değiştirme
```bash
sudo vector-control profile extreme    # Tam Güç (0xC4)
sudo vector-control profile balanced   # Dengeli (0xC1)
sudo vector-control profile silent     # Sessiz (0xC2)
sudo vector-control profile battery    # Pil Tasarrufu + 60 Hz
```

#### Pil Şarj Eşiğini Ayarlama
```bash
sudo vector-control battery 60         # Pili %60'ta durdurur
sudo vector-control battery 80         # Pili %80'de durdurur
sudo vector-control battery 100        # Pili %100'e kadar doldurur
```

#### Cooler Boost (Maksimum Fan Devri)
```bash
sudo vector-control boost on           # Fanları tam devire çıkarır
sudo vector-control boost off          # Normale döndürür
```

---

### 2. Grafik Arayüzü (GUI) Başlatma

Masaüstünde koyu temalı pencereyi açmak için:
```bash
vector-control-gui
```
*(veya Kali Uygulama Menüsü > Ayarlar / Sistem > **Vector Control** simgesine tıklayın)*

---

## 🔬 Donanım ve Çekirdek Notları

- **EC Yolu:** Linux çekirdeğinde donanıma `/sys/kernel/debug/ec/ec0/io` dosyası üzerinden doğrudan erişilir (`debugfs`).
- **Register Eşleşmesi:**
  - `0xD2`: Shift Modu (`0xC4` Extreme, `0xC1` Balanced, `0xC2` Silent, `0xC6` Super Battery)
  - `0xD4`: Fan Eğrisi Modu (`0x0D` Otomatik)
  - `0xD7`: Pil Limiti (`0xBC`=%60, `0xD0`=%80, `0xE4`=%100)
  - `0x98`: Cooler Boost (`0x02` Açık, `0x00` Kapalı)
- **Linux Avantajı:** Windows'un aksine Linux'ta arka planda register'ları zorla ezen MSI Center servisleri bulunmadığı için atadığınız tüm profiller ve pil sınırları donanımda kusursuz şekilde sabit kalır.
