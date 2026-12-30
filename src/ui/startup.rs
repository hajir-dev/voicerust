use std::{io, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::*,
};

fn key() -> Vec<u16> {
    #[cfg(not(test))]
    let path = r"Software\Microsoft\Windows\CurrentVersion\Run";
    #[cfg(test)]
    let path = format!(r"Software\VoiceRustStartupTest-{}", std::process::id());
    path.encode_utf16().chain([0]).collect()
}

fn command(exe: &Path) -> Vec<u16> {
    [34].into_iter()
        .chain(exe.as_os_str().encode_wide())
        .chain([34, 0])
        .collect()
}

const NAME: *const u16 = windows_sys::w!("VoiceRust");

pub fn enabled(exe: &Path) -> io::Result<bool> {
    let mut data = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&data) as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key().as_ptr(),
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match code {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS => Ok(String::from_utf16_lossy(&data[..bytes as usize / 2])
            .eq_ignore_ascii_case(&String::from_utf16_lossy(&command(exe)))),
        _ => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

pub fn set(exe: &Path, on: bool) -> io::Result<()> {
    let key = key();
    let code = if on {
        let value = command(exe);
        if value.len() > 261 {
            return Err(io::Error::from_raw_os_error(206));
        }
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                NAME,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        }
    } else {
        // Uninstalling one copy must leave another copy's registration intact.
        if !enabled(exe)? {
            return Ok(());
        }
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), NAME) }
    };
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

#[test]
fn startup_round_trip_for_paths_with_spaces() {
    let exe = Path::new(r"C:\My Apps\VoiceRust.exe");
    assert!(!enabled(exe).unwrap());
    set(exe, true).unwrap();
    assert!(enabled(exe).unwrap());
    set(Path::new(r"D:\VoiceRust.exe"), false).unwrap();
    assert!(enabled(exe).unwrap());
    set(exe, false).unwrap();
    assert!(!enabled(exe).unwrap());
    unsafe {
        RegDeleteKeyW(HKEY_CURRENT_USER, key().as_ptr());
    }
}
