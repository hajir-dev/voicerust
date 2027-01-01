//! Drawing with CoreGraphics and CoreText.
use super::text;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSColor, NSFont, NSFontWeightRegular, NSFontWeightSemibold, NSGraphicsContext, NSImage,
    NSImageSymbolConfiguration,
};
use objc2_core_foundation::{
    CFAttributedString, CFDictionary, CFRetained, CFString, CFType, CGAffineTransform, CGPoint,
    CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColor, CGColorSpace,
    CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, CGInterpolationQuality, CGPath,
};
use objc2_core_text::{
    kCTFontAttributeName, kCTForegroundColorAttributeName, CTFont, CTLine, CTLineTruncationType,
};
use objc2_foundation::{NSArray, NSString};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};

type Context = CFRetained<CGContext>;
enum Object {
    Pen,
    Brush(u32),
    Font { size: f64, bold: bool, symbols: bool },
    Bitmap(Option<Context>),
}
struct Dc {
    /// Missing until a bitmap is selected. Drawing then does nothing.
    ctx: Option<Context>,
    pen: HGDIOBJ,
    brush: HGDIOBJ,
    font: HGDIOBJ,
    bitmap: HGDIOBJ,
    color: u32,
}
fn object(o: Object) -> HGDIOBJ {
    Box::into_raw(Box::new(o)) as _
}
/// Objects that every new context starts with. They are never freed.
fn stock() -> [HGDIOBJ; 4] {
    static ALL: OnceLock<[usize; 4]> = OnceLock::new();
    ALL.get_or_init(|| {
        [
            Object::Pen,
            Object::Brush(0),
            Object::Font {
                size: 13.,
                bold: false,
                symbols: false,
            },
            Object::Bitmap(None),
        ]
        .map(|o| object(o) as usize)
    })
    .map(|p| p as HGDIOBJ)
}
fn device(ctx: Option<Context>) -> HDC {
    let [pen, brush, font, bitmap] = stock();
    Box::into_raw(Box::new(Dc {
        ctx,
        pen,
        brush,
        font,
        bitmap,
        color: 0,
    })) as _
}
fn channels(color: u32) -> [f64; 3] {
    let [r, g, b, _] = color.to_le_bytes();
    [r, g, b].map(|v| f64::from(v) / 255.)
}
fn space() -> CFRetained<CGColorSpace> {
    CGColorSpace::with_name(Some(unsafe { objc2_core_graphics::kCGColorSpaceSRGB }))
        .expect("sRGB is always available")
}
fn area(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}
fn bounds(r: &RECT) -> CGRect {
    area(
        r.left.into(),
        r.top.into(),
        (r.right - r.left).max(0).into(),
        (r.bottom - r.top).max(0).into(),
    )
}
/// The view that is being drawn, scaled to physical pixels.
pub(super) unsafe fn view_dc(scale: f64) -> HDC {
    let ctx = NSGraphicsContext::currentContext().map(|c| c.CGContext());
    CGContext::save_g_state(ctx.as_deref());
    CGContext::scale_ctm(ctx.as_deref(), 1. / scale, 1. / scale);
    device(ctx.map(Into::into))
}
pub(super) unsafe fn end_view_dc(dc: HDC) {
    CGContext::restore_g_state((*(dc as *mut Dc)).ctx.as_deref());
    DeleteDC(dc);
}
/// Font size in physical pixels.
pub(super) unsafe fn font_size(font: HFONT) -> f64 {
    match &*(font as *const Object) {
        Object::Font { size, .. } => *size,
        _ => 13.,
    }
}
pub unsafe fn CreateCompatibleDC(_: HDC) -> HDC {
    device(None)
}
pub unsafe fn DeleteDC(dc: HDC) -> BOOL {
    if !dc.is_null() {
        drop(Box::from_raw(dc as *mut Dc));
    }
    1
}
pub unsafe fn CreateCompatibleBitmap(_: HDC, width: i32, height: i32) -> HBITMAP {
    let ctx = CGBitmapContextCreate(
        null_mut(),
        width.max(1) as usize,
        height.max(1) as usize,
        8,
        0,
        Some(&space()),
        CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0,
    );
    // Rows count from the top, as in GDI and in the flipped view.
    CGContext::translate_ctm(ctx.as_deref(), 0., height.max(1).into());
    CGContext::scale_ctm(ctx.as_deref(), 1., -1.);
    object(Object::Bitmap(ctx))
}
pub unsafe fn SelectObject(dc: HDC, new: HGDIOBJ) -> HGDIOBJ {
    if dc.is_null() || new.is_null() {
        return null_mut();
    }
    let dc = &mut *(dc as *mut Dc);
    let slot = match &*(new as *const Object) {
        Object::Pen => &mut dc.pen,
        Object::Brush(_) => &mut dc.brush,
        Object::Font { .. } => &mut dc.font,
        Object::Bitmap(ctx) => {
            dc.ctx = ctx.clone();
            &mut dc.bitmap
        }
    };
    std::mem::replace(slot, new)
}
pub unsafe fn DeleteObject(o: HGDIOBJ) -> BOOL {
    if !o.is_null() && !stock().contains(&o) {
        drop(Box::from_raw(o as *mut Object));
    }
    1
}
pub unsafe fn GetStockObject(kind: GET_STOCK_OBJECT_FLAGS) -> HGDIOBJ {
    let [pen, brush, ..] = stock();
    if kind == NULL_PEN {
        pen
    } else {
        brush
    }
}
pub unsafe fn CreateSolidBrush(color: COLORREF) -> HBRUSH {
    object(Object::Brush(color))
}
#[allow(clippy::too_many_arguments)]
pub unsafe fn CreateFontW(
    height: i32,
    _: i32,
    _: i32,
    _: i32,
    weight: i32,
    _: u32,
    _: u32,
    _: u32,
    _: u32,
    _: u32,
    _: u32,
    _: u32,
    _: u32,
    family: *const u16,
) -> HFONT {
    object(Object::Font {
        size: f64::from(height.abs().max(1)),
        bold: weight >= 600,
        symbols: text(family).contains("Assets"),
    })
}
pub unsafe fn SetTextColor(dc: HDC, color: COLORREF) -> COLORREF {
    std::mem::replace(&mut (*(dc as *mut Dc)).color, color)
}
/// Text never fills its background here.
pub unsafe fn SetBkMode(_: HDC, _: i32) -> i32 {
    1
}
pub unsafe fn SetBkColor(_: HDC, _: COLORREF) -> COLORREF {
    0
}
pub unsafe fn SaveDC(dc: HDC) -> i32 {
    CGContext::save_g_state((*(dc as *mut Dc)).ctx.as_deref());
    1
}
pub unsafe fn RestoreDC(dc: HDC, _: i32) -> BOOL {
    CGContext::restore_g_state((*(dc as *mut Dc)).ctx.as_deref());
    1
}
pub unsafe fn IntersectClipRect(dc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32 {
    let r = RECT {
        left,
        top,
        right,
        bottom,
    };
    CGContext::clip_to_rect((*(dc as *mut Dc)).ctx.as_deref(), bounds(&r));
    1
}
/// Fills only. Without a pen, GDI leaves out the last row and column.
pub unsafe fn RoundRect(
    dc: HDC,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    w: i32,
    h: i32,
) -> BOOL {
    let dc = &*(dc as *mut Dc);
    let Some(ctx) = dc.ctx.as_deref() else {
        return 0;
    };
    let Object::Brush(color) = &*(dc.brush as *const Object) else {
        return 0;
    };
    let r = bounds(&RECT {
        left,
        top,
        right: right - 1,
        bottom: bottom - 1,
    });
    let [red, green, blue] = channels(*color);
    CGContext::set_rgb_fill_color(Some(ctx), red, green, blue, 1.);
    let x = (f64::from(w) / 2.).min(r.size.width / 2.);
    let y = (f64::from(h) / 2.).min(r.size.height / 2.);
    if x < 0.5 || y < 0.5 {
        CGContext::fill_rect(Some(ctx), r);
    } else {
        let path = CGPath::with_rounded_rect(r, x, y, null());
        CGContext::add_path(Some(ctx), Some(&path));
        CGContext::fill_path(Some(ctx));
    }
    1
}
/// SF Symbols in place of the Segoe MDL2 glyphs that the interface asks for.
fn symbol(glyph: char) -> Option<&'static str> {
    Some(match glyph {
        '\u{e70d}' => "chevron.down",
        '\u{e70e}' => "chevron.up",
        '\u{e70f}' => "pencil",
        '\u{e710}' => "plus",
        '\u{e713}' => "gearshape",
        '\u{e721}' => "magnifyingglass",
        '\u{e72c}' => "arrow.clockwise",
        '\u{e72d}' => "square.and.arrow.up",
        '\u{e734}' => "star",
        '\u{e735}' => "star.fill",
        '\u{e73e}' => "checkmark",
        '\u{e74d}' => "trash",
        '\u{e74e}' => "square.and.arrow.down",
        '\u{e765}' => "keyboard",
        '\u{e768}' => "play.fill",
        '\u{e769}' => "pause.fill",
        '\u{e8c8}' => "doc.on.doc",
        '\u{e8cb}' => "arrow.up.arrow.down",
        '\u{e8d6}' => "music.note",
        _ => return None,
    })
}
unsafe fn draw_symbol(ctx: &CGContext, name: &str, r: CGRect, size: f64, color: u32) {
    let [red, green, blue] = channels(color);
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.);
    let style =
        NSImageSymbolConfiguration::configurationWithPointSize_weight(size, NSFontWeightRegular)
            .configurationByApplyingConfiguration(
                &NSImageSymbolConfiguration::configurationWithPaletteColors(
                    &NSArray::from_retained_slice(&[color]),
                ),
            );
    let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )
    .and_then(|i| i.imageWithSymbolConfiguration(&style)) else {
        return;
    };
    let side = image.size();
    let place = area(
        (r.origin.x + (r.size.width - side.width) / 2.).round(),
        (r.origin.y + (r.size.height - side.height) / 2.).round(),
        side.width,
        side.height,
    );
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(
        &NSGraphicsContext::graphicsContextWithCGContext_flipped(ctx, true),
    ));
    image.drawInRect(place);
    NSGraphicsContext::restoreGraphicsState_class();
}
unsafe fn line(s: &str, font: &CTFont, color: u32) -> Option<CFRetained<CTLine>> {
    let [red, green, blue] = channels(color);
    let color = CGColor::new_srgb(red, green, blue, 1.);
    let font: &CFType = font;
    let color: &CFType = &color;
    let style = CFDictionary::<CFString, CFType>::from_slices(
        &[kCTFontAttributeName, kCTForegroundColorAttributeName],
        &[font, color],
    );
    CFAttributedString::new(None, Some(&CFString::from_str(s)), Some(style.as_opaque()))
        .map(|s| CTLine::with_attributed_string(&s))
}
/// One line, centred vertically. Longer text ends with an ellipsis.
pub unsafe fn DrawTextW(
    dc: HDC,
    s: *mut u16,
    _: i32,
    rect: *mut RECT,
    flags: DRAW_TEXT_FORMAT,
) -> i32 {
    let dc = &*(dc as *mut Dc);
    let (Some(ctx), s) = (dc.ctx.as_deref(), text(s)) else {
        return 0;
    };
    let &Object::Font {
        size,
        bold,
        symbols,
    } = &*(dc.font as *const Object)
    else {
        return 0;
    };
    let r = bounds(&*rect);
    if s.is_empty() || r.size.width <= 0. {
        return 0;
    }
    autoreleasepool(|_| {
        if symbols {
            if let Some(name) = s.chars().next().and_then(symbol) {
                draw_symbol(ctx, name, r, size, dc.color);
            }
            return 0;
        }
        let font = NSFont::systemFontOfSize_weight(
            size,
            if bold {
                NSFontWeightSemibold
            } else {
                NSFontWeightRegular
            },
        );
        let font: &CTFont = (*font).as_ref();
        let Some(mut text) = line(&s, font, dc.color) else {
            return 0;
        };
        let (mut up, mut down) = (0., 0.);
        let mut width = text.typographic_bounds(&mut up, &mut down, null_mut());
        if width > r.size.width {
            let dots = line("…", font, dc.color);
            if let Some(short) =
                text.truncated_line(r.size.width, CTLineTruncationType::End, dots.as_deref())
            {
                text = short;
                width = text.typographic_bounds(&mut up, &mut down, null_mut());
            }
        }
        let free = (r.size.width - width).max(0.);
        let x = r.origin.x
            + if flags & DT_CENTER != 0 {
                free / 2.
            } else if flags & DT_RIGHT != 0 {
                free
            } else {
                0.
            };
        let y = r.origin.y + (r.size.height - up - down) / 2. + up;
        CGContext::set_text_matrix(
            Some(ctx),
            CGAffineTransform {
                a: 1.,
                b: 0.,
                c: 0.,
                d: -1.,
                tx: 0.,
                ty: 0.,
            },
        );
        CGContext::set_text_position(Some(ctx), x, y.round());
        text.draw(ctx);
        (up + down) as i32
    })
}
/// Images count rows from the bottom, so they are turned over in place.
fn draw_image(ctx: &CGContext, r: CGRect, image: &CGImage) {
    CGContext::save_g_state(Some(ctx));
    CGContext::set_interpolation_quality(Some(ctx), CGInterpolationQuality::High);
    CGContext::translate_ctm(Some(ctx), r.origin.x, r.origin.y + r.size.height);
    CGContext::scale_ctm(Some(ctx), 1., -1.);
    CGContext::draw_image(
        Some(ctx),
        area(0., 0., r.size.width, r.size.height),
        Some(image),
    );
    CGContext::restore_g_state(Some(ctx));
}
/// Copies the whole source, which is all the interface needs.
#[allow(clippy::too_many_arguments)]
pub unsafe fn BitBlt(
    to: HDC,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    from: HDC,
    _: i32,
    _: i32,
    _: ROP_CODE,
) -> BOOL {
    let to = (*(to as *mut Dc)).ctx.as_deref();
    let image = CGBitmapContextCreateImage((*(from as *mut Dc)).ctx.as_deref());
    let (Some(ctx), Some(image)) = (to, image) else {
        return 0;
    };
    draw_image(ctx, area(x.into(), y.into(), w.into(), h.into()), &image);
    1
}
/// Draws 32-bit pixels whose first row is the top one.
#[allow(clippy::too_many_arguments)]
pub unsafe fn StretchDIBits(
    dc: HDC,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    _: i32,
    _: i32,
    from_w: i32,
    from_h: i32,
    bits: *const c_void,
    _: *const BITMAPINFO,
    _: DIB_USAGE,
    _: ROP_CODE,
) -> i32 {
    let Some(ctx) = (*(dc as *mut Dc)).ctx.as_deref() else {
        return 0;
    };
    // The context only reads these pixels while the image is made.
    let source = CGBitmapContextCreate(
        bits as *mut c_void,
        from_w as usize,
        from_h as usize,
        8,
        from_w as usize * 4,
        Some(&space()),
        CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0,
    );
    let Some(image) = CGBitmapContextCreateImage(source.as_deref()) else {
        return 0;
    };
    draw_image(ctx, area(x.into(), y.into(), w.into(), h.into()), &image);
    h
}

