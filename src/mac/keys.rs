//! Key codes and global shortcuts. Carbon hot keys need no extra permission,
//! because the system only reports registered combinations.
use std::{cell::RefCell, ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
/// Keyboard position on a Mac, Windows key code, and a name where one is needed.
const KEYS: [(u16, u32, &str); 104] = [
    (0, 0x41, ""),
    (11, 0x42, ""),
    (8, 0x43, ""),
    (2, 0x44, ""),
    (14, 0x45, ""),
    (3, 0x46, ""),
    (5, 0x47, ""),
    (4, 0x48, ""),
    (34, 0x49, ""),
    (38, 0x4a, ""),
    (40, 0x4b, ""),
    (37, 0x4c, ""),
    (46, 0x4d, ""),
    (45, 0x4e, ""),
    (31, 0x4f, ""),
    (35, 0x50, ""),
    (12, 0x51, ""),
    (15, 0x52, ""),
    (1, 0x53, ""),
    (17, 0x54, ""),
    (32, 0x55, ""),
    (9, 0x56, ""),
    (13, 0x57, ""),
    (7, 0x58, ""),
    (16, 0x59, ""),
    (6, 0x5a, ""),
    (29, 0x30, ""),
    (18, 0x31, ""),
    (19, 0x32, ""),
    (20, 0x33, ""),
    (21, 0x34, ""),
    (23, 0x35, ""),
    (22, 0x36, ""),
    (26, 0x37, ""),
    (28, 0x38, ""),
    (25, 0x39, ""),
    (82, 0x60, ""),
    (83, 0x61, ""),
    (84, 0x62, ""),
    (85, 0x63, ""),
    (86, 0x64, ""),
    (87, 0x65, ""),
    (88, 0x66, ""),
    (89, 0x67, ""),
    (91, 0x68, ""),
    (92, 0x69, ""),
    (67, 0x6a, "Num *"),
    (69, 0x6b, "Num +"),
    (76, 0x6c, "Num Enter"),
    (78, 0x6d, "Num -"),
    (65, 0x6e, "Num ."),
    (75, 0x6f, "Num /"),
    (122, 0x70, ""),
    (120, 0x71, ""),
    (99, 0x72, ""),
    (118, 0x73, ""),
    (96, 0x74, ""),
    (97, 0x75, ""),
    (98, 0x76, ""),
    (100, 0x77, ""),
    (101, 0x78, ""),
    (109, 0x79, ""),
    (103, 0x7a, ""),
    (111, 0x7b, ""),
    (105, 0x7c, ""),
    (107, 0x7d, ""),
    (113, 0x7e, ""),
    (106, 0x7f, ""),
    (64, 0x80, ""),
    (79, 0x81, ""),
    (80, 0x82, ""),
    (90, 0x83, ""),
    (51, 0x08, "Delete"),
    (48, 0x09, "Tab"),
    (71, 0x0c, "Clear"),
    (36, 0x0d, "Return"),
    (53, 0x1b, "Esc"),
    (49, 0x20, "Space"),
    (116, 0x21, "Page Up"),
    (121, 0x22, "Page Down"),
    (119, 0x23, "End"),
    (115, 0x24, "Home"),
    (123, 0x25, "Left"),
    (126, 0x26, "Up"),
    (124, 0x27, "Right"),
    (125, 0x28, "Down"),
    (114, 0x2d, "Help"),
    (117, 0x2e, "Forward Delete"),
    (41, 0xba, ";"),
    (24, 0xbb, "="),
    (43, 0xbc, ","),
    (27, 0xbd, "-"),
    (47, 0xbe, "."),
    (44, 0xbf, "/"),
    (50, 0xc0, "`"),
    (33, 0xdb, "["),
    (42, 0xdc, "\\"),
    (30, 0xdd, "]"),
    (39, 0xde, "'"),
    (10, 0xe2, "§"),
    (54, 0x5c, "Cmd"),
    (55, 0x5b, "Cmd"),
    (56, 0x10, "Shift"),
    (59, 0x11, "Ctrl"),
];
/// Windows code of a pressed key. Unknown keys get one that no shortcut accepts.
pub(super) fn virtual_key(code: u16) -> u32 {
    KEYS.iter().find(|k| k.0 == code).map_or(0xff, |k| k.1)
}
pub fn key_name(vk: u32) -> String {
    KEYS.iter()
        .find(|k| k.1 == vk && !k.2.is_empty())
        .map_or_else(|| format!("Key {vk}"), |k| k.2.into())
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}
#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}
type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;
#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn RegisterEventHotKey(
        code: u32,
        mods: u32,
        id: HotKeyId,
        target: *mut c_void,
        options: u32,
        out: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn GetEventKind(event: *mut c_void) -> u32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        kind: u32,
        actual: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> i32;
}
const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}
const PRESSED: u32 = 5;
const RELEASED: u32 = 6;
struct HotKey {
    id: i32,
    handle: *mut c_void,
    mods: u32,
    vk: u32,
    down: bool,
}
thread_local! {static HOTKEYS: RefCell<Vec<HotKey>> = const { RefCell::new(vec![]) }}
unsafe extern "C" fn on_hot_key(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
    let mut id = HotKeyId::default();
    let failed = GetEventParameter(
        event,
        code(b"----"),
        code(b"hkid"),
        null_mut(),
        size_of::<HotKeyId>(),
        null_mut(),
        &mut id as *mut _ as _,
    );
    if failed != 0 || id.signature != code(b"VRst") {
        // eventNotHandledErr passes it on.
        return -9874;
    }
    let pressed = GetEventKind(event) == PRESSED;
    HOTKEYS.with(|all| {
        for key in all.borrow_mut().iter_mut() {
            if key.id == id.id as i32 {
                key.down = pressed;
            }
        }
    });
    if pressed {
        super::window::send(WM_HOTKEY, id.id as usize, 0);
    }
    0
}
pub unsafe fn RegisterHotKey(_: HWND, id: i32, mods: HOT_KEY_MODIFIERS, vk: u32) -> BOOL {
    let Some(key) = KEYS.iter().find(|k| k.1 == vk) else {
        return 0;
    };
    thread_local! {static READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }}
    if !READY.replace(true) {
        let types = [PRESSED, RELEASED].map(|kind| EventType {
            class: code(b"keyb"),
            kind,
        });
        InstallEventHandler(
            GetEventDispatcherTarget(),
            on_hot_key,
            types.len(),
            types.as_ptr(),
            null_mut(),
            null_mut(),
        );
    }
    // cmdKey, shiftKey, optionKey and controlKey of Carbon.
    let carbon = [
        (MOD_WIN, 1 << 8),
        (MOD_SHIFT, 1 << 9),
        (MOD_ALT, 1 << 11),
        (MOD_CONTROL, 1 << 12),
    ]
    .iter()
    .filter(|(bit, _)| mods & bit != 0)
    .map(|(_, c)| c)
    .sum();
    let name = HotKeyId {
        signature: code(b"VRst"),
        id: id as u32,
    };
    let mut handle = null_mut();
    if RegisterEventHotKey(
        key.0.into(),
        carbon,
        name,
        GetEventDispatcherTarget(),
        0,
        &mut handle,
    ) != 0
    {
        return 0;
    }
    HOTKEYS.with(|all| {
        all.borrow_mut().push(HotKey {
            id,
            handle,
            mods,
            vk,
            down: false,
        })
    });
    1
}
pub unsafe fn UnregisterHotKey(_: HWND, id: i32) -> BOOL {
    HOTKEYS.with(|all| {
        let mut all = all.borrow_mut();
        let Some(i) = all.iter().position(|k| k.id == id) else {
            return 0;
        };
        UnregisterEventHotKey(all.swap_remove(i).handle);
        1
    })
}
/// Only knows the keys of held shortcuts, whose release Carbon reports.
pub unsafe fn GetAsyncKeyState(vk: i32) -> i16 {
    let bit = match vk as u16 {
        VK_CONTROL => MOD_CONTROL,
        VK_MENU => MOD_ALT,
        VK_SHIFT => MOD_SHIFT,
        VK_LWIN => MOD_WIN,
        _ => 0,
    };
    let down = HOTKEYS.with(|all| {
        all.borrow()
            .iter()
            .any(|k| k.down && (k.vk == vk as u32 || k.mods & bit != 0))
    });
    if down {
        i16::MIN
    } else {
        0
    }
}

