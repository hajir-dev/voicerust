//! The window, its text fields, timers and events. Messages reach the window
//! procedure of the interface in the same form as on Windows.
use super::{gdi, keys, text};
use block2::RcBlock;
use objc2::{
    define_class, ffi, msg_send,
    rc::{autoreleasepool, Retained},
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject, Sel},
    sel, AnyThread, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::*;
use objc2_foundation::{
    ns_string, NSActivityOptions, NSArray, NSDate, NSDefaultRunLoopMode, NSNotification, NSObject,
    NSPoint, NSProcessInfo, NSRange, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString,
    NSTimer, NSURL,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ffi::c_void,
    mem::zeroed,
    path::PathBuf,
    ptr::{null_mut, NonNull},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
/// Asks the interface to show its hidden window again.
pub const REOPEN: u32 = WM_APP + 2;
const MAIN: HWND = 1 as _;
const EM_SETSEL: u32 = 0xb1;
const EM_LIMITTEXT: u32 = 0xc5;

struct Field {
    id: i32,
    view: Retained<NSTextField>,
    limit: usize,
}
#[derive(Default)]
struct State {
    proc: WNDPROC,
    window: Option<Retained<NSWindow>>,
    view: Option<Retained<View>>,
    /// Kept here because AppKit does not own its delegates.
    delegate: Option<Retained<Delegate>>,
    status: Option<Retained<NSStatusItem>>,
    fields: Vec<Field>,
    timers: Vec<(usize, Retained<NSTimer>)>,
    queue: VecDeque<MSG>,
    /// Key press behind the message that is being handled.
    key: Option<Retained<NSEvent>>,
    quit: bool,
    launched: bool,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static CURSOR: Cell<bool> = const { Cell::new(false) };
    /// Union of the areas passed to InvalidateRect since the last paint.
    static DIRTY: Cell<Option<RECT>> = const { Cell::new(None) };
    static POOL: Cell<*mut c_void> = const { Cell::new(null_mut()) };
}
/// Never call AppKit inside, because it may come back here.
fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}
fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("windows belong to the main thread")
}
fn app() -> Retained<NSApplication> {
    NSApplication::sharedApplication(main_thread())
}
fn window() -> Option<Retained<NSWindow>> {
    state(|s| s.window.clone())
}
fn field(h: HWND) -> Option<Retained<NSTextField>> {
    state(|s| {
        s.fields
            .iter()
            .find(|f| f.id as usize == h as usize)
            .map(|f| f.view.clone())
    })
}
/// Pixels per point of the sharpest screen. Other screens scale down.
fn density() -> f64 {
    thread_local! {static VALUE: Cell<f64> = const { Cell::new(0.) }}
    if VALUE.get() == 0. {
        let screens = NSScreen::screens(main_thread());
        VALUE.set(
            screens
                .iter()
                .map(|s| s.backingScaleFactor())
                .fold(1., f64::max),
        );
    }
    VALUE.get()
}
/// Calls the window procedure of the interface.
pub(super) fn send(message: u32, wp: usize, lp: isize) -> isize {
    match state(|s| s.proc) {
        Some(f) => unsafe { f(MAIN, message, wp, lp) },
        None => 0,
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "VoiceRustView"]
    struct View;
    unsafe impl NSObjectProtocol for View {}
    impl View {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            true
        }
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn moves_window(&self) -> bool {
            false
        }
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, dirty: NSRect) {
            let k = density();
            let near = |own: &RECT| {
                f64::from(own.left) <= dirty.origin.x * k + 2.
                    && f64::from(own.top) <= dirty.origin.y * k + 2.
                    && f64::from(own.right) >= (dirty.origin.x + dirty.size.width) * k - 2.
                    && f64::from(own.bottom) >= (dirty.origin.y + dirty.size.height) * k - 2.
            };
            // AppKit may ask for more than was invalidated, then draw everything.
            DIRTY.set(DIRTY.take().filter(near));
            send(WM_PAINT, 0, 0);
            DIRTY.set(None);
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, e: &NSEvent) {
            send(WM_LBUTTONDOWN, 1, self.place(e));
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, e: &NSEvent) {
            send(WM_RBUTTONDOWN, 2, self.place(e));
        }
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, e: &NSEvent) {
            // The last step of a quick drag may only be known now.
            self.moved(e, 1);
            send(WM_LBUTTONUP, 0, self.place(e));
        }
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, e: &NSEvent) {
            self.moved(e, 1);
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, e: &NSEvent) {
            // Text fields choose their own cursor.
            let above = unsafe { self.superview() }
                .map(|v| v.convertPoint_fromView(e.locationInWindow(), None))
                .and_then(|p| self.hitTest(p));
            if above.is_some_and(|v| std::ptr::eq(&*v, &**self)) {
                self.moved(e, 0);
            }
        }
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, e: &NSEvent) {
            thread_local! {static REST: Cell<f64> = const { Cell::new(0.) }}
            // The board moves by 151 / 240 of the wheel value.
            let step = if e.hasPreciseScrollingDeltas() { 1. } else { 25. };
            let sum = REST.get() + e.scrollingDeltaY() * step;
            let whole = sum.trunc();
            REST.set(sum - whole);
            if whole != 0. {
                let delta = whole.signum() * (whole.abs() * 240. / 151.).ceil().min(32000.);
                send(WM_MOUSEWHEEL, (delta as i16 as u16 as usize) << 16, 0);
            }
        }
        /// Keys without a use would beep.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, _: &NSEvent) {}
    }
);
impl View {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
    fn place(&self, e: &NSEvent) -> isize {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        let px = |v: f64| (v * density()).floor().clamp(-32768., 32767.) as i16 as u16 as u32;
        (px(p.x) | px(p.y) << 16) as i32 as isize
    }
    fn moved(&self, e: &NSEvent, buttons: usize) {
        CURSOR.set(false);
        send(WM_MOUSEMOVE, buttons, self.place(e));
        if CURSOR.get() {
            NSCursor::pointingHandCursor().set();
        } else {
            NSCursor::arrowCursor().set();
        }
    }
}
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VoiceRustDelegate"]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _: &NSApplication, _: bool) -> bool {
            show_if_hidden();
            true
        }
        #[unsafe(method(applicationDidBecomeActive:))]
        fn active(&self, _: &NSNotification) {
            show_if_hidden();
        }
        #[unsafe(method(applicationDidResignActive:))]
        fn inactive(&self, _: &NSNotification) {
            send(WM_ACTIVATEAPP, 0, 0);
        }
        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn secure_state(&self, _: &NSApplication) -> bool {
            true
        }
    }
    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowShouldClose:))]
        fn should_close(&self, _: &NSWindow) -> bool {
            unsafe { PostMessageW(MAIN, WM_CLOSE, 0, 0) };
            false
        }
    }
    unsafe impl NSControlTextEditingDelegate for Delegate {
        #[unsafe(method(controlTextDidChange:))]
        fn text_changed(&self, n: &NSNotification) {
            let Some(field) = n.object().and_then(|o| o.downcast::<NSTextField>().ok()) else {
                return;
            };
            let id = field.tag();
            let limit = state(|s| {
                s.fields
                    .iter()
                    .find(|f| f.id as isize == id)
                    .map_or(usize::MAX, |f| f.limit)
            });
            let text = field.stringValue().to_string();
            if text.encode_utf16().count() > limit {
                let units: Vec<u16> = text.encode_utf16().take(limit).collect();
                // A pair cut in half is dropped.
                let text: String = char::decode_utf16(units).flatten().collect();
                field.setStringValue(&NSString::from_str(&text));
            }
            send(WM_COMMAND, id as usize | (EN_CHANGE as usize) << 16, 0);
        }
    }
    unsafe impl NSTextFieldDelegate for Delegate {}
    impl Delegate {
        #[unsafe(method(openWindow:))]
        fn open_window(&self, _: Option<&AnyObject>) {
            send(REOPEN, 0, 0);
        }
    }
);
fn show_if_hidden() {
    let hidden = window().is_some_and(|w| !w.isVisible() && !w.isMiniaturized());
    if hidden && state(|s| s.launched) {
        send(REOPEN, 0, 0);
    }
}

