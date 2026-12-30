//! Installs VB-CABLE from its original package. VB-Audio allows bundling it as is,
//! as long as people can see that it is their donationware: www.vb-cable.com
use crate::w;
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::FILE_SHARE_READ,
    System::{Registry::*, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};
static PACK: &[u8] = include_bytes!(env!("CABLE_PACK"));
const SETUP: &str = "VBCABLE_Setup_x64.exe";
/// Entry of the "Installed apps" list that VB-CABLE creates.
const ENTRY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\VB:VBCABLE {87459874-1236-4469}";
pub fn installed() -> bool {
    [KEY_WOW64_64KEY, KEY_WOW64_32KEY].into_iter().any(|view| unsafe {
        let mut key = null_mut();
        let path = w(ENTRY);
        let e = RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ | view, &mut key);
        if e == 0 {
            RegCloseKey(key);
        }
        e == 0
    })
}
pub fn offered() -> bool {
    // Debug builds can show the page although the cable is already there.
    #[cfg(debug_assertions)]
    if std::env::var_os("VOICERUST_TEST_OFFER").is_some() {
        return true;
    }
    !PACK.is_empty() && !installed()
}
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &b| {
        (0..8).fold(crc ^ b as u32, |c, _| (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg()))
    })
}
/// Unpacks a plain ZIP file: stored or deflated, without encryption.
pub fn unzip(zip: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(zip.get(i..i + 2)?.try_into().ok()?) as usize);
    let u32_at = |i: usize| Some(u32::from_le_bytes(zip.get(i..i + 4)?.try_into().ok()?) as usize);
    let end = (0..=zip.len().checked_sub(22)?)
        .rev()
        .find(|&i| zip[i..].starts_with(b"PK\x05\x06"))?;
    let mut at = u32_at(end + 16)?;
    let mut files = vec![];
    for _ in 0..u16_at(end + 10)? {
        if !zip.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let (method, packed, size) = (u16_at(at + 10)?, u32_at(at + 20)?, u32_at(at + 24)?);
        let sum = u32_at(at + 16)?;
        let (name, extra, note) = (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
        let local = u32_at(at + 42)?;
        let label = String::from_utf8_lossy(zip.get(at + 46..at + 46 + name)?).replace('\\', "/");
        at += 46 + name + extra + note;
        // Names never leave the target folder.
        if label.ends_with('/') {
            continue;
        }
        if label.contains(':') || label.split('/').any(|p| p.is_empty() || p == "..") {
            return None;
        }
        let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let data = zip.get(start..start + packed)?;
        let data = match method {
            0 => data.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, size).ok()?,
            _ => return None,
        };
        if data.len() != size || crc32(&data) as usize != sum {
            return None;
        }
        files.push((label, data));
    }
    Some(files)
}
/// The open files cannot be replaced while the setup runs with admin rights.
fn unpack() -> io::Result<(PathBuf, Vec<File>)> {
    let dir = std::env::temp_dir().join(format!("voicerust-vbcable-{}", std::process::id()));
    let files = unzip(PACK).ok_or_else(|| io::Error::other("Paket VB-CABLE rusak"))?;
    let mut locks = vec![];
    for (name, data) in files {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap_or(&dir))?;
        std::fs::write(&file, &data)?;
        let mut lock = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&file)?;
        let mut now = vec![];
        lock.read_to_end(&mut now)?;
        if now != data {
            return Err(io::Error::other("Berkas VB-CABLE berubah saat dibuka"));
        }
        locks.push(lock);
    }
    Ok((dir, locks))
}
/// Drivers need admin rights, so Windows asks the user here.
fn run(dir: &Path, args: &str, show: i32) -> Result<(), String> {
    let (verb, file) = (w("runas"), w(dir.join(SETUP)));
    let (args, folder) = (w(args), w(dir));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        info.lpDirectory = folder.as_ptr();
        info.nShow = show;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(if GetLastError() == ERROR_CANCELLED {
                "Izin admin untuk VB-CABLE dibatalkan.".into()
            } else {
                "Pemasang VB-CABLE tidak bisa dijalankan.".into()
            });
        }
        // Without a window nobody can answer it, so do not wait forever.
        let limit = if show == SW_HIDE { 120_000 } else { INFINITE };
        WaitForSingleObject(info.hProcess, limit);
        CloseHandle(info.hProcess);
    }
    Ok(())
}
/// Windows has to restart afterwards, as VB-Audio requires.
pub fn install(app: &Path) -> Result<(), String> {
    let (dir, locks) = unpack().map_err(|e| e.to_string())?;
    let mut done = run(&dir, "-i -h", SW_HIDE);
    if done.is_ok() && !installed() {
        // The quiet switches are not documented. Fall back to VB-Audio's own window.
        done = run(&dir, "", SW_SHOWNORMAL);
    }
    drop(locks);
    let _ = std::fs::remove_dir_all(&dir);
    done?;
    if !installed() {
        return Err("VB-CABLE belum terpasang.".into());
    }
    // VoiceRust repeats this when it starts, in case the device is not there yet.
    let _ = Command::new(app).args(["--name-mic", "VoiceRust"]).status();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Builds a ZIP with one deflated and one stored file.
    fn sample(name: &str) -> Vec<u8> {
        let text = b"VB-CABLE ".repeat(200);
        let small = miniz_oxide::deflate::compress_to_vec(&text, 6);
        let (mut zip, mut index) = (vec![], vec![]);
        for (name, method, data, plain) in [
            (name, 8u16, small.as_slice(), text.as_slice()),
            ("sub/readme.txt", 0, b"hello".as_slice(), b"hello".as_slice()),
        ] {
            let at = zip.len() as u32;
            let mut head = vec![20, 0, 0, 0];
            head.extend(method.to_le_bytes());
            head.extend([0; 4]);
            head.extend(crc32(plain).to_le_bytes());
            head.extend((data.len() as u32).to_le_bytes());
            head.extend((plain.len() as u32).to_le_bytes());
            head.extend((name.len() as u16).to_le_bytes());
            head.extend([0, 0]);
            zip.extend(b"PK\x03\x04");
            zip.extend(&head);
            zip.extend(name.as_bytes());
            zip.extend(data);
            index.extend(b"PK\x01\x02\x14\0");
            index.extend(&head);
            index.extend([0; 10]);
            index.extend(at.to_le_bytes());
            index.extend(name.as_bytes());
        }
        let start = zip.len() as u32;
        zip.extend(&index);
        zip.extend(b"PK\x05\x06\0\0\0\0\x02\0\x02\0");
        zip.extend((index.len() as u32).to_le_bytes());
        zip.extend(start.to_le_bytes());
        zip.extend([0, 0]);
        zip
    }
    #[test]
    fn unpacks_every_file() {
        let files = unzip(&sample(SETUP)).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].0, SETUP);
        assert_eq!(files[0].1.len(), 1800);
        assert_eq!(files[1], ("sub/readme.txt".into(), b"hello".to_vec()));
    }
    #[test]
    fn refuses_damaged_or_escaping_packages() {
        assert!(unzip(&sample("../evil.exe")).is_none());
        assert!(unzip(&sample("C:/evil.exe")).is_none());
        let good = sample(SETUP);
        assert!(unzip(&good[..good.len() - 30]).is_none());
        assert!(unzip(b"").is_none());
        let mut changed = good.clone();
        let at = good.windows(5).position(|w| w == b"hello").unwrap();
        changed[at] ^= 1;
        assert!(unzip(&changed).is_none());
    }
    #[test]
    fn bundled_package_contains_the_installer() {
        if !PACK.is_empty() {
            let files = unzip(PACK).unwrap();
            for needed in [SETUP, "readme.txt", "vbaudio_cable64_win10.sys", "vbMmeCable64_win10.inf"] {
                assert!(files.iter().any(|(n, _)| n == needed), "{needed}");
            }
            let (dir, locks) = unpack().unwrap();
            assert_eq!(locks.len(), files.len());
            assert!(std::fs::write(dir.join(SETUP), b"x").is_err(), "not locked");
            drop(locks);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