#[test]
fn pixels_keep_their_place_and_colour() {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let bitmap = CreateCompatibleBitmap(dc, 40, 20);
        SelectObject(dc, bitmap);
        let brush = CreateSolidBrush(0x302010);
        SelectObject(dc, brush);
        // GDI needs one more pixel at the right and the bottom.
        RoundRect(dc, 0, 0, 41, 21, 0, 0);
        let dot = [1u8, 2, 3, 0].repeat(4);
        StretchDIBits(
            dc, 30, 2, 2, 2, 0, 0, 2, 2, dot.as_ptr() as _, null(), DIB_RGB_COLORS, SRCCOPY,
        );
        let ctx = (*(dc as *mut Dc)).ctx.clone();
        let data = objc2_core_graphics::CGBitmapContextGetData(ctx.as_deref()) as *const u8;
        let row = objc2_core_graphics::CGBitmapContextGetBytesPerRow(ctx.as_deref());
        let at = |x: usize, y: usize| {
            let p = data.add(y * row + x * 4);
            [*p, *p.add(1), *p.add(2)]
        };
        assert_eq!(at(0, 0), [0x30, 0x20, 0x10]);
        assert_eq!(at(39, 19), [0x30, 0x20, 0x10]);
        assert_eq!(at(30, 2), [1, 2, 3]);
        assert_eq!(at(31, 3), [1, 2, 3]);
        assert_eq!(at(30, 17), [0x30, 0x20, 0x10]);
        DeleteDC(dc);
        DeleteObject(bitmap);
        DeleteObject(brush);
    }
}
#[test]
fn every_glyph_has_a_symbol() {
    for source in [include_str!("../ui/canvas.rs"), include_str!("../ui/library.rs")] {
        for part in source.split("\\u{").skip(1) {
            let code = u32::from_str_radix(part.split('}').next().unwrap(), 16).unwrap();
            let name = symbol(char::from_u32(code).unwrap()).expect(part);
            assert!(
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(name),
                    None
                )
                .is_some(),
                "{name}"
            );
        }
    }
}