// Start and window.
pub unsafe fn SetProcessDpiAwarenessContext(_: DPI_AWARENESS_CONTEXT) -> BOOL {
    app().setActivationPolicy(NSApplicationActivationPolicy::Regular);
    1
}
pub unsafe fn GetDpiForSystem() -> u32 {
    (96. * density()).round() as u32
}
pub unsafe fn GetSystemMetrics(index: SYSTEM_METRICS_INDEX) -> i32 {
    let size = NSScreen::mainScreen(main_thread())
        .map_or(NSSize::new(1440., 900.), |s| s.visibleFrame().size);
    match index {
        SM_CXSCREEN => (size.width * density()) as i32,
        SM_CYSCREEN => (size.height * density()) as i32,
        _ => 0,
    }
}
pub unsafe fn GetModuleHandleW(_: *const u16) -> HMODULE {
    null_mut()
}
pub unsafe fn RegisterClassW(class: *const WNDCLASSW) -> u16 {
    state(|s| s.proc = (*class).lpfnWndProc);
    1
}
pub unsafe fn AdjustWindowRect(_: *mut RECT, _: WINDOW_STYLE, _: BOOL) -> BOOL {
    1
}
/// The bundle provides the icon.
pub unsafe fn LoadImageW(
    _: HINSTANCE,
    _: *const u16,
    _: GDI_IMAGE_TYPE,
    _: i32,
    _: i32,
    _: IMAGE_FLAGS,
) -> HANDLE {
    null_mut()
}
#[allow(clippy::too_many_arguments)]
pub unsafe fn CreateWindowExW(
    _: WINDOW_EX_STYLE,
    class: *const u16,
    title: *const u16,
    _: WINDOW_STYLE,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: HMENU,
    _: HINSTANCE,
    _: *const c_void,
) -> HWND {
    let k = density();
    let size = NSSize::new(f64::from(w) / k, f64::from(h) / k);
    if text(class) == "EDIT" {
        if parent.is_null() {
            return null_mut();
        }
        let place = NSPoint::new(f64::from(x) / k, f64::from(y) / k);
        return create_field(NSRect::new(place, size), id as i32);
    }
    let mtm = main_thread();
    let frame = NSRect::new(NSPoint::new(0., 0.), size);
    let window = NSWindow::initWithContentRect_styleMask_backing_defer(
        NSWindow::alloc(mtm),
        frame,
        NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::FullSizeContentView,
        NSBackingStoreType::Buffered,
        false,
    );
    window.setReleasedWhenClosed(false);
    window.setTitle(&NSString::from_str(&text(title)));
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setTitlebarAppearsTransparent(true);
    // An empty toolbar makes the title bar as tall as the header, which centres
    // the window buttons in it.
    let bar = NSToolbar::initWithIdentifier(NSToolbar::alloc(mtm), ns_string!("main"));
    window.setToolbar(Some(&bar));
    window.setToolbarStyle(NSWindowToolbarStyle::UnifiedCompact);
    window.setAppearance(NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua).as_deref());
    window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenNone);
    let view = View::new(mtm, frame);
    let area = NSTrackingArea::initWithRect_options_owner_userInfo(
        NSTrackingArea::alloc(),
        frame,
        NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect,
        Some(&view),
        None,
    );
    view.addTrackingArea(&area);
    window.setContentView(Some(&view));
    window.setContentSize(size);
    window.center();
    let delegate: Retained<Delegate> =
        msg_send![super(Delegate::alloc(mtm).set_ivars(())), init];
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app().setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // Shortcuts and meters keep working while the window is hidden.
    let awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        ns_string!("Live audio and shortcuts"),
    );
    std::mem::forget(awake);
    state(|s| {
        s.window = Some(window);
        s.view = Some(view);
        s.delegate = Some(delegate);
    });
    MAIN
}
unsafe fn create_field(frame: NSRect, id: i32) -> HWND {
    let Some((view, delegate)) = state(|s| s.view.clone().zip(s.delegate.clone())) else {
        return null_mut();
    };
    let field = NSTextField::initWithFrame(NSTextField::alloc(main_thread()), frame);
    field.setTag(id as isize);
    field.setBordered(false);
    field.setBezeled(false);
    field.setFocusRingType(NSFocusRingType::None);
    field.setDrawsBackground(true);
    field.setBackgroundColor(Some(&NSColor::blackColor()));
    field.setTextColor(Some(&NSColor::whiteColor()));
    field.setUsesSingleLineMode(true);
    if let Some(cell) = field.cell() {
        cell.setScrollable(true);
        cell.setWraps(false);
    }
    field.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    view.addSubview(&field);
    state(|s| {
        s.fields.push(Field {
            id,
            view: field,
            limit: usize::MAX,
        })
    });
    id as usize as HWND
}
pub unsafe fn DestroyWindow(_: HWND) -> BOOL {
    if let Some(w) = window() {
        w.orderOut(None);
    }
    send(WM_DESTROY, 0, 0);
    1
}
pub unsafe fn DefWindowProcW(_: HWND, _: u32, _: WPARAM, _: LPARAM) -> LRESULT {
    0
}
pub unsafe fn ShowWindow(h: HWND, command: SHOW_WINDOW_CMD) -> BOOL {
    if let Some(f) = field(h) {
        if command == SW_HIDE && f.currentEditor().is_some() {
            SetFocus(MAIN);
        }
        f.setHidden(command == SW_HIDE);
        return 1;
    }
    let Some(w) = window().filter(|_| h == MAIN) else {
        return 0;
    };
    match command {
        SW_HIDE => w.orderOut(None),
        SW_MINIMIZE | SW_SHOWMINIMIZED => w.miniaturize(None),
        _ => {
            if !state(|s| std::mem::replace(&mut s.launched, true)) {
                app().finishLaunching();
            }
            if w.isMiniaturized() {
                w.deminiaturize(None);
            }
            w.makeKeyAndOrderFront(None);
            SetForegroundWindow(h);
        }
    }
    1
}
#[allow(deprecated)]
unsafe fn SetForegroundWindow(_: HWND) -> BOOL {
    app().activateIgnoringOtherApps(true);
    1
}
pub unsafe fn IsWindowVisible(_: HWND) -> BOOL {
    window().is_some_and(|w| w.isVisible()) as BOOL
}
pub unsafe fn IsIconic(_: HWND) -> BOOL {
    window().is_some_and(|w| w.isMiniaturized()) as BOOL
}
/// Brings another running copy of this program to the front.
#[allow(deprecated)]
pub fn activate_running_copy() -> bool {
    let me = NSRunningApplication::currentApplication();
    let Some(id) = me.bundleIdentifier() else {
        return false;
    };
    let all = NSRunningApplication::runningApplicationsWithBundleIdentifier(&id);
    // Development builds may run next to the installed copy.
    let other = all.iter().find(|a| {
        a.processIdentifier() != me.processIdentifier() && a.executableURL() == me.executableURL()
    });
    other.is_some_and(|a| {
        a.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps)
    })
}

