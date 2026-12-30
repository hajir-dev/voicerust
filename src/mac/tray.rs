//! Keeps VoiceRust in the menu bar while its window is hidden.
use super::*;
pub(super) const EVENT: u32 = WM_APP + 1;
pub(super) const OPEN: u32 = crate::mac::REOPEN;
/// Quitting goes through the application menu, so no message carries this.
pub(super) const EXIT: usize = 0x5652;
pub(super) fn taskbar_created(_: u32) -> bool {
    false
}
pub(super) unsafe fn reopen_existing(_: &[u16]) -> bool {
    crate::mac::activate_running_copy()
}
pub(super) unsafe fn remove(_: HWND) {
    crate::mac::hide_status_item();
}
pub(super) unsafe fn hide(h: HWND) {
    let lang = APP.with(|a| {
        a.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|s| s.p.language))
            .unwrap_or_default()
    });
    crate::mac::show_status_item(
        lang.t("Open VoiceRust", "Buka VoiceRust"),
        lang.t("Quit VoiceRust", "Keluar dari VoiceRust"),
    );
    KillTimer(h, 3);
    ShowWindow(h, SW_HIDE);
}
pub(super) unsafe fn open(h: HWND) {
    ShowWindow(h, SW_RESTORE);
    remove(h);
    SetTimer(h, 3, 65, None);
}
/// The status item has its own menu.
pub(super) unsafe fn event(_: HWND, _: u32) {}
