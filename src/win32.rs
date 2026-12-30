//! The Win32 calls used by the interface. On macOS `mac` provides the same
//! functions on top of AppKit, so both systems share one interface.
#[cfg(target_os = "macos")]
pub use crate::mac::*;
#[cfg(windows)]
pub use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Diagnostics::Debug::MessageBeep, LibraryLoader::GetModuleHandleW},
    UI::{Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
