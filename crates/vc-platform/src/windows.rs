use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};
use vc_core::models::PowerKey;
use vc_core::{BatteryProvider, BatteryTelemetry, DisplayManager, EcBackend, HardwareInfo, PowerManager, VcError};
use windows::core::{BSTR, GUID, PCWSTR};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsW, EnumDisplaySettingsW, CDS_UPDATEREGISTRY, DEVMODEW,
    DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayCreateVector, SafeArrayGetElement, SafeArrayUnaccessData,
};
use windows::Win32::System::Power::PowerSetActiveScheme;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VariantClear, VARIANT, VT_ARRAY, VT_UI1, VT_UNKNOWN};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
};

const GUID_HIGH_PERFORMANCE: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
const GUID_BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260f2e0);
const GUID_POWER_SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);

fn ensure_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn connect_wmi(namespace: &str) -> Result<IWbemServices, VcError> {
    ensure_com();
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| VcError::Io(format!("WMI locator oluşturulamadı: {e}")))?;

        let ns = BSTR::from(namespace);
        let services = locator
            .ConnectServer(&ns, &BSTR::default(), &BSTR::default(), &BSTR::default(), 0, &BSTR::default(), None)
            .map_err(|e| {
                if e.code().0 as u32 == 0x80041003 {
                    VcError::PermissionDenied("Yönetici yetkisi gerekiyor (Run as Administrator).".into())
                } else {
                    VcError::Io(format!("{namespace} bağlantısı başarısız: {e}"))
                }
            })?;

        let _ = CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );

        Ok(services)
    }
}

