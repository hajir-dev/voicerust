//! Names the recording and playback endpoints of VB-CABLE in Windows.
//! Only the label changes. The driver and its own name stay as they are.
use crate::devices::{CABLE_MIC, DRIVER, LINE, LINE_MULTI, MULTI, STEREO};
use std::sync::mpsc::{channel, Receiver};
use windows::{
    core::{Result, HRESULT, PROPVARIANT},
    Win32::{
        Devices::FunctionDiscovery::{PKEY_DeviceInterface_FriendlyName, PKEY_Device_DeviceDesc},
        Foundation::{E_ACCESSDENIED, E_FAIL, E_INVALIDARG},
        Media::Audio::{
            eCapture, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
            DEVICE_STATE_ACTIVE,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, StructuredStorage::PropVariantChangeType,
                CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ, STGM_READWRITE,
            },
            Variant::VT_LPWSTR,
        },
    },
};
pub const NAME: &str = "VoiceRust";
const FLAG: &str = "--name-mic";
const LINES: &str = "--name-lines";
fn replacement(driver: &str, label: &str, render: bool, restore: bool) -> Option<&'static str> {
    if driver != DRIVER {
        return None;
    }
    let pairs = if render {
        &[(STEREO, LINE), (MULTI, LINE_MULTI)][..]
    } else {
        &[(CABLE_MIC, NAME)][..]
    };
    pairs.iter().find_map(|&(original, alias)| {
        let (from, to) = if restore {
            (alias, original)
        } else {
            (original, alias)
        };
        (label == from).then_some(to)
    })
}
fn rename(name: &str) -> Result<()> {
    if ![CABLE_MIC, NAME, LINES].contains(&name) {
        return Err(E_INVALIDARG.into());
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let mut found = false;
        let mut changes = vec![];
        for (flow, render) in [(eRender, true), (eCapture, false)] {
            if !render && name == LINES {
                continue;
            }
            let list = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            for i in 0..list.GetCount()? {
                let d = list.Item(i)?;
                let Ok(store) = d.OpenPropertyStore(STGM_READ) else {
                    continue;
                };
                let Ok(driver) = store.GetValue(&PKEY_DeviceInterface_FriendlyName) else {
                    continue;
                };
                if driver.to_string() != DRIVER {
                    continue;
                }
                let label = store.GetValue(&PKEY_Device_DeviceDesc)?.to_string();
                if let Some(to) = replacement(DRIVER, &label, render, name == CABLE_MIC) {
                    changes.push((d, to));
                    found = true;
                } else if replacement(DRIVER, &label, render, name != CABLE_MIC).is_some() {
                    found = true
                }
            }
        }
        if !found {
            return Err(E_FAIL.into());
        }
        for (device, to) in changes {
            set_label(&device, to)?;
        }
        Ok(())
    }
}
fn set_label(device: &IMMDevice, name: &str) -> Result<()> {
    unsafe {
        // Windows stores labels as LPWSTR, while the conversion yields a BSTR.
        let mut value = PROPVARIANT::default();
        PropVariantChangeType(
            &mut value,
            &PROPVARIANT::from(name),
            Default::default(),
            VT_LPWSTR,
        )?;
        let store = device.OpenPropertyStore(STGM_READWRITE)?;
        store.SetValue(&PKEY_Device_DeviceDesc, &value)?;
        store.Commit()?;
        let now = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_DeviceDesc)?
            .to_string();
        if now == name {
            Ok(())
        } else {
            Err(E_ACCESSDENIED.into())
        }
    }
}
/// Runs this program once with admin rights, after the Windows prompt.
fn rename_as_admin(name: &str) -> std::result::Result<(), String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED, WAIT_OBJECT_0},
        System::Threading::{GetExitCodeProcess, WaitForSingleObject},
        UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
    };
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (verb, file) = (w("runas"), w(&exe.to_string_lossy()));
    let args = w(&format!("{FLAG} \"{name}\""));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        if ShellExecuteExW(&mut info) == 0 {
            return Err(if GetLastError() == ERROR_CANCELLED {
                "Izin admin dibatalkan. Nama tidak berubah.".into()
            } else {
                "Windows menolak menjalankan sebagai admin".into()
            });
        }
        let mut code = 1;
        let ended = WaitForSingleObject(info.hProcess, 15000) == WAIT_OBJECT_0;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if ended && code == 0 {
            Ok(())
        } else {
            Err("Windows tidak mengizinkan perubahan nama perangkat".into())
        }
    }
}
/// Works in the background, because the Windows prompt may stay open for long.
pub fn start(lines_only: bool) -> Receiver<std::result::Result<&'static str, String>> {
    let name = if lines_only { LINES } else { NAME };
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let done = match rename(name) {
            Err(e) if e.code() == E_ACCESSDENIED => rename_as_admin(name),
            Err(e) if e.code() == HRESULT(E_FAIL.0) => {
                Err("Perangkat VB-CABLE tidak ditemukan".to_string())
            }
            other => other.map_err(|e| e.message()),
        };
        let _ = tx.send(done.map(|_| if name == LINES { LINE } else { NAME }));
    });
    rx
}
/// Handles the request of `rename_as_admin`. None means a normal start.
pub fn command_line() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    match args.next()?.as_str() {
        FLAG => Some(match rename(&args.next().unwrap_or_default()) {
            Ok(()) => 0,
            Err(e) if e.code() == E_ACCESSDENIED => 5,
            Err(_) => 1,
        }),
        LINES => Some(!matches!(start(true).recv(), Ok(Ok(_))) as i32),
        _ => None,
    }
}

#[test]
fn only_vendor_defaults_and_our_own_aliases_are_changed() {
    for (original, alias, render) in [
        (STEREO, LINE, true),
        (MULTI, LINE_MULTI, true),
        (CABLE_MIC, NAME, false),
    ] {
        assert_eq!(replacement(DRIVER, original, render, false), Some(alias));
        assert_eq!(replacement(DRIVER, alias, render, true), Some(original));
        assert_eq!(replacement(DRIVER, alias, render, false), None);
        assert_eq!(replacement("Other", original, render, false), None);
        assert_eq!(replacement(DRIVER, original, !render, false), None);
    }
    assert_eq!(replacement(DRIVER, "Custom name", true, false), None);
}
