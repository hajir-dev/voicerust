//! macOS versions of the Win32 functions that the interface calls. Types and
//! constants come from `windows-sys`, which only declares them. Items defined
//! here are named one by one, because names take precedence over globs.
//!
//! Coordinates are physical pixels, as on Windows. A Retina screen therefore
//! reports 192 dpi. Everything except drawing belongs to the main thread.
#![allow(non_snake_case, clippy::upper_case_acronyms)]
mod gdi;
mod keys;
pub mod mic;
mod window;
pub use gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, GetStockObject, IntersectClipRect, RestoreDC,
    RoundRect, SaveDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, StretchDIBits,
};
pub use keys::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, key_name,
};
pub use window::{
    AdjustWindowRect, BeginPaint, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, EndPaint, GetDlgItem, GetDpiForSystem, GetKeyState, GetMessageW,
    GetModuleHandleW, GetSystemMetrics, GetWindowTextW, InvalidateRect, IsDialogMessageW,
    IsIconic, IsWindowVisible, KillTimer, LoadCursorW, LoadImageW, MessageBeep,
    PostMessageW, PostQuitMessage, REOPEN, RegisterClassW, ReleaseCapture, SendMessageW,
    SetCapture, SetCursor, SetFocus, SetProcessDpiAwarenessContext,
    SetTimer, SetWindowTextW, ShowWindow, TranslateMessage, activate_running_copy,
    choose_clip, choose_folder, choose_voice, save_voice, hide_status_item, set_menu, show_status_item,
};
pub use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// Reads a string that ends with a zero.
unsafe fn text(s: *const u16) -> String {
    if s.is_null() {
        return String::new();
    }
    let n = (0..).take_while(|&i| *s.add(i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(s, n))
}
/// `~/Library/Application Support`, the counterpart of LOCALAPPDATA.
pub fn data_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join("Library/Application Support")
}
