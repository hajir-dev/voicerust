use super::*;
use std::sync::OnceLock;
use windows_sys::Win32::{
    System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
        NOTIFYICONDATAW,
    },
};

pub(super) const EVENT: u32 = WM_APP + 1;
pub(super) const OPEN: u32 = WM_APP + 2;
// Also used by the installer to close hidden and visible copies before replacement.
pub(super) const EXIT: usize = 0x5652;
static TASKBAR: OnceLock<u32> = OnceLock::new();

pub(super) fn taskbar_created(message: u32) -> bool {
    message != 0 && TASKBAR.get() == Some(&message)
}

// Only restore a window belonging to this executable. Development builds and
// portable copies may run alongside the installed one.
pub(super) unsafe fn reopen_existing(class: &[u16]) -> bool {
    TASKBAR.get_or_init(|| RegisterWindowMessageW(w("TaskbarCreated").as_ptr()));
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut h = null_mut();
    loop {
        h = FindWindowExW(null_mut(), h, class.as_ptr(), null());
        if h.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            continue;
        }
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok != 0
            && String::from_utf16_lossy(&path[..len as usize])
                .eq_ignore_ascii_case(&exe.to_string_lossy())
        {
            AllowSetForegroundWindow(pid);
            return PostMessageW(h, OPEN, 0, 0) != 0;
        }
    }
}
unsafe fn data(h: HWND) -> NOTIFYICONDATAW {
    let mut icon: NOTIFYICONDATAW = zeroed();
    icon.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    icon.hWnd = h;
    icon.uID = 1;
    icon
}
pub(super) unsafe fn remove(h: HWND) {
    Shell_NotifyIconW(NIM_DELETE, &data(h));
}
pub(super) unsafe fn hide(h: HWND) {
    let mut icon = data(h);
    icon.hIcon = SendMessageW(h, WM_GETICON, ICON_SMALL as usize, 0) as _;
    icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    icon.uCallbackMessage = EVENT;
    let lang = language();
    let tip = w(lang.t(
        "VoiceRust - Right-click to exit",
        "VoiceRust - Klik kanan untuk keluar",
    ));
    icon.szTip[..tip.len()].copy_from_slice(&tip);
    if Shell_NotifyIconW(NIM_ADD, &icon) != 0 || Shell_NotifyIconW(NIM_MODIFY, &icon) != 0 {
        KillTimer(h, 3);
        ShowWindow(h, SW_HIDE);
    } else {
        // Never leave the user without a way to get back to the application.
        ShowWindow(h, SW_SHOWMINIMIZED);
    }
}
pub(super) unsafe fn open(h: HWND) {
    ShowWindow(h, SW_RESTORE);
    SetForegroundWindow(h);
    remove(h);
    SetTimer(h, 3, 65, None);
}
fn language() -> Language {
    APP.with(|a| {
        a.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|s| s.p.language))
            .unwrap_or_default()
    })
}
pub(super) unsafe fn event(h: HWND, message: u32) {
    match message {
        WM_LBUTTONUP => open(h),
        WM_RBUTTONUP => {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                open(h);
                return;
            }
            let lang = language();
            AppendMenuW(
                menu,
                MF_STRING,
                1,
                w(lang.t("&Open VoiceRust", "&Buka VoiceRust")).as_ptr(),
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(
                menu,
                MF_STRING,
                2,
                w(lang.t("&Exit VoiceRust", "&Keluar dari VoiceRust")).as_ptr(),
            );
            let mut pt = zeroed();
            GetCursorPos(&mut pt);
            SetForegroundWindow(h);
            let choice = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                h,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(h, WM_NULL, 0, 0);
            match choice {
                1 => open(h),
                2 => {
                    PostMessageW(h, WM_CLOSE, EXIT, 0);
                }
                _ => {}
            }
        }
        _ => {}
    }
}
