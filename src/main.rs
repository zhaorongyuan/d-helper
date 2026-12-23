mod domain;
mod hal;
mod interfaces;
mod service;
mod ui;

use clap::Parser;
use interfaces::cli::{run_cli, Cli, Commands};
use service::controller::HardwareController;
use windows::Win32::System::Console::FreeConsole;

fn main() {
    let cli = Cli::parse();

    match cli.cmd {
        None => launch_gui(true, false),
        Some(Commands::Gui { show, no_elevate }) => launch_gui(show, no_elevate),
        Some(cmd) => {
            let ctrl = HardwareController::load_default();
            if let Err(e) = run_cli(cmd, cli.json, &ctrl) {
                if cli.json {
                    println!("{}", serde_json::json!({ "ok": false, "error": e }));
                } else {
                    eprintln!("ERROR: {e}");
                }
                std::process::exit(1);
            }
        }
    }
}

fn launch_gui(start_visible: bool, no_elevate: bool) {
    unsafe {
        let _ = FreeConsole();
    }
    // If an instance is already running, wake it immediately without triggering UAC!
    if ui::try_wake_existing_instance() {
        return;
    }
    // Auto-elevate via UAC on double-click so Dell BIOS/WMI/Fan/Temp & Program Files config work out-of-the-box.
    // Autostart scheduled tasks already run elevated, so they trigger zero UAC prompts.
    if !no_elevate && !hal::power::is_elevated() && hal::power::relaunch_elevated(start_visible) {
        std::process::exit(0);
    }
    let ctrl = HardwareController::load_default();
    if let Err(e) = ui::run_tray_gui(ctrl, start_visible) {
        eprintln!("GUI error: {e}");
        std::process::exit(1);
    }
}
