//! Patchwork entry point: Windows identity, protocol registration, single-instance
//! hand-off, then the Iced application.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    patchwork::windows::set_app_user_model_id();
    let _ = patchwork::windows::register_protocol_handler();

    let link = patchwork::windows::deep_link_from_args(std::env::args());

    match patchwork::windows::acquire_single_instance() {
        Some(guard) => {
            // First instance: run the UI. `App::new` consumes any startup deep link itself.
            let result = patchwork::app::run();
            drop(guard);
            if let Err(e) = result {
                eprintln!("Patchwork failed to start: {e}");
                std::process::exit(1);
            }
        }
        None => {
            // Another instance is running: hand the argument over and exit.
            let arg = link.unwrap_or_else(|| "focus".to_string());
            let _ = patchwork::windows::forward_to_running_instance(&arg);
            std::process::exit(0);
        }
    }
}
