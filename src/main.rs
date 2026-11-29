#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    return autoclicker::run_desktop();

    #[cfg(not(windows))]
    {
        eprintln!("Autoclicker requires Windows.");
        std::process::ExitCode::FAILURE
    }
}