// Text fields and focus.
pub unsafe fn GetDlgItem(parent: HWND, id: i32) -> HWND {
    if parent.is_null() || field(id as usize as HWND).is_none() {
        return null_mut();
    }
    id as usize as HWND
}
pub unsafe fn GetWindowTextW(h: HWND, out: *mut u16, max: i32) -> i32 {
    let Some(f) = field(h) else { return 0 };
    let text = f.stringValue().to_string();
    let mut n = 0;
    for unit in text.encode_utf16().take(max.max(1) as usize - 1) {
        *out.add(n) = unit;
        n += 1;
    }
    *out.add(n) = 0;
    n as i32
}
pub unsafe fn SetWindowTextW(h: HWND, s: *const u16) -> BOOL {
    if let Some(f) = field(h) {
        f.setStringValue(&NSString::from_str(&text(s)));
    }
    1
}
pub unsafe fn SetFocus(h: HWND) -> HWND {
    let Some((w, view)) = state(|s| s.window.clone().zip(s.view.clone())) else {
        return null_mut();
    };
    match field(h) {
        Some(f) => w.makeFirstResponder(Some(&f)),
        None => w.makeFirstResponder(Some(&view)),
    };
    null_mut()
}
/// Dragging already sends its events to the view where it began.
pub unsafe fn SetCapture(_: HWND) -> HWND {
    null_mut()
}
pub unsafe fn ReleaseCapture() -> BOOL {
    1
}
pub unsafe fn LoadCursorW(_: HINSTANCE, name: *const u16) -> HCURSOR {
    name as _
}
/// Takes effect after the mouse message, see `View::moved`.
pub unsafe fn SetCursor(cursor: HCURSOR) -> HCURSOR {
    CURSOR.set(std::ptr::eq(cursor, IDC_HAND as _));
    null_mut()
}
unsafe fn field_message(f: &NSTextField, m: u32, wp: WPARAM, lp: LPARAM) {
    match m {
        EM_LIMITTEXT => state(|s| {
            for field in &mut s.fields {
                if field.id as isize == f.tag() {
                    field.limit = wp;
                }
            }
        }),
        EM_SETSEL => {
            if let Some(editor) = f.currentEditor() {
                let len = editor.string().length();
                let end = usize::try_from(lp).unwrap_or(len).min(len);
                editor.setSelectedRange(NSRange::new(wp.min(end), end - wp.min(end)));
            }
        }
        WM_SETFONT => {
            let font = NSFont::systemFontOfSize(gdi::font_size(wp as _) / density());
            f.setFont(Some(&font));
            // Fields place text at the top, so centre the whole field.
            let mut frame = f.frame();
            let height = f.cell().map_or(frame.size.height, |c| c.cellSize().height);
            frame.origin.y += ((frame.size.height - height) / 2.).round();
            frame.size.height = height;
            f.setFrame(frame);
        }
        _ => {}
    }
}
pub unsafe fn SendMessageW(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(f) = field(h) {
        field_message(&f, m, wp, lp);
        return 0;
    }
    if h != MAIN {
        return 0;
    }
    if m == WM_NCLBUTTONDOWN {
        if let (Some(w), Some(e)) = (window(), app().currentEvent()) {
            w.performWindowDragWithEvent(&e);
        }
        return 0;
    }
    send(m, wp, lp)
}

