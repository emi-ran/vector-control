#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    if std::env::args().nth(1).as_deref() == Some("--hardware-helper") {
        vc_gui_lib::run_hardware_helper();
        return;
    }
    vc_gui_lib::run();
}
