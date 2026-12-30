//! Key combinations for global shortcuts. Only registered combinations reach the app.
use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Key {
    pub mods: u32,
    pub vk: u32,
}
const MAC: bool = cfg!(target_os = "macos");
/// On a Mac, MOD_WIN stands for Cmd, which programs may use for shortcuts.
const MODS: u32 = MOD_CONTROL | MOD_ALT | MOD_SHIFT | if MAC { MOD_WIN } else { 0 };
const ALT: &str = if MAC { "Option+" } else { "Alt+" };
pub fn is_modifier(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5)
}
impl Key {
    /// Windows takes a registered key away from every other program, so ordinary
    /// keys need Ctrl or Alt. Function and numpad keys may stand alone. Cmd alone
    /// is not enough, because every Mac program relies on Cmd+C and the like.
    pub fn check(self) -> Result<Self, &'static str> {
        let alone = matches!(self.vk, 0x60..=0x6f | 0x70..=0x87);
        if self.mods & !MODS != 0 {
            Err("Tombol Windows tidak bisa dipakai")
        } else if !(8..=0xfe).contains(&self.vk) || is_modifier(self.vk) {
            Err("Tombol itu tidak bisa dipakai")
        } else if self.mods & (MOD_CONTROL | MOD_ALT) == 0 && !alone {
            Err(if MAC {
                "Tambahkan Ctrl atau Option, atau pakai F1–F20 dan numpad"
            } else {
                "Tambahkan Ctrl atau Alt, atau pakai F1–F24 dan numpad"
            })
        } else if self.mods & !(MOD_SHIFT | MOD_WIN) == MOD_ALT
            && matches!(self.vk as u16, VK_F4 | VK_TAB | VK_ESCAPE | VK_SPACE)
        {
            Err(if MAC {
                "Kombinasi itu dipakai macOS"
            } else {
                "Kombinasi itu dipakai Windows"
            })
        } else {
            Ok(self)
        }
    }
    pub fn name(self) -> String {
        let mut s = String::new();
        for (bit, name) in [
            (MOD_CONTROL, "Ctrl+"),
            (MOD_ALT, ALT),
            (MOD_SHIFT, "Shift+"),
            (MOD_WIN, "Cmd+"),
        ] {
            if self.mods & bit != 0 {
                s += name
            }
        }
        match self.vk {
            0x30..=0x39 | 0x41..=0x5a => s.push(self.vk as u8 as char),
            0x60..=0x69 => s += &format!("Num {}", self.vk - 0x60),
            0x70..=0x87 => s += &format!("F{}", self.vk - 0x6f),
            _ => s += &system_name(self.vk),
        }
        s
    }
}
#[cfg(target_os = "macos")]
use crate::mac::key_name as system_name;
#[cfg(windows)]
fn system_name(vk: u32) -> String {
    // Navigation keys share scan codes with the numpad and need the extended bit.
    let extended = matches!(vk, 0x21..=0x28 | 0x2d | 0x2e | 0x6f);
    let mut buf = [0u16; 32];
    let n = unsafe {
        let scan = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC);
        GetKeyNameTextW(
            ((scan << 16) | ((extended as u32) << 24)) as i32,
            buf.as_mut_ptr(),
            buf.len() as i32,
        )
    };
    if n > 0 {
        String::from_utf16_lossy(&buf[..n as usize])
    } else {
        format!("Key {vk}")
    }
}
/// Gives `key` to one owner and removes it from any other. Returns the previous owner.
pub fn assign(keys: &mut [Option<Key>], owner: usize, key: Key) -> Option<usize> {
    let before = keys.iter().position(|k| *k == Some(key));
    if let Some(i) = before {
        keys[i] = None;
    }
    keys[owner] = Some(key);
    before.filter(|&i| i != owner)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn key(mods: u32, vk: u32) -> Key {
        Key { mods, vk }
    }
    #[test]
    fn ordinary_typing_is_never_captured() {
        for k in [
            key(0, 0x41),
            key(MOD_SHIFT, 0x41),
            key(0, 0x20),
            key(0, 0x0d),
            key(MOD_ALT, VK_F4 as u32),
            key(MOD_ALT, VK_TAB as u32),
            key(MOD_WIN, 0x41),
            key(MOD_WIN | MOD_ALT, VK_ESCAPE as u32),
            key(MOD_CONTROL, VK_SHIFT as u32),
            key(MOD_CONTROL, 0),
        ] {
            assert!(k.check().is_err(), "{k:?}");
        }
        for k in [
            key(MOD_CONTROL | MOD_ALT, 0x31),
            key(0, 0x61),
            key(0, 0x75),
            key(MOD_ALT, 0x51),
        ] {
            assert!(k.check().is_ok(), "{k:?}");
        }
        assert_eq!(key(MOD_WIN | MOD_CONTROL, 0x41).check().is_ok(), MAC);
    }
    #[test]
    fn names_are_readable() {
        assert_eq!(key(MOD_CONTROL | MOD_ALT, 0x31).name(), format!("Ctrl+{ALT}1"));
        assert_eq!(key(0, 0x61).name(), "Num 1");
        assert_eq!(key(MOD_SHIFT, 0x7b).name(), "Shift+F12");
        assert!(!key(MOD_CONTROL, 0x24).name().ends_with('+'));
    }
    #[test]
    fn one_owner_per_key() {
        let k = key(0, 0x70);
        let mut keys = [None, Some(k), None];
        assert_eq!(assign(&mut keys, 2, k), Some(1));
        assert_eq!(keys, [None, None, Some(k)]);
        assert_eq!(assign(&mut keys, 2, k), None);
        assert_eq!(keys, [None, None, Some(k)]);
    }
}
