const { invoke } = window.__TAURI__.core;
const { getCurrentWindow } = window.__TAURI__.window;

const win = getCurrentWindow();
let boostOn = false;

const el = (id) => document.getElementById(id);

function hex2(v) {
  return `0x${(v & 0xff).toString(16).toUpperCase().padStart(2, "0")}`;
}

function setFooter(msg, ok = true) {
  el("footer-msg").textContent = msg;
  el("conn-dot").className = `dot ${ok ? "ok" : "err"}`;
}

function renderBattery(bat, limit) {
  const chargeW = (bat.charge_rate_mw || 0) / 1000;
  const dischargeW = (bat.discharge_rate_mw || 0) / 1000;
  const remWh = (bat.remaining_mwh || 0) / 1000;
  const fullWh = (bat.full_capacity_mwh || 0) / 1000;
  const volts = (bat.voltage_mv || 0) / 1000;

  let label = "Prizde";
  let badge = "Prizde • Bekliyor";
  let cls = "muted";
  let barColor = "var(--text-muted)";
  let watt = "0.0 W";

  switch (bat.state) {
    case "charging":
      label = "Şarj Oluyor";
      badge = chargeW > 0.1 ? `Şarj Oluyor (+${chargeW.toFixed(1)} W)` : "Şarj Oluyor";
      cls = "blue";
      barColor = "var(--accent-blue)";
      watt = chargeW > 0.1 ? `+${chargeW.toFixed(1)} W` : "0.0 W";
      break;
    case "at-threshold":
      label = "Limitte";
      badge = "Eşikte • Şarj Almıyor";
      cls = "ok";
      barColor = "var(--status-ok)";
      break;
    case "full":
      label = "Dolu";
      badge = "Dolu • Prizde";
      cls = "ok";
      barColor = "var(--status-ok)";
      break;
    case "discharging":
      label = "Pilde";
      badge = dischargeW > 0.1 ? `Deşarj (-${dischargeW.toFixed(1)} W)` : "Pilde Kullanılıyor";
      cls = "warn";
      barColor = "var(--status-warn)";
      watt = dischargeW > 0.1 ? `-${dischargeW.toFixed(1)} W` : "0.0 W";
      break;
  }

  el("bat-pct").textContent = `${bat.percent} %`;
  el("bat-dot").className = `dot ${cls}`;
  el("bat-state").textContent = label;

  const pill = el("bat-badge");
  pill.textContent = badge;
  pill.className = `status-pill ${cls === "muted" ? "" : cls}`;

  el("bar-fill").style.width = `${Math.max(0, Math.min(100, bat.percent))}%`;
  el("bar-fill").style.background = barColor;
  el("bar-marker").style.left = `${Math.max(0, Math.min(100, limit))}%`;

  if (fullWh > 0) {
    const vPart = volts > 1 ? ` • ${volts.toFixed(1)} V` : "";
    el("bat-metrics").textContent = `${bat.percent}% • ${watt} • ${remWh.toFixed(1)}/${fullWh.toFixed(1)} Wh${vPart}`;
  } else {
    el("bat-metrics").textContent = `${bat.percent}% • ${watt}`;
  }
  el("bat-limit-label").textContent = `Limit: %${limit}`;

  document.querySelectorAll(".limit-btn").forEach((btn) => {
    btn.classList.toggle("active", Number(btn.dataset.limit) === limit);
  });
}

function render(t) {
  el("hw-badge").textContent = `${t.hardware.board_model} • ${t.hardware.bios_version}`;
  el("platform-name").textContent = ` • ${t.hardware.platform}`;
  el("disp-hz").textContent = t.refresh_hz > 0 ? `${t.refresh_hz} Hz` : "-- Hz";

  el("cpu-temp").textContent = t.cpu_temp > 0 ? `${t.cpu_temp} °C` : "-- °C";
  el("cpu-rpm").textContent = t.cpu_rpm > 0 ? ` • ${t.cpu_rpm} RPM` : " • Sessiz";
  el("gpu-temp").textContent = t.gpu_temp > 0 ? `${t.gpu_temp} °C` : "-- °C";
  el("gpu-rpm").textContent = t.gpu_rpm > 0 ? ` • ${t.gpu_rpm} RPM` : " • Sessiz";

  boostOn = Boolean(t.cooler_boost);
  el("btn-boost").classList.toggle("boost-on", boostOn);
  el("boost-label").textContent = boostOn ? "Cooler Boost: AÇIK" : "Cooler Boost";

  document.querySelectorAll(".card").forEach((card) => {
    card.classList.toggle("active", card.dataset.profile === t.active_profile);
  });

  renderBattery(t.battery, t.battery_limit);

  const d7 = t.battery_limit_raw ? hex2(t.battery_limit_raw) : "--";
  el("ec-raw").textContent = `EC: 0xD2=${hex2(t.shift_raw)} 0xD4=${hex2(t.fan_raw)} 0xD7=${d7} 0x98=${hex2(t.cooler_boost_raw)}`;

  if (!t.connected) {
    setFooter(t.last_error || "Donanıma bağlanılamadı.", false);
  }
}