// Painting.
pub unsafe fn InvalidateRect(h: HWND, r: *const RECT, _: BOOL) -> BOOL {
    let Some(view) = state(|s| s.view.clone()).filter(|_| h == MAIN) else {
        return 0;
    };
    let k = density();
    let all = view.bounds().size;
    let r = r.as_ref().copied().unwrap_or(RECT {
        left: 0,
        top: 0,
        right: (all.width * k).round() as i32,
        bottom: (all.height * k).round() as i32,
    });
    DIRTY.set(Some(DIRTY.get().map_or(r, |old| RECT {
        left: old.left.min(r.left),
        top: old.top.min(r.top),
        right: old.right.max(r.right),
        bottom: old.bottom.max(r.bottom),
    })));
    view.setNeedsDisplayInRect(NSRect::new(
        NSPoint::new(f64::from(r.left) / k, f64::from(r.top) / k),
        NSSize::new(
            f64::from(r.right - r.left) / k,
            f64::from(r.bottom - r.top) / k,
        ),
    ));
    1
}
/// Reports the invalidated area, or everything when AppKit wants more.
pub unsafe fn BeginPaint(_: HWND, p: *mut PAINTSTRUCT) -> HDC {
    (*p).rcPaint = DIRTY.get().unwrap_or(RECT {
        left: 0,
        top: 0,
        right: i32::MAX,
        bottom: i32::MAX,
    });
    (*p).hdc = gdi::view_dc(density());
    (*p).hdc
}
pub unsafe fn EndPaint(_: HWND, p: *const PAINTSTRUCT) -> BOOL {
    gdi::end_view_dc((*p).hdc);
    1
}