/// Sends the events that the system would send, without a real key press.
#[test]
fn shortcuts_report_press_and_release() {
    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn CreateEvent(
            allocator: *const c_void,
            class: u32,
            kind: u32,
            time: f64,
            flags: u32,
            out: *mut *mut c_void,
        ) -> i32;
        fn SetEventParameter(
            event: *mut c_void,
            name: u32,
            kind: u32,
            size: usize,
            data: *const c_void,
        ) -> i32;
    }
    HOTKEYS.with(|all| {
        all.borrow_mut().push(HotKey {
            id: 7,
            handle: null_mut(),
            mods: MOD_CONTROL,
            vk: 0x4b,
            down: false,
        })
    });
    let fire = |kind, signature| unsafe {
        let mut event = null_mut();
        assert_eq!(
            CreateEvent(std::ptr::null(), code(b"keyb"), kind, 0., 0, &mut event),
            0
        );
        let id = HotKeyId { signature, id: 7 };
        let data = &id as *const _ as _;
        let size = size_of::<HotKeyId>();
        SetEventParameter(event, code(b"----"), code(b"hkid"), size, data);
        on_hot_key(null_mut(), event, null_mut())
    };
    let down = |vk: u16| unsafe { GetAsyncKeyState(vk.into()) < 0 };
    assert_eq!(fire(PRESSED, code(b"else")), -9874);
    assert!(!down(0x4b));
    assert_eq!(fire(PRESSED, code(b"VRst")), 0);
    assert!(down(0x4b) && down(VK_CONTROL) && !down(VK_MENU));
    assert_eq!(fire(RELEASED, code(b"VRst")), 0);
    assert!(!down(0x4b) && !down(VK_CONTROL));
}
#[test]
fn keys_are_unique_and_named() {
    for (i, a) in KEYS.iter().enumerate() {
        for b in &KEYS[i + 1..] {
            assert!(a.0 != b.0 && a.1 != b.1, "{a:?} {b:?}");
        }
        let plain = matches!(a.1, 0x30..=0x39 | 0x41..=0x5a | 0x60..=0x69 | 0x70..=0x87);
        assert_eq!(plain, a.2.is_empty(), "{a:?}");
    }
    assert_eq!(virtual_key(122), VK_F1 as u32);
    assert_eq!(virtual_key(0xfff), 0xff);
}
