#![windows_subsystem = "windows"]
#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("VoiceRust runs on Windows and macOS");
mod art;
mod audio;
mod clean;
mod clip_build;
mod clips;
mod devices;
mod dsp;
mod filter;
mod flow;
mod hotkey;
mod library;
mod limiter;
#[cfg(target_os = "macos")]
mod mac;
#[cfg_attr(target_os = "macos", path = "mac/cable.rs")]
mod micname;
mod rack;
mod recovery;
mod ui;
mod vocoder;
mod voice;
mod win32;
fn main() {
    if let Some(code) = micname::command_line() {
        std::process::exit(code);
    }
    unsafe { ui::run() }
}
