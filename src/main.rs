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
    let ctrl = HardwareController::load_default();

    match cli.cmd {
        None => launch_gui(ctrl, true),
        Some(Commands::Gui { show }) => launch_gui(ctrl, show),
        Some(cmd) => {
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

fn launch_gui(ctrl: HardwareController, start_visible: bool) {
    unsafe {
        let _ = FreeConsole();
    }
    if let Err(e) = ui::run_tray_gui(ctrl, start_visible) {
        eprintln!("GUI error: {e}");
        std::process::exit(1);
    }
}