fn query_first_object(services: &IWbemServices, wql: &str) -> Result<IWbemClassObject, VcError> {
    unsafe {
        let lang = BSTR::from("WQL");
        let query = BSTR::from(wql);
        let enumerator = services
            .ExecQuery(
                &lang,
                &query,
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .map_err(|e| VcError::Io(format!("WMI sorgusu başarısız ({wql}): {e}")))?;

        let mut objs = [None];
        let mut returned = 0u32;
        enumerator
            .Next(WBEM_INFINITE, &mut objs, &mut returned)
            .ok()
            .map_err(|e| VcError::Io(format!("WMI sonuç okunamadı: {e}")))?;

        if returned == 0 {
            return Err(VcError::Io(format!("WMI nesnesi bulunamadı: {wql}")));
        }

        objs[0].take().ok_or_else(|| VcError::Io("Boş WMI nesnesi.".into()))
    }
}

fn get_string_prop(obj: &IWbemClassObject, name: &str) -> Option<String> {
    unsafe {
        let key = BSTR::from(name);
        let mut var = VARIANT::default();
        if obj.Get(&key, 0, &mut var, None, None).is_ok() {
            let s = variant_to_string(&var);
            let _ = VariantClear(&mut var);
            return s;
        }
        None
    }
}

fn variant_to_string(var: &VARIANT) -> Option<String> {
    unsafe {
        let vt = var.Anonymous.Anonymous.vt.0;
        if vt == 8 {
            let bstr = &var.Anonymous.Anonymous.Anonymous.bstrVal;
            let s = bstr.to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }
}

fn get_bool_prop(obj: &IWbemClassObject, name: &str) -> bool {
    unsafe {
        let key = BSTR::from(name);
        let mut var = VARIANT::default();
        let mut out = false;
        if obj.Get(&key, 0, &mut var, None, None).is_ok() {
            if var.Anonymous.Anonymous.vt.0 == 11 {
                out = var.Anonymous.Anonymous.Anonymous.boolVal.as_bool();
            }
            let _ = VariantClear(&mut var);
        }
        out
    }
}

fn get_u32_prop(obj: &IWbemClassObject, name: &str) -> u32 {
    unsafe {
        let key = BSTR::from(name);
        let mut var = VARIANT::default();
        let mut out = 0u32;
        if obj.Get(&key, 0, &mut var, None, None).is_ok() {
            let vt = var.Anonymous.Anonymous.vt.0;
            out = match vt {
                19 => var.Anonymous.Anonymous.Anonymous.ulVal,
                3 => {
                    let v = var.Anonymous.Anonymous.Anonymous.lVal;
                    if v > 0 { v as u32 } else { 0 }
                }
                18 => var.Anonymous.Anonymous.Anonymous.uiVal as u32,
                17 => var.Anonymous.Anonymous.Anonymous.bVal as u32,
                21 => {
                    let v = var.Anonymous.Anonymous.Anonymous.ullVal;
                    if v <= u32::MAX as u64 { v as u32 } else { 0 }
                }
                _ => 0,
            };
            let _ = VariantClear(&mut var);
        }
        out
    }
}

fn make_package_variant(bytes: &[u8; 32], pkg_class: &IWbemClassObject) -> Result<VARIANT, VcError> {
    unsafe {
        let pkg = pkg_class
            .SpawnInstance(0)
            .map_err(|e| VcError::Io(format!("Package_32 örneği oluşturulamadı: {e}")))?;

        let sa = SafeArrayCreateVector(VT_UI1, 0, 32);
        if sa.is_null() {
            return Err(VcError::Io("SAFEARRAY oluşturulamadı.".into()));
        }

        let mut ptr_data: *mut c_void = ptr::null_mut();
        SafeArrayAccessData(sa, &mut ptr_data)
            .map_err(|e| VcError::Io(format!("SAFEARRAY kilitlenemedi: {e}")))?;
        ptr::copy_nonoverlapping(bytes.as_ptr(), ptr_data as *mut u8, 32);
        let _ = SafeArrayUnaccessData(sa);

        let mut bytes_var = VARIANT::default();
        (*bytes_var.Anonymous.Anonymous).vt = VT_ARRAY | VT_UI1;
        (*bytes_var.Anonymous.Anonymous).Anonymous.parray = sa;

        let prop_bytes = BSTR::from("Bytes");
        pkg.Put(&prop_bytes, 0, &bytes_var, 0)
            .map_err(|e| VcError::Io(format!("Package_32.Bytes yazılamadı: {e}")))?;
        let _ = VariantClear(&mut bytes_var);

        let mut obj_var = VARIANT::default();
        (*obj_var.Anonymous.Anonymous).vt = VT_UNKNOWN;
        (*obj_var.Anonymous.Anonymous).Anonymous.punkVal = std::mem::ManuallyDrop::new(Some(
            windows::core::Interface::cast(&pkg)
                .map_err(|e| VcError::Io(format!("IUnknown cast başarısız: {e}")))?,
        ));
        Ok(obj_var)
    }
}

fn read_byte_from_package_variant(var: &VARIANT, index: i32) -> Result<u8, VcError> {
    unsafe {
        let unk = (*var.Anonymous.Anonymous)
            .Anonymous
            .punkVal
            .as_ref()
            .ok_or_else(|| VcError::Io("Çıktı Package_32 boş.".into()))?;
        let obj: IWbemClassObject = windows::core::Interface::cast(unk)
            .map_err(|e| VcError::Io(format!("Package_32 cast başarısız: {e}")))?;

        let prop_bytes = BSTR::from("Bytes");
        let mut bytes_var = VARIANT::default();
        obj.Get(&prop_bytes, 0, &mut bytes_var, None, None)
            .map_err(|e| VcError::Io(format!("Package_32.Bytes okunamadı: {e}")))?;

        let sa = (*bytes_var.Anonymous.Anonymous).Anonymous.parray;
        if sa.is_null() {
            let _ = VariantClear(&mut bytes_var);
            return Err(VcError::Io("Dönen Bytes dizisi boş.".into()));
        }

        let mut val: u8 = 0;
        let idx = index;
        let res = SafeArrayGetElement(sa, &idx, &mut val as *mut u8 as *mut c_void);
        let _ = VariantClear(&mut bytes_var);
        res.map_err(|e| VcError::Io(format!("Bytes[{index}] okunamadı: {e}")))?;
        Ok(val)
    }
}

pub struct WmiEcBackend {
    services: Option<IWbemServices>,
    acpi_path: Option<BSTR>,
    acpi_class: Option<IWbemClassObject>,
    pkg_class: Option<IWbemClassObject>,
    info: HardwareInfo,
}

unsafe impl Send for WmiEcBackend {}
unsafe impl Sync for WmiEcBackend {}

impl WmiEcBackend {
    pub fn new() -> Self {
        let mut info = HardwareInfo {
            board_model: "Unknown".into(),
            bios_version: "Unknown".into(),
            platform: "windows".into(),
        };

        if let Ok(cimv2) = connect_wmi(r"root\cimv2") {
            if let Ok(board) = query_first_object(&cimv2, "SELECT Product FROM Win32_BaseBoard") {
                if let Some(p) = get_string_prop(&board, "Product") {
                    info.board_model = p;
                }
            }
            if let Ok(bios) = query_first_object(&cimv2, "SELECT SMBIOSBIOSVersion FROM Win32_BIOS") {
                if let Some(v) = get_string_prop(&bios, "SMBIOSBIOSVersion") {
                    info.bios_version = v;
                }
            }
        }

        Self {
            services: None,
            acpi_path: None,
            acpi_class: None,
            pkg_class: None,
            info,
        }
    }
}

impl Default for WmiEcBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl EcBackend for WmiEcBackend {
    fn connect(&mut self) -> Result<(), VcError> {
        crate::ensure_supported_board(&self.info.board_model)?;
        let services = connect_wmi(r"root\wmi")?;
        let acpi_obj = query_first_object(&services, "SELECT * FROM MSI_ACPI")?;
        let path_str = get_string_prop(&acpi_obj, "__RELPATH")
            .ok_or_else(|| VcError::Io("MSI_ACPI __RELPATH alınamadı.".into()))?;

        unsafe {
            let mut acpi_class = None;
            services
                .GetObject(&BSTR::from("MSI_ACPI"), Default::default(), None, Some(&mut acpi_class), None)
                .map_err(|e| VcError::Io(format!("MSI_ACPI sınıfı alınamadı: {e}")))?;

            let mut pkg_class = None;
            services
                .GetObject(&BSTR::from("Package_32"), Default::default(), None, Some(&mut pkg_class), None)
                .map_err(|e| VcError::Io(format!("Package_32 sınıfı alınamadı: {e}")))?;

            self.services = Some(services);
            self.acpi_path = Some(BSTR::from(path_str));
            self.acpi_class = acpi_class;
            self.pkg_class = pkg_class;
        }
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.services.is_some()
            && self.acpi_path.is_some()
            && self.acpi_class.is_some()
            && self.pkg_class.is_some()
    }

    fn hardware_info(&self) -> HardwareInfo {
        self.info.clone()
    }

    fn read_byte(&mut self, addr: u8) -> Result<u8, VcError> {
        crate::ensure_supported_board(&self.info.board_model)?;
        let services = self.services.as_ref().ok_or_else(|| VcError::Io("Bağlı değil.".into()))?;
        let acpi_path = self.acpi_path.as_ref().ok_or_else(|| VcError::Io("ACPI yolu yok.".into()))?;
        let acpi_class = self.acpi_class.as_ref().ok_or_else(|| VcError::Io("ACPI sınıfı yok.".into()))?;
        let pkg_class = self.pkg_class.as_ref().ok_or_else(|| VcError::Io("Package_32 yok.".into()))?;

        let mut payload = [0u8; 32];
        payload[0] = addr;
        let pkg_var = make_package_variant(&payload, pkg_class)?;

        unsafe {
            let method = BSTR::from("Get_Data");
            let mut in_params_def = None;
            acpi_class
                .GetMethod(&method, 0, &mut in_params_def, ptr::null_mut())
                .map_err(|e| VcError::Io(format!("Get_Data metodu alınamadı: {e}")))?;

            let in_params = in_params_def
                .ok_or_else(|| VcError::Io("Get_Data inParams boş.".into()))?
                .SpawnInstance(0)
                .map_err(|e| VcError::Io(format!("Get_Data SpawnInstance hatası: {e}")))?;

            let data_name = BSTR::from("Data");
            in_params
                .Put(&data_name, 0, &pkg_var, 0)
                .map_err(|e| VcError::Io(format!("Get_Data Data yazılamadı: {e}")))?;

            let mut out_params = None;
            services
                .ExecMethod(acpi_path, &method, Default::default(), None, &in_params, Some(&mut out_params), None)
                .map_err(|e| {
                    if e.code().0 as u32 == 0x80041003 {
                        VcError::PermissionDenied("EC okumak için yönetici yetkisi gerekiyor.".into())
                    } else {
                        VcError::Io(format!("Get_Data(0x{addr:02X}) hatası: {e}"))
                    }
                })?;

            let out_obj = out_params.ok_or_else(|| VcError::Io("Get_Data çıktısı boş.".into()))?;
            let mut out_data = VARIANT::default();
            out_obj
                .Get(&data_name, 0, &mut out_data, None, None)
                .map_err(|e| VcError::Io(format!("Get_Data çıktısı okunamadı: {e}")))?;

            let val = read_byte_from_package_variant(&out_data, 1);
            let _ = VariantClear(&mut out_data);
            val
        }
    }

    fn write_byte(&mut self, addr: u8, value: u8) -> Result<(), VcError> {
        crate::ensure_supported_board(&self.info.board_model)?;
        let services = self.services.as_ref().ok_or_else(|| VcError::Io("Bağlı değil.".into()))?;
        let acpi_path = self.acpi_path.as_ref().ok_or_else(|| VcError::Io("ACPI yolu yok.".into()))?;
        let acpi_class = self.acpi_class.as_ref().ok_or_else(|| VcError::Io("ACPI sınıfı yok.".into()))?;
        let pkg_class = self.pkg_class.as_ref().ok_or_else(|| VcError::Io("Package_32 yok.".into()))?;

        let mut payload = [0u8; 32];
        payload[0] = addr;
        payload[1] = value;
        let pkg_var = make_package_variant(&payload, pkg_class)?;

        unsafe {
            let method = BSTR::from("Set_Data");
            let mut in_params_def = None;
            acpi_class
                .GetMethod(&method, 0, &mut in_params_def, ptr::null_mut())
                .map_err(|e| VcError::Io(format!("Set_Data metodu alınamadı: {e}")))?;

            let in_params = in_params_def
                .ok_or_else(|| VcError::Io("Set_Data inParams boş.".into()))?
                .SpawnInstance(0)
                .map_err(|e| VcError::Io(format!("Set_Data SpawnInstance hatası: {e}")))?;

            let data_name = BSTR::from("Data");
            in_params
                .Put(&data_name, 0, &pkg_var, 0)
                .map_err(|e| VcError::Io(format!("Set_Data Data yazılamadı: {e}")))?;

            services
                .ExecMethod(acpi_path, &method, Default::default(), None, &in_params, None, None)
                .map_err(|e| {
                    if e.code().0 as u32 == 0x80041003 {
                        VcError::PermissionDenied("EC yazmak için yönetici yetkisi gerekiyor.".into())
                    } else {
                        VcError::Io(format!("Set_Data(0x{addr:02X}, 0x{value:02X}) hatası: {e}"))
                    }
                })?;
        }
        Ok(())
    }
}

pub struct WmiBatteryProvider {
    services: Option<IWbemServices>,
    full_capacity_mwh: u32,
    last_cap_read: Instant,
}

unsafe impl Send for WmiBatteryProvider {}
unsafe impl Sync for WmiBatteryProvider {}

impl WmiBatteryProvider {
    pub fn new() -> Self {
        Self {
            services: None,
            full_capacity_mwh: 0,
            last_cap_read: Instant::now() - Duration::from_secs(60),
        }
    }
}

impl Default for WmiBatteryProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl BatteryProvider for WmiBatteryProvider {
    fn read_battery(&mut self) -> BatteryTelemetry {
        if self.services.is_none() {
            self.services = connect_wmi(r"root\wmi").ok();
        }
        let Some(services) = self.services.as_ref() else {
            return BatteryTelemetry::default();
        };

        let status_obj = match query_first_object(
            services,
            "SELECT PowerOnline, Charging, Discharging, ChargeRate, DischargeRate, RemainingCapacity, Voltage FROM BatteryStatus",
        ) {
            Ok(o) => o,
            Err(_) => return BatteryTelemetry::default(),
        };

        if self.full_capacity_mwh == 0 || self.last_cap_read.elapsed() > Duration::from_secs(30) {
            if let Ok(cap_obj) = query_first_object(services, "SELECT FullChargedCapacity FROM BatteryFullChargedCapacity") {
                let cap = get_u32_prop(&cap_obj, "FullChargedCapacity");
                if cap > 0 {
                    self.full_capacity_mwh = cap;
                    self.last_cap_read = Instant::now();
                }
            }
        }

        BatteryTelemetry {
            available: true,
            percent: 0,
            power_online: get_bool_prop(&status_obj, "PowerOnline"),
            charging: get_bool_prop(&status_obj, "Charging"),
            discharging: get_bool_prop(&status_obj, "Discharging"),
            charge_rate_mw: get_u32_prop(&status_obj, "ChargeRate"),
            discharge_rate_mw: get_u32_prop(&status_obj, "DischargeRate"),
            remaining_mwh: get_u32_prop(&status_obj, "RemainingCapacity"),
            full_capacity_mwh: self.full_capacity_mwh,
            voltage_mv: get_u32_prop(&status_obj, "Voltage"),
            state: Default::default(),
        }
    }
}

pub struct WindowsPowerManager;

impl PowerManager for WindowsPowerManager {
    fn set_power_profile(&mut self, key: PowerKey) -> Result<String, VcError> {
        let (guid, label) = match key {
            PowerKey::PowerSaver => (GUID_POWER_SAVER, "Power Saver"),
            PowerKey::Balanced => (GUID_BALANCED, "Balanced"),
            PowerKey::Performance => (GUID_HIGH_PERFORMANCE, "High Performance"),
        };

        let code = unsafe { PowerSetActiveScheme(None, Some(&guid)) };
        if code.0 == 0 {
            Ok(label.into())
        } else {
            Err(VcError::Unsupported(format!(
                "Windows güç planı '{label}' ayarlanamadı (Win32 hata 0x{:X})",
                code.0
            )))
        }
    }
}

pub struct WindowsDisplayManager {
    baseline: u32,
}

impl WindowsDisplayManager {
    pub fn new() -> Self {
        let mut hz = Self::query_current_hz();
        if hz <= 60 {
            let max_hz = Self::detect_max_hz();
            if max_hz > hz {
                hz = max_hz;
            }
        }
        Self { baseline: hz }
    }

    fn query_current_hz() -> u32 {
        unsafe {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
                dm.dmDisplayFrequency
            } else {
                0
            }
        }
    }

    fn detect_max_hz() -> u32 {
        let mut max_hz = 60u32;
        unsafe {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let mut i = 0u32;
            while EnumDisplaySettingsW(PCWSTR::null(), ENUM_DISPLAY_SETTINGS_MODE(i), &mut dm).as_bool() {
                if dm.dmDisplayFrequency > max_hz {
                    max_hz = dm.dmDisplayFrequency;
                }
                i += 1;
            }
        }
        max_hz
    }
}

impl Default for WindowsDisplayManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayManager for WindowsDisplayManager {
    fn current_hz(&self) -> u32 {
        Self::query_current_hz()
    }

    fn baseline_hz(&self) -> u32 {
        self.baseline
    }

    fn set_hz(&mut self, hz: u32) -> Result<(), VcError> {
        if hz == 0 {
            return Ok(());
        }
        unsafe {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if !EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
                return Err(VcError::Io("Mevcut ekran ayarları okunamadı.".into()));
            }
            if dm.dmDisplayFrequency == hz {
                return Ok(());
            }
            dm.dmDisplayFrequency = hz;
            dm.dmFields = DM_DISPLAYFREQUENCY;
            let res = ChangeDisplaySettingsW(Some(&dm), CDS_UPDATEREGISTRY);
            if res == DISP_CHANGE_SUCCESSFUL {
                Ok(())
            } else {
                Err(VcError::Io(format!(
                    "Ekran {hz} Hz yapılamadı (Win32 kod: {}).",
                    res.0
                )))
            }
        }
    }

    fn restore_baseline(&mut self) -> Result<Option<u32>, VcError> {
        if self.baseline <= 60 {
            return Ok(None);
        }
        let cur = self.current_hz();
        if cur == self.baseline {
            return Ok(None);
        }
        self.set_hz(self.baseline)?;
        Ok(Some(self.baseline))
    }
}

