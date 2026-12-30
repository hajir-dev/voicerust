//! One small window in the style of VoiceRust.
use crate::w;
use std::{cell::RefCell, mem::zeroed, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
#[derive(Default)]
pub struct Page {
    pub title: String,
    pub lines: Vec<String>,
    pub checks: Vec<(String, bool)>,
    pub primary: String,
    /// Empty when there is nothing to cancel.
    pub secondary: String,
}
struct State {
    page: Page,
    focus: usize,
    scale: f32,
    accepted: bool,
}
thread_local! {static STATE: RefCell<Option<State>> = const { RefCell::new(None) }}
const WIDTH: i32 = 520;
const HEIGHT: i32 = 330;
const BURGUNDY: u32 = 0x352294;
const WHITE: u32 = 0xffffff;
const GREY: u32 = 0xb0b0b0;
impl State {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn rect(&self, [x, y, w, h]: [i32; 4]) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }
    /// Checks come first, then the primary and the secondary button.
    fn areas(&self) -> Vec<[i32; 4]> {
        let n = self.page.checks.len() as i32;
        let mut v: Vec<_> = (0..n).map(|i| [32, 250 - n * 34 + i * 34, 456, 30]).collect();
        v.push([318, 270, 170, 38]);
        if !self.page.secondary.is_empty() {
            v.push([194, 270, 112, 38]);
        }
        v
    }
    unsafe fn block(&self, dc: HDC, r: [i32; 4], color: u32, round: i32) {
        let brush = CreateSolidBrush(color);
        let old = SelectObject(dc, brush);
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let b = self.rect(r);
        let round = self.px(round);
        RoundRect(dc, b.left, b.top, b.right + 1, b.bottom + 1, round, round);
        SelectObject(dc, old);
        SelectObject(dc, pen);
        DeleteObject(brush);
    }
    unsafe fn text(&self, dc: HDC, s: &str, r: [i32; 4], size: i32, color: u32, flags: u32) {
        let weight = if size > 15 { 700 } else { 400 };
        let face = w("Segoe UI");
        let f = CreateFontW(
            -self.px(size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr(),
        );
        let old = SelectObject(dc, f);
        SetTextColor(dc, color);
        let mut b = self.rect(r);
        DrawTextW(dc, w(s).as_ptr() as _, -1, &mut b, flags | DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(f);
    }
    unsafe fn paint(&self, dc: HDC) {
        SetBkMode(dc, TRANSPARENT as _);
        self.block(dc, [0, 0, WIDTH, HEIGHT], 0x191919, 0);
        self.block(dc, [0, 0, WIDTH, 34], 0, 0);
        let line = DT_SINGLELINE | DT_VCENTER;
        self.text(dc, "V O I C E R U S T", [16, 0, 300, 34], 13, WHITE, line);
        self.text(dc, "×", [480, 0, 40, 32], 21, GREY, line | DT_CENTER);
        let side = self.px(72);
        let icon = LoadImageW(GetModuleHandleW(null_mut()), 1 as _, IMAGE_ICON, side, side, 0);
        DrawIconEx(dc, self.px(32), self.px(54), icon, side, side, 0, null_mut(), DI_NORMAL);
        DestroyIcon(icon);
        self.text(dc, &self.page.title, [122, 52, 366, 32], 20, WHITE, line);
        for (i, s) in self.page.lines.iter().enumerate() {
            let r = [122, 86 + 21 * i as i32, 372, 21];
            self.text(dc, s, r, 14, GREY, line | DT_PATH_ELLIPSIS);
        }
        let areas = self.areas();
        let n = self.page.checks.len();
        for (i, &[x, y, w, h]) in areas.iter().enumerate() {
            let focused = i == self.focus;
            if i < n {
                let (label, on) = &self.page.checks[i];
                let edge = if focused { WHITE } else { 0x606060 };
                self.block(dc, [x, y + 6, 18, 18], edge, 5);
                self.block(dc, [x + 1, y + 7, 16, 16], if *on { BURGUNDY } else { 0x101010 }, 4);
                if *on {
                    self.text(dc, "✓", [x, y + 5, 18, 18], 14, WHITE, line | DT_CENTER);
                }
                self.text(dc, label, [x + 28, y, w - 28, h], 14, WHITE, line);
                continue;
            }
            let (label, back, fore) = if i == n {
                (&self.page.primary, BURGUNDY, WHITE)
            } else {
                (&self.page.secondary, 0x3a3a3a, WHITE)
            };
            if focused {
                self.block(dc, [x - 2, y - 2, w + 4, h + 4], WHITE, 11);
            }
            self.block(dc, [x, y, w, h], back, 8);
            self.text(dc, label, [x, y, w, h], 14, fore, line | DT_CENTER);
        }
    }
    /// Returns true when the window should close.
    fn activate(&mut self, i: usize) -> bool {
        let n = self.page.checks.len();
        if i < n {
            self.page.checks[i].1 ^= true;
            return false;
        }
        self.accepted = i == n;
        true
    }
}
fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    let hit = |s: &State| {
        s.areas().iter().position(|&a| {
            let r = s.rect(a);
            x >= r.left && x < r.right && y >= r.top && y < r.bottom
        })
    };
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut p = zeroed();
            let dc = BeginPaint(h, &mut p);
            with(|s| {
                let (w, h) = (s.px(WIDTH), s.px(HEIGHT));
                let mem = CreateCompatibleDC(dc);
                let bmp = CreateCompatibleBitmap(dc, w, h);
                let old = SelectObject(mem, bmp);
                s.paint(mem);
                BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                SelectObject(mem, old);
                DeleteObject(bmp);
                DeleteDC(mem);
            });
            EndPaint(h, &p);
            0
        }
        WM_MOUSEMOVE => {
            let over = with(|s| hit(s).is_some()).unwrap_or(false);
            SetCursor(LoadCursorW(null_mut(), if over { IDC_HAND } else { IDC_ARROW }));
            0
        }
        WM_LBUTTONDOWN => {
            let title = with(|s| (y < s.px(34), x >= s.px(480))).unwrap_or_default();
            if title == (true, true) {
                DestroyWindow(h);
            } else if title.0 {
                ReleaseCapture();
                SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as _, 0);
            } else if with(|s| hit(s).is_some_and(|i| {
                s.focus = i;
                s.activate(i)
            })) == Some(true)
            {
                DestroyWindow(h);
            }
            InvalidateRect(h, null_mut(), 0);
            0
        }
        WM_KEYDOWN => {
            let back = GetKeyState(VK_SHIFT as i32) < 0;
            let close = with(|s| {
                let n = s.areas().len();
                match wp as u16 {
                    VK_ESCAPE => true,
                    VK_TAB => {
                        s.focus = (s.focus + if back { n - 1 } else { 1 }) % n;
                        false
                    }
                    VK_SPACE => s.activate(s.focus),
                    VK_RETURN => s.activate(s.focus.max(s.page.checks.len())),
                    _ => false,
                }
            });
            if close == Some(true) {
                DestroyWindow(h);
            }
            InvalidateRect(h, null_mut(), 0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}
/// Returns the state of the checks, or None when the user cancelled.
pub fn show(page: Page) -> Option<Vec<bool>> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let scale = GetDpiForSystem() as f32 / 96.;
        let instance = GetModuleHandleW(null_mut());
        let class = w("VoiceRustSetup");
        let mut c: WNDCLASSW = zeroed();
        c.hInstance = instance;
        c.lpszClassName = class.as_ptr();
        c.lpfnWndProc = Some(proc);
        c.hIcon = LoadIconW(instance, 1 as _);
        RegisterClassW(&c);
        let focus = page.checks.len();
        let s = State {
            page,
            focus,
            scale,
            accepted: false,
        };
        let (width, height) = (s.px(WIDTH), s.px(HEIGHT));
        STATE.with(|c| *c.borrow_mut() = Some(s));
        let h = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            w("VoiceRust").as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            (GetSystemMetrics(SM_CXSCREEN) - width) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if h.is_null() {
            return None;
        }
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        let mut m = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
        let s = STATE.with(|c| c.borrow_mut().take())?;
        s.accepted
            .then(|| s.page.checks.iter().map(|c| c.1).collect())
    }
}
pub fn message(title: &str, lines: &[&str]) {
    show(Page {
        title: title.into(),
        lines: lines.iter().map(|s| s.to_string()).collect(),
        primary: "Tutup".into(),
        ..Default::default()
    });
}