// Timers and messages.
pub unsafe fn SetTimer(h: HWND, id: usize, milliseconds: u32, _: TIMERPROC) -> usize {
    KillTimer(h, id);
    let tick = RcBlock::new(move |_: NonNull<NSTimer>| {
        send(WM_TIMER, id, 0);
    });
    let timer = NSTimer::timerWithTimeInterval_repeats_block(
        f64::from(milliseconds) / 1000.,
        true,
        &tick,
    );
    // Common modes keep it running while a menu or a file dialog is open.
    NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    state(|s| s.timers.push((id, timer)));
    id
}
pub unsafe fn KillTimer(_: HWND, id: usize) -> BOOL {
    let old = state(|s| {
        let i = s.timers.iter().position(|t| t.0 == id)?;
        Some(s.timers.swap_remove(i).1)
    });
    if let Some(t) = &old {
        t.invalidate();
    }
    old.is_some() as BOOL
}
/// Lets a waiting GetMessageW look at the queue.
fn wake() {
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::new(0., 0.),
        NSEventModifierFlags::empty(),
        0.,
        0,
        None,
        0,
        0,
        0,
    );
    if let Some(e) = event {
        app().postEvent_atStart(&e, false);
    }
}
pub unsafe fn PostMessageW(hwnd: HWND, message: u32, wParam: WPARAM, lParam: LPARAM) -> BOOL {
    let mut m: MSG = zeroed();
    m.hwnd = hwnd;
    m.message = message;
    m.wParam = wParam;
    m.lParam = lParam;
    state(|s| s.queue.push_back(m));
    wake();
    1
}
pub unsafe fn PostQuitMessage(_: i32) {
    state(|s| s.quit = true);
    wake();
}
/// Handles AppKit events and returns queued messages and key presses.
pub unsafe fn GetMessageW(out: *mut MSG, _: HWND, _: u32, _: u32) -> BOOL {
    // Temporary objects live until the next message.
    let old = POOL.replace(null_mut());
    if !old.is_null() {
        ffi::objc_autoreleasePoolPop(old);
    }
    let app = app();
    loop {
        let (next, quit) = state(|s| {
            s.key = None;
            (s.queue.pop_front(), s.quit)
        });
        if next.is_none() && quit {
            return 0;
        }
        if let Some(m) = next {
            *out = m;
            break;
        }
        let key = autoreleasepool(|_| {
            let e = app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&NSDate::distantFuture()),
                NSDefaultRunLoopMode,
                true,
            )?;
            if e.r#type() == NSEventType::KeyDown && window().is_some_and(|w| w.isKeyWindow()) {
                return Some(e);
            }
            app.sendEvent(&e);
            app.updateWindows();
            None
        });
        if let Some(e) = key {
            let fields: Vec<_> =
                state(|s| s.fields.iter().map(|f| (f.id, f.view.clone())).collect());
            let focus = fields.iter().find(|(_, f)| f.currentEditor().is_some());
            *out = zeroed();
            (*out).hwnd = focus.map_or(MAIN, |(id, _)| *id as usize as HWND);
            (*out).message = WM_KEYDOWN;
            (*out).wParam = keys::virtual_key(e.keyCode()) as usize;
            state(|s| s.key = Some(e));
            break;
        }
    }
    POOL.set(ffi::objc_autoreleasePoolPush());
    1
}
pub unsafe fn IsDialogMessageW(_: HWND, _: *const MSG) -> BOOL {
    0
}
pub unsafe fn TranslateMessage(_: *const MSG) -> BOOL {
    0
}
pub unsafe fn DispatchMessageW(m: *const MSG) -> LRESULT {
    let m = &*m;
    if m.message == WM_KEYDOWN {
        // Menus and text fields handle the original event.
        if let Some(e) = state(|s| s.key.take()) {
            app().sendEvent(&e);
        }
        return 0;
    }
    SendMessageW(m.hwnd, m.message, m.wParam, m.lParam)
}
/// Modifiers of the key press that is being handled.
pub unsafe fn GetKeyState(vk: i32) -> i16 {
    let flag = match vk as u16 {
        VK_CONTROL => NSEventModifierFlags::Control,
        VK_MENU => NSEventModifierFlags::Option,
        VK_SHIFT => NSEventModifierFlags::Shift,
        VK_LWIN => NSEventModifierFlags::Command,
        _ => return 0,
    };
    let flags = state(|s| s.key.clone())
        .map_or_else(NSEvent::modifierFlags_class, |e| e.modifierFlags());
    if flags.contains(flag) {
        i16::MIN
    } else {
        0
    }
}
pub unsafe fn MessageBeep(_: MESSAGEBOX_STYLE) -> BOOL {
    NSBeep();
    1
}