/// Read-only access to MSI's UEFI variable `MsiDCVarData` ({DD96BAAF-145E-4F56-B1CF-193256298E99}).
pub fn read_uefi_gpu_var() -> Result<(Vec<u8>, u32), VcError> {
    crate::ensure_supported_board(&WmiEcBackend::new().info.board_model)?;
    use std::ffi::CString;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Luid {
        low_part: u32,
        high_part: i32,
    }

    #[repr(C)]
    struct LuidAndAttributes {
        luid: Luid,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenPrivileges {
        privilege_count: u32,
        privileges: [LuidAndAttributes; 1],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(h: *mut c_void) -> i32;
        fn GetLastError() -> u32;
        fn GetFirmwareEnvironmentVariableExA(
            lp_name: *const u8,
            lp_guid: *const u8,
            p_buffer: *mut c_void,
            n_size: u32,
            pdw_attributes: *mut u32,
        ) -> u32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: *mut c_void, desired_access: u32, token: *mut *mut c_void) -> i32;
        fn LookupPrivilegeValueA(system_name: *const u8, name: *const u8, luid: *mut Luid) -> i32;
        fn AdjustTokenPrivileges(
            token: *mut c_void,
            disable_all: i32,
            new_state: *const TokenPrivileges,
            buffer_len: u32,
            prev_state: *mut c_void,
            return_len: *mut u32,
        ) -> i32;
    }

    const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
    const TOKEN_QUERY: u32 = 0x0008;
    const SE_PRIVILEGE_ENABLED: u32 = 0x0002;

    unsafe {
        let mut token: *mut c_void = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return Err(VcError::PermissionDenied("OpenProcessToken başarısız (yönetici izni gerekli).".into()));
        }

        let priv_name = CString::new("SeSystemEnvironmentPrivilege").unwrap();
        let mut luid = Luid { low_part: 0, high_part: 0 };
        let ok_lookup = LookupPrivilegeValueA(ptr::null(), priv_name.as_ptr() as *const u8, &mut luid);
        if ok_lookup != 0 {
            let tp = TokenPrivileges {
                privilege_count: 1,
                privileges: [LuidAndAttributes {
                    luid,
                    attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            let _ = AdjustTokenPrivileges(token, 0, &tp, 0, ptr::null_mut(), ptr::null_mut());
        }
        let _ = CloseHandle(token);

        let name = CString::new("MsiDCVarData").unwrap();
        let guid = CString::new("{DD96BAAF-145E-4F56-B1CF-193256298E99}").unwrap();
        let mut buf = vec![0u8; 4096];
        let mut attrs = 0u32;
        let len = GetFirmwareEnvironmentVariableExA(
            name.as_ptr() as *const u8,
            guid.as_ptr() as *const u8,
            buf.as_mut_ptr() as *mut c_void,
            buf.len() as u32,
            &mut attrs,
        );
        if len == 0 {
            let err = GetLastError();
            return Err(VcError::Io(format!("MsiDCVarData okunamadı (Win32 hata: {err}). Yönetici olarak çalıştırın.")));
        }
        buf.truncate(len as usize);
        Ok((buf, attrs))
    }
}

/// Safely updates bits 1:0 of offset 5 in `MsiDCVarData` while preserving all other bytes & attributes.
pub fn write_uefi_gpu_var(mode: vc_core::GpuMode) -> Result<u8, VcError> {
    crate::ensure_supported_board(&WmiEcBackend::new().info.board_model)?;
    use std::ffi::CString;
    use vc_core::apply_gpu_mode_byte;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLastError() -> u32;
        fn SetFirmwareEnvironmentVariableExA(
            lp_name: *const u8,
            lp_guid: *const u8,
            p_buffer: *const c_void,
            n_size: u32,
            dw_attributes: u32,
        ) -> i32;
    }

    let (mut buf, attrs) = read_uefi_gpu_var()?;
    if buf.len() < 6 {
        return Err(VcError::Io("MsiDCVarData beklenenden kısa (<6 byte).".into()));
    }
    let expected = apply_gpu_mode_byte(&mut buf, mode)
        .ok_or_else(|| VcError::Io("Offset 5 güncellenemedi.".into()))?;

    unsafe {
        let name = CString::new("MsiDCVarData").unwrap();
        let guid = CString::new("{DD96BAAF-145E-4F56-B1CF-193256298E99}").unwrap();
        let ok = SetFirmwareEnvironmentVariableExA(
            name.as_ptr() as *const u8,
            guid.as_ptr() as *const u8,
            buf.as_ptr() as *const c_void,
            buf.len() as u32,
            attrs,
        );
        if ok == 0 {
            let err = GetLastError();
            return Err(VcError::Io(format!(
                "MsiDCVarData yazılamadı (Win32 hata: {err})."
            )));
        }
    }

    let (verify_buf, _) = read_uefi_gpu_var()?;
    let actual = verify_buf.get(5).copied().unwrap_or(expected);
    if (actual & 0x03) != mode.to_bits() {
        return Err(VcError::Io(format!(
            "Doğrulama uyuşmazlığı: beklenen bits={}, okunan 0x{actual:02X}",
            mode.to_bits()
        )));
    }
    Ok(actual)
}

pub fn get_gpu_status() -> vc_core::GpuStatus {
    match read_uefi_gpu_var() {
        Ok((buf, _)) if buf.len() >= 6 => {
            let b5 = buf[5];
            vc_core::GpuStatus {
                supported: true,
                mode: vc_core::GpuMode::from_bits(b5),
                raw_byte5: b5,
                error: None,
            }
        }
        Ok(_) => vc_core::GpuStatus {
            supported: false,
            mode: None,
            raw_byte5: 0,
            error: Some("MsiDCVarData boyutu beklenenden kısa.".into()),
        },
        Err(e) => vc_core::GpuStatus {
            supported: false,
            mode: None,
            raw_byte5: 0,
            error: Some(e.to_string()),
        },
    }
}
