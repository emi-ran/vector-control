use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, State,
};
use vc_core::{ApplyResult, GpuMode, GpuStatus, Profile, Telemetry};
#[cfg(target_os = "linux")]
mod linux_helper;
#[cfg(target_os = "linux")]
use linux_helper::Session as DefaultController;
#[cfg(not(target_os = "linux"))]
use vc_platform::{create_default_controller, get_gpu_status as read_gpu_status, set_gpu_mode as write_gpu_mode, DefaultController};

#[cfg(target_os = "linux")]
pub fn run_hardware_helper() { linux_helper::run_helper(); }

struct AppState {
    controller: Mutex<DefaultController>,
}

#[tauri::command]
fn get_telemetry(state: State<'_, AppState>) -> Result<Telemetry, String> {
    let mut ctrl = state.controller.lock().map_err(|_| "State kilit hatası".to_string())?;
    Ok(ctrl.telemetry())
}

#[tauri::command]
fn apply_profile(state: State<'_, AppState>, profile: Profile) -> Result<ApplyResult, String> {
    let mut ctrl = state.controller.lock().map_err(|_| "State kilit hatası".to_string())?;
    Ok(ctrl.apply_profile(profile))
}

#[tauri::command]
fn set_battery_limit(state: State<'_, AppState>, limit: u8) -> Result<u8, String> {
    let mut ctrl = state.controller.lock().map_err(|_| "State kilit hatası".to_string())?;
    ctrl.set_battery_limit(limit).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_cooler_boost(state: State<'_, AppState>, enable: bool) -> Result<u8, String> {
    let mut ctrl = state.controller.lock().map_err(|_| "State kilit hatası".to_string())?;
    ctrl.set_cooler_boost(enable).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_gpu_status(state: State<'_, AppState>) -> GpuStatus {
    #[cfg(target_os = "linux")]
    { match state.controller.lock() { Ok(mut c) => c.gpu_status(), Err(e) => GpuStatus { error: Some(e.to_string()), ..Default::default() } } }
    #[cfg(not(target_os = "linux"))]
    { let _ = state; read_gpu_status() }
}

#[tauri::command]
fn set_gpu_mode(state: State<'_, AppState>, mode: GpuMode) -> Result<u8, String> {
    #[cfg(target_os = "linux")]
    { state.controller.lock().map_err(|e| e.to_string())?.set_gpu(mode) }
    #[cfg(not(target_os = "linux"))]
    { let _ = state; write_gpu_mode(mode).map_err(|e| e.to_string()) }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    let mut controller = DefaultController::new();
    #[cfg(not(target_os = "linux"))]
    let mut controller = create_default_controller();
    let _ = controller.connect();

    tauri::Builder::default()
        .manage(AppState {
            controller: Mutex::new(controller),
        })
        .setup(|app| {
            let show_i = MenuItem::with_id(app, "show", "Kontrol Panelini Aç", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let silent_i = MenuItem::with_id(app, "silent", "ECO-Silent", true, None::<&str>)?;
            let balanced_i = MenuItem::with_id(app, "balanced", "Balanced", true, None::<&str>)?;
            let extreme_i = MenuItem::with_id(app, "extreme", "Extreme Performance", true, None::<&str>)?;
            let battery_i = MenuItem::with_id(app, "super-battery", "Super Battery (60 Hz)", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let b60_i = MenuItem::with_id(app, "bat60", "Pil Limiti: %60", true, None::<&str>)?;
            let b80_i = MenuItem::with_id(app, "bat80", "Pil Limiti: %80", true, None::<&str>)?;
            let b100_i = MenuItem::with_id(app, "bat100", "Pil Limiti: %100", true, None::<&str>)?;
            let sep3 = PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "Çıkış", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &show_i, &sep1, &silent_i, &balanced_i, &extreme_i, &battery_i, &sep2, &b60_i,
                    &b80_i, &b100_i, &sep3, &quit_i,
                ],
            )?;

            let mut tray_builder = TrayIconBuilder::new()
                .tooltip("Vector Control")
                .show_menu_on_left_click(false)
                .menu(&menu);
            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _tray = tray_builder
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "silent" => {
                        let state = app.state::<AppState>();
                        if let Ok(mut c) = state.controller.lock() {
                            let _ = c.apply_profile(Profile::Silent);
                        };
                    }
                    "balanced" => {
                        let state = app.state::<AppState>();
                        if let Ok(mut c) = state.controller.lock() {
                            let _ = c.apply_profile(Profile::Balanced);
                        };
                    }
                    "extreme" => {
                        let state = app.state::<AppState>();
                        if let Ok(mut c) = state.controller.lock() {
                            let _ = c.apply_profile(Profile::Extreme);
                        };
                    }
                    "super-battery" => {
                        let state = app.state::<AppState>();
                        if let Ok(mut c) = state.controller.lock() {
                            let _ = c.apply_profile(Profile::SuperBattery);
                        };
                    }
                    "bat60" | "bat80" | "bat100" => {
                        let limit = match event.id.as_ref() {
                            "bat60" => 60,
                            "bat80" => 80,
                            _ => 100,
                        };
                        let state = app.state::<AppState>();
                        if let Ok(mut c) = state.controller.lock() {
                            let _ = c.set_battery_limit(limit);
                        };
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_telemetry,
            apply_profile,
            set_battery_limit,
            set_cooler_boost,
            get_gpu_status,
            set_gpu_mode
        ])
        .run(tauri::generate_context!())
        .expect("Vector Control başlatılamadı");
}
