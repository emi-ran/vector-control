use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use serde::{Deserialize, Serialize};
use vc_core::{EcBackend, GpuMode, GpuStatus, HardwareInfo, VcError, VectorController};
use vc_platform::linux::{EcSysBackend, LinuxDisplayManager, LinuxPowerManager, SysfsBatteryProvider};

#[derive(Serialize, Deserialize)]
enum Request { Connect, Read(u8), Write(u8, u8), GpuStatus, SetGpu(GpuMode) }

struct Helper { child: Child, input: ChildStdin, output: BufReader<ChildStdout> }
impl Helper {
    fn start() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut child = Command::new("pkexec").arg(exe).arg("--hardware-helper")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let input = child.stdin.take().ok_or("Yardımcı girişi açılamadı")?;
        let output = BufReader::new(child.stdout.take().ok_or("Yardımcı çıkışı açılamadı")?);
        Ok(Self { child, input, output })
    }
    fn request<T: serde::de::DeserializeOwned>(&mut self, req: Request) -> Result<T, String> {
        serde_json::to_writer(&mut self.input, &req).map_err(|e| e.to_string())?;
        writeln!(self.input).map_err(|e| e.to_string())?;
        self.input.flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        if self.output.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("Donanım yardımcısı başlamadı veya yetki reddedildi; uygulamayı yeniden başlatın.".into());
        }
        serde_json::from_str::<Result<T, String>>(&line).map_err(|e| e.to_string())?
    }
}
impl Drop for Helper { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }

pub struct RemoteEc { helper: Arc<Mutex<Option<Helper>>>, info: HardwareInfo, connected: bool, error: Option<String> }
pub type LinuxController = VectorController<RemoteEc, SysfsBatteryProvider, LinuxPowerManager, LinuxDisplayManager>;
impl RemoteEc {
    fn call<T: serde::de::DeserializeOwned>(&mut self, request: Request) -> Result<T, VcError> {
        if let Some(error) = &self.error { return Err(VcError::PermissionDenied(error.clone())); }
        let mut helper = self.helper.lock().map_err(|_| VcError::Io("Yardımcı kilidi bozuldu".into()))?;
        if helper.is_none() { *helper = Some(Helper::start().map_err(VcError::Io)?); }
        let result = helper.as_mut().unwrap().request(request);
        if let Err(error) = &result { if error.contains("yetki reddedildi") { self.error = Some(error.clone()); } }
        result.map_err(VcError::Io)
    }
}
impl EcBackend for RemoteEc {
    fn connect(&mut self) -> Result<(), VcError> { self.call::<()>(Request::Connect)?; self.connected = true; Ok(()) }
    fn is_connected(&self) -> bool { self.connected }
    fn hardware_info(&self) -> HardwareInfo { self.info.clone() }
    fn read_byte(&mut self, addr: u8) -> Result<u8, VcError> { self.call(Request::Read(addr)) }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<(), VcError> { self.call(Request::Write(addr, value)) }
}

pub struct Session { controller: LinuxController, helper: Arc<Mutex<Option<Helper>>> }
impl Session {
    pub fn new() -> Self {
        let helper = Arc::new(Mutex::new(None));
        let info = EcSysBackend::new().hardware_info();
        let ec = RemoteEc { helper: helper.clone(), info, connected: false, error: None };
        Self { controller: VectorController::new(ec, SysfsBatteryProvider, LinuxPowerManager, LinuxDisplayManager::new()), helper }
    }
    pub fn gpu_status(&mut self) -> GpuStatus {
        match self.helper.lock().map_err(|e| e.to_string()).and_then(|mut h| h.as_mut().ok_or("Donanım yardımcısı kullanılamıyor".to_string())?.request(Request::GpuStatus)) {
            Ok(status) => status, Err(error) => GpuStatus { error: Some(error), ..Default::default() },
        }
    }
    pub fn set_gpu(&mut self, mode: GpuMode) -> Result<u8, String> {
        self.helper.lock().map_err(|e| e.to_string())?.as_mut().ok_or("Donanım yardımcısı kullanılamıyor".to_string())?.request(Request::SetGpu(mode))
    }
}

pub fn run_helper() {
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    let mut ec = EcSysBackend::new();
    for line in stdin.lock().lines() {
        let response: Result<serde_json::Value, String> = (|| {
            let request: Request = serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            match request {
                Request::Connect => { ec.connect().map_err(|e| e.to_string())?; Ok(serde_json::Value::Null) }
                Request::Read(addr) if [0xd2,0xd3,0xd4,0xd7,0x98,0x68,0x80,0xc9,0xcb].contains(&addr) => Ok(serde_json::json!(ec.read_byte(addr).map_err(|e| e.to_string())?)),
                Request::Write(addr, value) if [0xd2,0xd3,0xd4,0xd7,0x98].contains(&addr) => { ec.write_byte(addr, value).map_err(|e| e.to_string())?; Ok(serde_json::Value::Null) }
                Request::GpuStatus => Ok(serde_json::json!(vc_platform::get_gpu_status())),
                Request::SetGpu(mode) => Ok(serde_json::json!(vc_platform::set_gpu_mode(mode).map_err(|e| e.to_string())?)),
                _ => Err("Bu EC adresine izin verilmiyor".into()),
            }
        })();
        if serde_json::to_writer(&mut stdout, &response).is_err() || writeln!(stdout).is_err() || stdout.flush().is_err() { break; }
    }
}

impl std::ops::Deref for Session {
    type Target = LinuxController;
    fn deref(&self) -> &Self::Target { &self.controller }
}
impl std::ops::DerefMut for Session {
    fn deref_mut(&mut self) -> &mut Self::Target { &mut self.controller }
}