async function poll() {
  try {
    const t = await invoke("get_telemetry");
    render(t);
  } catch (err) {
    setFooter(String(err), false);
  }
}

document.querySelectorAll(".card").forEach((card) => {
  card.addEventListener("click", async () => {
    const profile = card.dataset.profile;
    try {
      const res = await invoke("apply_profile", { profile });
      if (res.success) {
        const warn = res.warnings.length ? ` [${res.warnings.join("; ")}]` : "";
        setFooter(`Profil uygulandı: ${profile}. ${res.actions.join(", ")}${warn}`, true);
        await poll();
      } else {
        setFooter(res.error || "Profil uygulanamadı.", false);
      }
    } catch (err) {
      setFooter(String(err), false);
    }
  });
});

document.querySelectorAll(".limit-btn").forEach((btn) => {
  btn.addEventListener("click", async () => {
    const limit = Number(btn.dataset.limit);
    try {
      const raw = await invoke("set_battery_limit", { limit });
      setFooter(`Pil şarj limiti %${limit} olarak ayarlandı (0xD7=${hex2(raw)}).`, true);
      await poll();
    } catch (err) {
      setFooter(String(err), false);
    }
  });
});

el("btn-boost").addEventListener("click", async () => {
  try {
    const raw = await invoke("set_cooler_boost", { enable: !boostOn });
    const isOn = (raw & 0x80) !== 0;
    setFooter(`Cooler Boost ${isOn ? "açıldı" : "kapatıldı"} (0x98=${hex2(raw)}).`, true);
    await poll();
  } catch (err) {
    setFooter(String(err), false);
  }
});

let currentGpuMode = null;
let pendingGpuMode = null;

const GPU_LABELS = {
  discrete: "Discrete",
  "ms-hybrid": "MSHybrid",
  integrated: "Integrated",
};

function renderGpu(g) {
  const badge = el("gpu-raw-badge");
  if (!g || !g.supported) {
    badge.textContent = "Yok";
    document.querySelectorAll(".gpu-opt").forEach((b) => b.classList.remove("active"));
    return;
  }
  currentGpuMode = g.mode;
  badge.textContent = `0x${g.raw_byte5.toString(16).toUpperCase().padStart(2, "0")}`;
  document.querySelectorAll(".gpu-opt").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.gpu === g.mode);
  });
}

async function pollGpu() {
  try {
    const g = await invoke("get_gpu_status");
    renderGpu(g);
  } catch (_) {}
}

function closeModal() {
  pendingGpuMode = null;
  el("modal-backdrop").hidden = true;
}

document.querySelectorAll(".gpu-opt").forEach((btn) => {
  btn.addEventListener("click", () => {
    const mode = btn.dataset.gpu;
    if (mode === currentGpuMode) return;
    pendingGpuMode = mode;
    el("modal-desc").textContent =
      `GPU modunu "${GPU_LABELS[mode]}" olarak ayarlamak üzeresin. Değişiklik yeniden başlatma sonrası geçerli olur.`;
    el("modal-backdrop").hidden = false;
  });
});

el("modal-cancel").addEventListener("click", closeModal);
el("modal-backdrop").addEventListener("click", (e) => {
  if (e.target === el("modal-backdrop")) closeModal();
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !el("modal-backdrop").hidden) closeModal();
});

el("modal-confirm").addEventListener("click", async () => {
  const mode = pendingGpuMode;
  closeModal();
  if (!mode) return;
  try {
    const raw5 = await invoke("set_gpu_mode", { mode });
    setFooter(
      `GPU modu ${GPU_LABELS[mode]} olarak ayarlandı (MsiDCVarData[5]=${hex2(raw5)}). Geçerli olması için yeniden başlatın.`,
      true
    );
    await pollGpu();
  } catch (err) {
    setFooter(String(err), false);
  }
});

el("btn-min").addEventListener("click", () => win.minimize());
el("btn-close").addEventListener("click", () => win.hide());

poll();
pollGpu();
setInterval(poll, 1500);