// Dialogs.
unsafe fn choose(setup: impl FnOnce(&NSOpenPanel)) -> Option<PathBuf> {
    let panel = NSOpenPanel::openPanel(main_thread());
    setup(&panel);
    let chosen = panel.runModal() == NSModalResponseOK;
    if let Some(w) = window() {
        w.makeKeyAndOrderFront(None);
    }
    let url: Retained<NSURL> = panel.URLs().firstObject().filter(|_| chosen)?;
    url.to_file_path()
}
#[allow(deprecated)]
pub unsafe fn choose_clip() -> Option<PathBuf> {
    choose(|p| {
        let kinds = ["wav", "mp3", "ogg", "flac"].map(NSString::from_str);
        p.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&kinds)));
    })
}
#[allow(deprecated)]
pub unsafe fn choose_voice(kind: &str) -> Option<PathBuf> {
    choose(|p| {
        let kinds = [NSString::from_str(kind)];
        p.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&kinds)));
    })
}
pub unsafe fn save_voice(name: &str) -> Option<PathBuf> {
    let panel = NSSavePanel::savePanel(main_thread());
    panel.setNameFieldStringValue(&NSString::from_str(name));
    let chosen = panel.runModal() == NSModalResponseOK;
    if let Some(w) = window() {
        w.makeKeyAndOrderFront(None);
    }
    panel.URL().filter(|_| chosen)?.to_file_path()
}
pub unsafe fn choose_folder(message: &str) -> Option<PathBuf> {
    choose(|p| {
        p.setCanChooseFiles(false);
        p.setCanChooseDirectories(true);
        p.setMessage(Some(&NSString::from_str(message)));
    })
}

