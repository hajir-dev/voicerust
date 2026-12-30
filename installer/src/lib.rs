//! Per-user installation. Nothing here needs administrator rights.
pub mod cable;
pub mod dialog;
use std::{
    ffi::OsStr,
    io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, HSTRING},
    Win32::{
        System::Com::{
            CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED, STGM_READ,
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::*,
        System::{Com::CoTaskMemFree, Registry::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
pub const VERSION: &str = env!("APP_VERSION");
pub const APP: &str = "voicerust.exe";
pub const UNINSTALL: &str = "uninstall.exe";
pub const LICENSES: &str = "THIRD-PARTY.txt";
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\VoiceRust";
const LINK: &str = "VoiceRust.lnk";
pub fn w(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn known(id: GUID) -> io::Result<PathBuf> {
    unsafe {
        let mut p = null_mut();
        let hr = SHGetKnownFolderPath(&id, 0, null_mut(), &mut p);
        if hr != 0 {
            return Err(io::Error::from_raw_os_error(hr));
        }
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
        CoTaskMemFree(p as _);
        Ok(s.into())
    }
}
pub fn default_dir() -> io::Result<PathBuf> {
    Ok(known(FOLDERID_LocalAppData)?.join(r"Programs\VoiceRust"))
}
pub fn settings_file() -> io::Result<PathBuf> {
    Ok(known(FOLDERID_LocalAppData)?.join(r"VoiceRust\settings.json"))
}
pub fn start_link() -> io::Result<PathBuf> {
    Ok(known(FOLDERID_Programs)?.join(LINK))
}
pub fn desktop_link() -> io::Result<PathBuf> {
    Ok(known(FOLDERID_Desktop)?.join(LINK))
}
/// Replaces the file in one step, so a failed update never leaves half a program.
pub fn put(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let part = dir.join(format!("{name}.new"));
    std::fs::write(&part, bytes)?;
    let until = Instant::now() + Duration::from_secs(4);
    loop {
        match std::fs::rename(&part, dir.join(name)) {
            Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
            Ok(()) => return Ok(()),
        }
    }
}
pub fn remove(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
fn shell_link() -> windows::core::Result<IShellLinkW> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
    }
}
pub fn link(file: &Path, exe: &Path) -> windows::core::Result<()> {
    unsafe {
        let l = shell_link()?;
        l.SetPath(&HSTRING::from(exe.as_os_str()))?;
        l.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
        l.SetDescription(&HSTRING::from("Pengubah suara dan soundboard"))?;
        if let Some(dir) = exe.parent() {
            l.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        l.cast::<IPersistFile>()?
            .Save(&HSTRING::from(file.as_os_str()), true)
    }
}
pub fn link_target(file: &Path) -> Option<PathBuf> {
    unsafe {
        let l = shell_link().ok()?;
        l.cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(file.as_os_str()), STGM_READ)
            .ok()?;
        let mut buf = [0u16; 1024];
        l.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let n = buf.iter().position(|&c| c == 0)?;
        Some(String::from_utf16_lossy(&buf[..n]).into())
    }
}
fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}
/// A shortcut of the same name that starts something else is left alone.
pub fn unlink(file: &Path, exe: &Path) -> io::Result<()> {
    match link_target(file) {
        Some(t) if same(&t, exe) => remove(file),
        _ => Ok(()),
    }
}
pub fn register(dir: &Path, kilobytes: u32) -> io::Result<()> {
    let quoted = |f: &str| format!("\"{}\"", dir.join(f).display());
    unsafe {
        let mut key = null_mut();
        let e = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w(KEY).as_ptr(),
            0,
            null(),
            0,
            KEY_SET_VALUE,
            null(),
            &mut key,
            null_mut(),
        );
        if e != 0 {
            return Err(io::Error::from_raw_os_error(e as i32));
        }
        let mut result = 0;
        for (name, value) in [
            ("DisplayName", "VoiceRust".into()),
            ("DisplayVersion", VERSION.into()),
            ("Publisher", "VoiceRust".into()),
            ("DisplayIcon", dir.join(APP).display().to_string()),
            ("InstallLocation", dir.display().to_string()),
            ("UninstallString", quoted(UNINSTALL)),
            ("QuietUninstallString", quoted(UNINSTALL) + " /S"),
        ] {
            let v = w(value);
            let bytes = v.len() as u32 * 2;
            let name = w(name);
            result |= RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, v.as_ptr().cast(), bytes);
        }
        for (name, value) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", kilobytes)] {
            let p: *const u32 = &value;
            result |= RegSetValueExW(key, w(name).as_ptr(), 0, REG_DWORD, p.cast(), 4);
        }
        RegCloseKey(key);
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(result as i32))
        }
    }
}
pub fn unregister() {
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, w(KEY).as_ptr());
    }
}
/// Windows of the installed copy only. A copy started elsewhere keeps running.
fn running(exe: &Path) -> Vec<(HWND, u32)> {
    let mut found = vec![];
    unsafe {
        let mut h = null_mut();
        loop {
            h = FindWindowExW(null_mut(), h, w("VoiceRust").as_ptr(), null());
            if h.is_null() {
                return found;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if p.is_null() {
                continue;
            }
            let mut buf = [0u16; 1024];
            let mut n = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n);
            CloseHandle(p);
            if ok != 0 && same(Path::new(&String::from_utf16_lossy(&buf[..n as usize])), exe) {
                found.push((h, pid));
            }
        }
    }
}
pub fn is_running(exe: &Path) -> bool {
    !running(exe).is_empty()
}
/// Request a full exit even if the application normally closes to the tray.
pub fn close(exe: &Path) -> io::Result<()> {
    for (h, pid) in running(exe) {
        unsafe {
            let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            PostMessageW(h, WM_CLOSE, 0x5652, 0); // ui::tray::EXIT
            if !p.is_null() {
                let ended = WaitForSingleObject(p, 6000) == WAIT_OBJECT_0;
                CloseHandle(p);
                if !ended {
                    return Err(io::Error::other(
                        "VoiceRust masih terbuka. Tutup dulu, lalu coba lagi.",
                    ));
                }
            }
        }
    }
    Ok(())
}
/// Lets Explorer pick up the new icon and shortcuts.
pub fn refresh() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) }
}
/// Uninstallers cannot delete themselves while running, so earlier ones are swept here.
pub fn sweep() {
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("voicerust-uninstall-") && name.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
