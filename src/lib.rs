#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod form;
#[cfg(any(windows, test))]
mod recording;
#[cfg(any(windows, test))]
mod session;
pub mod settings;
pub mod store;
#[cfg(windows)]
mod windows_input;

#[cfg(windows)]
pub use desktop::run as run_desktop;
