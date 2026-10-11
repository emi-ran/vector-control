#!/usr/bin/env python3
"""
Vector Control - Linux GUI (Kali / Debian / Ubuntu)
Tkinter Dark Modern Interface for MSI Vector 16 HX
"""

import os
import sys
import tkinter as tk
from tkinter import ttk, messagebox
import threading
import time
from typing import Optional

try:
    from vector_control import MsiEcLinux, PROFILES
except ImportError:
    sys.exit("vector_control.py modülü bulunamadı.")

BG_ROOT = "#0B0B0F"
BG_CARD = "#14141C"
BG_CARD_ACTIVE = "#1A1A28"
BORDER_SUBTLE = "#2A2A38"
BORDER_ACTIVE = "#3B82F6"
TEXT_PRIMARY = "#F3F4F6"
TEXT_SECONDARY = "#9CA3AF"
TEXT_MUTED = "#6B7280"
ACCENT_BLUE = "#3B82F6"
ACCENT_GREEN = "#10B981"
ACCENT_RED = "#EF4444"

class VectorControlApp:
    def __init__(self, root: tk.Tk):
        self.root = root
        self.root.title("VECTOR CONTROL (Linux)")
        self.root.geometry("780x560")
        self.root.configure(bg=BG_ROOT)
        self.root.resizable(False, False)

        try:
            self.ec = MsiEcLinux()
        except SystemExit as e:
            messagebox.showerror("Yetki Hatası", "Donanıma erişmek için bu uygulamayı 'sudo' ile çalıştırmalısınız.\n\nÖrnek: sudo python3 gui.py")
            sys.exit(1)

        self.current_profile = None
        self.cards = {}
        self.bat_buttons = {}

        self._build_ui()
        self._start_poll()

    def _build_ui(self):
        # 1. Header
        header = tk.Frame(self.root, bg=BG_ROOT)
        header.pack(fill="x", padx=20, pady=(15, 10))

        title = tk.Label(header, text="VECTOR CONTROL", font=("DejaVu Sans", 12, "bold"), fg=TEXT_PRIMARY, bg=BG_ROOT)
        title.pack(side="left")

        board, bios = self.ec.get_hardware_info()
        badge = tk.Label(header, text=f"{board} • {bios}", font=("DejaVu Sans", 9), fg=TEXT_SECONDARY, bg="#1E1E2A", padx=8, pady=3)
        badge.pack(side="left", padx=10)

        # 2. Telemetry Strip
        tele_frame = tk.Frame(self.root, bg=BG_ROOT)
        tele_frame.pack(fill="x", padx=20, pady=5)

        self.lbl_cpu = self._create_tile(tele_frame, "İŞLEMCİ (CPU)", "-- °C", 0)
        self.lbl_gpu = self._create_tile(tele_frame, "EKRAN KARTI (GPU)", "-- °C", 1)
        self.lbl_bat = self._create_tile(tele_frame, "PİL DURUMU", "-- %", 2)
        self.btn_boost = self._create_boost_tile(tele_frame, 3)

        # 3. Profile Grid
        grid_frame = tk.Frame(self.root, bg=BG_ROOT)
        grid_frame.pack(fill="both", expand=True, padx=20, pady=10)

        grid_frame.columnconfigure(0, weight=1)
        grid_frame.columnconfigure(1, weight=1)
        grid_frame.rowconfigure(0, weight=1)
        grid_frame.rowconfigure(1, weight=1)

        self._create_card(grid_frame, "silent", "ECO-Silent", "Tam sessizlik paketi. İşlemci gücü kısılır, fanlar sessizleşir.", 0, 0)
        self._create_card(grid_frame, "balanced", "Balanced", "Standart günlük denge modu. Otomatik termal eğriler devrede.", 0, 1)
        self._create_card(grid_frame, "extreme", "Extreme Performance", "Maksimum güç limitleri (PL1/PL2). Intel & RTX tam güç.", 1, 0)
        self._create_card(grid_frame, "battery", "Super Battery", "Maksimum pil süresi. Ekran 60 Hz'e indirilir, agresif tasarruf.", 1, 1)

        # 4. Battery Limit Row
        bat_row = tk.Frame(self.root, bg=BG_CARD, padx=15, pady=10, highlightbackground=BORDER_SUBTLE, highlightthickness=1)
        bat_row.pack(fill="x", padx=20, pady=(0, 10))

        bat_info = tk.Frame(bat_row, bg=BG_CARD)
        bat_info.pack(side="left")
        tk.Label(bat_info, text="PİL ŞARJ LİMİTİ (BATTERY MASTER)", font=("DejaVu Sans", 9, "bold"), fg=TEXT_PRIMARY, bg=BG_CARD).pack(anchor="w")
        tk.Label(bat_info, text="Prizde kullanımda pilin şişmesini ve yıpranmasını önler.", font=("DejaVu Sans", 8), fg=TEXT_MUTED, bg=BG_CARD).pack(anchor="w")

        btn_box = tk.Frame(bat_row, bg=BG_CARD)
        btn_box.pack(side="right")

        for val, label in [(60, "%60 (Maks Koruma)"), (80, "%80 (Dengeli)"), (100, "%100 (Tam)")]:
            b = tk.Button(btn_box, text=label, font=("DejaVu Sans", 8, "bold"), bg="#1E1E28", fg=TEXT_SECONDARY,
                          relief="flat", bd=0, padx=10, pady=5, cursor="hand2", command=lambda v=val: self._on_set_bat(v))
            b.pack(side="left", padx=4)
            self.bat_buttons[val] = b

        # 5. Footer Status Bar
        footer = tk.Frame(self.root, bg="#0E0E14", padx=20, pady=8)
        footer.pack(fill="x", side="bottom")

        self.lbl_footer = tk.Label(footer, text="Donanım hazır.", font=("DejaVu Sans", 8), fg=ACCENT_GREEN, bg="#0E0E14")
        self.lbl_footer.pack(side="left")

        self.lbl_raw_ec = tk.Label(footer, text="EC: --", font=("DejaVu Sans", 8), fg=TEXT_MUTED, bg="#0E0E14")
        self.lbl_raw_ec.pack(side="right")

    def _create_tile(self, parent, title: str, default: str, col: int) -> tk.Label:
        f = tk.Frame(parent, bg=BG_CARD, padx=12, pady=8, highlightbackground=BORDER_SUBTLE, highlightthickness=1)
        f.grid(row=0, column=col, padx=4, sticky="nsew")
        parent.columnconfigure(col, weight=1)

        tk.Label(f, text=title, font=("DejaVu Sans", 7, "bold"), fg=TEXT_MUTED, bg=BG_CARD).pack(anchor="w")
        lbl = tk.Label(f, text=default, font=("DejaVu Sans", 11, "bold"), fg=TEXT_PRIMARY, bg=BG_CARD)
        lbl.pack(anchor="w", pady=(2, 0))
        return lbl

    def _create_boost_tile(self, parent, col: int) -> tk.Button:
        f = tk.Frame(parent, bg=BG_CARD, padx=12, pady=8, highlightbackground=BORDER_SUBTLE, highlightthickness=1)
        f.grid(row=0, column=col, padx=4, sticky="nsew")
        parent.columnconfigure(col, weight=1)

        tk.Label(f, text="COOLER BOOST", font=("DejaVu Sans", 7, "bold"), fg=TEXT_MUTED, bg=BG_CARD).pack(anchor="w")
        btn = tk.Button(f, text="KAPALI", font=("DejaVu Sans", 9, "bold"), bg="#1E1E28", fg=TEXT_SECONDARY,
                        relief="flat", bd=0, padx=8, pady=2, cursor="hand2", command=self._toggle_boost)
        btn.pack(anchor="w", pady=(2, 0))
        return btn

    def _create_card(self, parent, key: str, title: str, desc: str, r: int, c: int):
        f = tk.Frame(parent, bg=BG_CARD, padx=14, pady=12, highlightbackground=BORDER_SUBTLE, highlightthickness=1, cursor="hand2")
        f.grid(row=r, column=c, padx=5, pady=5, sticky="nsew")

        top_row = tk.Frame(f, bg=BG_CARD)
        top_row.pack(fill="x")

        lbl_title = tk.Label(top_row, text=title, font=("DejaVu Sans", 11, "bold"), fg=TEXT_PRIMARY, bg=BG_CARD)
        lbl_title.pack(side="left")

        lbl_badge = tk.Label(top_row, text="ACTIVE", font=("DejaVu Sans", 7, "bold"), fg="#FFFFFF", bg=ACCENT_BLUE, padx=5, pady=1)

        lbl_desc = tk.Label(f, text=desc, font=("DejaVu Sans", 8), fg=TEXT_SECONDARY, bg=BG_CARD, wraplength=320, justify="left")
        lbl_desc.pack(anchor="w", pady=(6, 0))

        # Click handlers
        for widget in (f, top_row, lbl_title, lbl_desc):
            widget.bind("<Button-1>", lambda e, k=key: self._on_select_profile(k))

        self.cards[key] = {
            "frame": f,
            "badge": lbl_badge,
            "widgets": [top_row, lbl_title, lbl_desc]
        }

    def _on_select_profile(self, name: str):
        try:
            self.ec.apply_profile(name)
            self._update_cards_ui(name)
            self.lbl_footer.config(text=f"Profil uygulandı: {PROFILES[name]['title']}", fg=ACCENT_GREEN)
        except Exception as ex:
            self.lbl_footer.config(text=f"Hata: {ex}", fg=ACCENT_RED)

    def _on_set_bat(self, limit: int):
        try:
            self.ec.set_battery_limit(limit)
            self._highlight_bat_button(limit)
            self.lbl_footer.config(text=f"Pil limiti %{limit} olarak ayarlandı (EC 0xD7).", fg=ACCENT_GREEN)
        except Exception as ex:
            self.lbl_footer.config(text=f"Hata: {ex}", fg=ACCENT_RED)

    def _toggle_boost(self):
        curr = self.ec.get_cooler_boost()
        new_state = not curr
        self.ec.set_cooler_boost(new_state)
        self._update_boost_ui(new_state)

    def _update_boost_ui(self, enabled: bool):
        if enabled:
            self.btn_boost.config(text="AÇIK (TAM DEVİR)", bg=ACCENT_RED, fg="#FFFFFF")
        else:
            self.btn_boost.config(text="KAPALI", bg="#1E1E28", fg=TEXT_SECONDARY)

    def _highlight_bat_button(self, limit: int):
        for val, btn in self.bat_buttons.items():
            if val == limit:
                btn.config(bg="#1E293B", fg="#FFFFFF", highlightbackground=ACCENT_BLUE, highlightthickness=1)
            else:
                btn.config(bg="#1E1E28", fg=TEXT_SECONDARY, highlightthickness=0)

    def _update_cards_ui(self, active_key: Optional[str]):
        self.current_profile = active_key
        for key, data in self.cards.items():
            f = data["frame"]
            badge = data["badge"]
            if key == active_key:
                f.config(highlightbackground=BORDER_ACTIVE, highlightthickness=1, bg=BG_CARD_ACTIVE)
                badge.pack(side="right")
                for w in data["widgets"]:
                    w.config(bg=BG_CARD_ACTIVE)
            else:
                f.config(highlightbackground=BORDER_SUBTLE, highlightthickness=1, bg=BG_CARD)
                badge.pack_forget()
                for w in data["widgets"]:
                    w.config(bg=BG_CARD)

    def _start_poll(self):
        def loop():
            while True:
                try:
                    t = self.ec.get_telemetry()
                    self.root.after(0, self._render_telemetry, t)
                except:
                    pass
                time.sleep(1.5)

        t = threading.Thread(target=loop, daemon=True)
        t.start()

    def _render_telemetry(self, t: dict):
        self.lbl_cpu.config(text=f"{t['cpu_temp']} °C  •  {t['cpu_rpm']} RPM")
        self.lbl_gpu.config(text=f"{t['gpu_temp']} °C  •  {t['gpu_rpm']} RPM")
        bat_str = f"{t['battery_percent']} %  •  {'Prizde' if t['is_charging'] else 'Pilde'}"
        self.lbl_bat.config(text=bat_str)

        self._update_boost_ui(t["cooler_boost"])
        self._highlight_bat_button(t["battery_limit"])

        if t["active_profile"] != self.current_profile:
            self._update_cards_ui(t["active_profile"])

        d7_hex = "BC" if t["battery_limit"] == 60 else "D0" if t["battery_limit"] == 80 else "E4"
        self.lbl_raw_ec.config(text=f"EC: 0xD2=0x{t['shift_raw']:02X}  0xD4=0x{t['fan_raw']:02X}  0xD7=0x{d7_hex}")


def main():
    root = tk.Tk()
    app = VectorControlApp(root)
    root.mainloop()

if __name__ == "__main__":
    main()