// Menus.
unsafe fn item(menu: &NSMenu, title: &str, action: Option<Sel>, key: &str) -> Retained<NSMenuItem> {
    menu.addItemWithTitle_action_keyEquivalent(
        &NSString::from_str(title),
        action,
        &NSString::from_str(key),
    )
}
/// Without an Edit menu, text fields would not react to copy and paste.
pub unsafe fn set_menu(indonesian: bool) {
    let mtm = main_thread();
    let t = |en: &'static str, id: &'static str| if indonesian { id } else { en };
    let bar = NSMenu::new(mtm);
    let add = |title: &str, entries: &[(&str, Sel, &str)]| {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        for &(name, action, key) in entries {
            if name.is_empty() {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            } else {
                item(&menu, name, Some(action), key);
            }
        }
        item(&bar, title, None, "").setSubmenu(Some(&menu));
    };
    let line = ("", sel!(hide:), "");
    add(
        "VoiceRust",
        &[
            (
                t("About VoiceRust", "Tentang VoiceRust"),
                sel!(orderFrontStandardAboutPanel:),
                "",
            ),
            line,
            (t("Hide VoiceRust", "Sembunyikan VoiceRust"), sel!(hide:), "h"),
            line,
            (t("Quit VoiceRust", "Keluar dari VoiceRust"), sel!(terminate:), "q"),
        ],
    );
    add(
        t("Edit", "Edit"),
        &[
            (t("Undo", "Urungkan"), sel!(undo:), "z"),
            line,
            (t("Cut", "Potong"), sel!(cut:), "x"),
            (t("Copy", "Salin"), sel!(copy:), "c"),
            (t("Paste", "Tempel"), sel!(paste:), "v"),
            (t("Select All", "Pilih Semua"), sel!(selectAll:), "a"),
        ],
    );
    add(
        t("Window", "Jendela"),
        &[
            (t("Minimize", "Minimalkan"), sel!(performMiniaturize:), "m"),
            (t("Close", "Tutup"), sel!(performClose:), "w"),
        ],
    );
    app().setMainMenu(Some(&bar));
}
pub unsafe fn show_status_item(open: &str, quit: &str) {
    let Some(delegate) = state(|s| s.delegate.clone()) else {
        return;
    };
    hide_status_item();
    let mtm = main_thread();
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
    if let Some(button) = status.button(mtm) {
        let icon = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            ns_string!("waveform"),
            Some(ns_string!("VoiceRust")),
        );
        button.setImage(icon.as_deref());
        button.setToolTip(Some(ns_string!("VoiceRust")));
    }
    let menu = NSMenu::new(mtm);
    item(&menu, open, Some(sel!(openWindow:)), "").setTarget(Some(&delegate));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    item(&menu, quit, Some(sel!(terminate:)), "");
    status.setMenu(Some(&menu));
    state(|s| s.status = Some(status));
}
pub unsafe fn hide_status_item() {
    if let Some(old) = state(|s| s.status.take()) {
        NSStatusBar::systemStatusBar().removeStatusItem(&old);
    }
}
