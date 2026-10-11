#!/bin/bash
# Vector Control - Kali Linux / Debian 1-Click Installer
# Usage: sudo ./install.sh

set -e

if [ "$EUID" -ne 0 ]; then
  echo -e "\033[91m[HATA]\033[0m Kurulum için lütfen root (sudo) yetkisiyle çalıştırın: sudo ./install.sh"
  exit 1
fi

echo -e "\033[96m=====================================================\033[0m"
echo -e "\033[96m  Vector Control - Kali Linux Kurulumu Başlatılıyor   \033[0m"
echo -e "\033[96m=====================================================\033[0m"

# 1. Gerekli Python ve Çekirdek Paketlerini Kontrol Et
echo -e "\n\033[93m[1/5]\033[0m Bağımlılıklar kontrol ediliyor..."
apt-get update -qq
apt-get install -y -qq python3 python3-tk x11-xserver-utils power-profiles-daemon > /dev/null 2>&1 || true

# 2. ec_sys Modülünü Otomatik Başlatma Konfigürasyonu
echo -e "\033[93m[2/5]\033[0m Çekirdek ec_sys modülü yapılandırılıyor..."
cat << 'EOF' > /etc/modprobe.d/msi_ec_sys.conf
options ec_sys write_support=1
EOF

# Modülü hemen yükle
modprobe ec_sys write_support=1 || true

# Sistem başlangıcında otomatik yüklenmesi için /etc/modules'a ekle
if ! grep -q "^ec_sys" /etc/modules 2>/dev/null; then
    echo "ec_sys" >> /etc/modules
fi

# 3. Dosyaları /opt/vector-control Altına Kopyala
echo -e "\033[93m[3/5]\033[0m Uygulama dosyaları /opt/vector-control dizinine kuruluyor..."
INSTALL_DIR="/opt/vector-control"
mkdir -p "$INSTALL_DIR"
cp vector_control.py "$INSTALL_DIR/"
cp gui.py "$INSTALL_DIR/"
chmod +x "$INSTALL_DIR/vector_control.py"
chmod +x "$INSTALL_DIR/gui.py"

# 4. Global Komut Kısayolları (CLI & GUI)
echo -e "\033[93m[4/5]\033[0m Global komutlar (/usr/local/bin) oluşturuluyor..."

cat << 'EOF' > /usr/local/bin/vector-control
#!/bin/bash
exec /usr/bin/python3 /opt/vector-control/vector_control.py "$@"
EOF
chmod +x /usr/local/bin/vector-control

cat << 'EOF' > /usr/local/bin/vector-control-gui
#!/bin/bash
if [ "$EUID" -ne 0 ]; then
    exec pkexec /usr/bin/python3 /opt/vector-control/gui.py "$@"
else
    exec /usr/bin/python3 /opt/vector-control/gui.py "$@"
fi
EOF
chmod +x /usr/local/bin/vector-control-gui

# 5. Masaüstü Kısayolu (.desktop) Oluştur
echo -e "\033[93m[5/5]\033[0m Kali Uygulama Menüsü kısayolu oluşturuluyor..."
cat << 'EOF' > /usr/share/applications/vector-control.desktop
[Desktop Entry]
Name=Vector Control
Comment=MSI Vector 16 HX Donanım Yönetim Aracı
Exec=vector-control-gui
Icon=utilities-system-monitor
Terminal=false
Type=Application
Categories=Settings;System;HardwareSettings;
Keywords=MSI;Fan;EC;Performance;Battery;
EOF

echo -e "\n\033[92m[BAŞARILI] Kurulum tamamlandı!\033[0m"
echo -e "Kullanım:"
echo -e "  \033[1mTerminalden CLI:\033[0m      sudo vector-control status"
echo -e "  \033[1mCanlı Monitör:\033[0m       sudo vector-control watch"
echo -e "  \033[1mProfil Değiştir:\033[0m     sudo vector-control profile [extreme|balanced|silent|battery]"
echo -e "  \033[1mPil Limiti:\033[0m          sudo vector-control battery [60|80|100]"
echo -e "  \033[1mCooler Boost:\033[0m        sudo vector-control boost [on|off]"
echo -e "  \033[1mGrafik Arayüz (GUI):\033[0m  vector-control-gui (veya Kali uygulama menüsünden)\n"
