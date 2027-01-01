use super::*;
mod maker;
mod share;
const GREY: u32 = 0xc3b6c5;
const SIDE: u32 = 0x221d23;
const WINE: u32 = 0x291039;
const ROSE: u32 = 0x915cda;
const LINE: u32 = 0x39323e;
const ACCENT: u32 = 0xb69aff;
const BURGUNDY: u32 = 0x200080;
const BERRY: u32 = 0x5930b9;
const WASH: u32 = 0x321945;
const C: u32 = DT_CENTER;
const L: u32 = DT_LEFT;
const R: u32 = DT_RIGHT;

// Indexed like dsp::NAMES, independent of sort order and filtering.
const EFFECT_DETAILS: [(&str, &str); dsp::NAMES.len()] = [
    ("Original", "Asli"),
    ("Metallic", "Metalik"),
    ("Narrow band", "Pita sempit"),
    ("Repeats", "Pantulan"),
    ("Lower pitch", "Nada rendah"),
    ("Higher pitch", "Nada tinggi"),
    ("Overdrive", "Overdrive"),
    ("Deep growl", "Geraman"),
    ("Squeaky", "Melengking"),
    ("Muffled", "Teredam"),
    ("Reverb", "Gema"),
    ("Warble", "Bergetar"),
    ("", ""),
    ("Vocoder", "Vocoder"),
    ("Denoise", "Reduksi derau"),
];

fn matches_effect(i: usize, language: Language, query: &str) -> bool {
    let (en, id) = EFFECT_DETAILS[i];
    query.is_empty()
        || dsp::NAMES[i].to_lowercase().contains(query)
        || language.t(en, id).to_lowercase().contains(query)
}

#[test]
fn effect_search_uses_name_and_visible_description() {
    assert!(matches_effect(dsp::CLEAN, Language::Indonesian, "clean"));
    assert!(matches_effect(dsp::CLEAN, Language::Indonesian, "derau"));
    assert!(matches_effect(dsp::CLEAN, Language::English, "denoise"));
    assert!(!matches_effect(dsp::CLEAN, Language::English, "robot"));
}

// Each top-level heading starts one translation. Keep the original line breaks
// so the same offline text fits the single-line renderer on both platforms.
fn notice_lines(tab: i32, language: Language) -> impl Iterator<Item = &'static str> {
    let source = match tab {
        65 => include_str!("../../PRIVACY.md"),
        66 => include_str!("../../TERMS.md"),
        _ => unreachable!(),
    };
    let (en, id) = source.split_at(source.find("\n# ").expect("Indonesian heading"));
    language.t(en, id).trim().lines().filter(|line| !line.is_empty())
}

#[test]
fn notices_fit_between_settings_and_status() {
    for tab in [65, 66] {
        for language in [Language::English, Language::Indonesian] {
            let mut lines = notice_lines(tab, language);
            assert!(lines.next().unwrap().starts_with("# "));
            let (headers, body): (Vec<_>, Vec<_>) = lines.partition(|s| s.starts_with("## "));
            assert_eq!(headers.len(), 3);
            assert!(body[0].contains(language.t("Updated", "Diperbarui")));
            assert!(body.iter().all(|s| s.chars().count() <= 145));
            assert!(116 + 30 + headers.len() * 32 + body.len() * 20 <= 575);
        }
    }
}

/// Voices on one page of the effects.
pub(super) const CARDS: usize = 15;
pub(super) struct Canvas {
    pub dc: HDC,
    pub scale: f32,
    pub hits: Vec<(RECT, i32)>,
    pub tab: i32,
    /// What is below the mouse.
    pub hover: i32,
}
pub(super) fn track(tab: i32, id: i32) -> (i32, i32) {
    if id >= PAD_VOLUME {
        (24 + (id - PAD_VOLUME) % 4 * 169 + 14, 87)
    } else if tab == 60 && id == 114 {
        (790, 174)
    } else if tab == 60 && (110..=113).contains(&id) {
        (446 + (id - 110) % 2 * 286, 250)
    } else {
        (762, 232)
    }
}
const METER_X: i32 = 52;
const METER_Y: i32 = 184;
const METER_W: i32 = 330;
const METER_H: i32 = 42;

pub(super) fn meter_rect(a: &App) -> RECT {
    RECT {
        left: a.px(METER_X),
        top: a.px(METER_Y),
        right: a.px(METER_X + METER_W),
        bottom: a.px(METER_Y + METER_H),
    }
}
pub(super) unsafe fn draw_meter(dc: HDC, a: &App) {
    let c = Canvas {
        dc,
        scale: a.scale,
        hits: vec![],
        tab: a.tab,
        hover: 0,
    };
    c.block(METER_X, METER_Y, METER_W, METER_H, WINE, 0);
    let idle = [
        4, 8, 14, 8, 6, 12, 20, 32, 18, 10, 16, 28, 44, 30, 18, 32, 52, 36, 20, 12, 24, 36, 18, 8, 6, 14, 24,
        16, 10, 6, 8, 4,
    ];
    for (i, &peak) in a.peaks.iter().enumerate() {
        let (h, color) = if a.live() {
            ((i32::from(peak) / 2).clamp(4, 38), ACCENT)
        } else {
            (idle[i] * 2 / 3, 0x573684)
        };
        c.block(
            METER_X + 7 + i as i32 * 10,
            METER_Y + (METER_H - h) / 2,
            5,
            h,
            color,
            2,
        );
    }
}
impl Canvas {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }
    unsafe fn block(&self, x: i32, y: i32, w: i32, h: i32, color: u32, r: i32) {
        let brush = CreateSolidBrush(color);
        let old = SelectObject(self.dc, brush);
        let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
        let b = self.rect(x, y, w, h);
        RoundRect(
            self.dc,
            b.left,
            b.top,
            b.right + 1,
            b.bottom + 1,
            self.px(r),
            self.px(r),
        );
        SelectObject(self.dc, old);
        SelectObject(self.dc, pen);
        DeleteObject(brush);
    }
    unsafe fn text(&self, s: &str, x: i32, y: i32, width: i32, h: i32, size: i32, color: u32, flags: u32) {
        let family = if size < 0 { "Segoe MDL2 Assets" } else { "Segoe UI" };
        let font = CreateFontW(
            -self.px(size.abs()),
            0,
            0,
            0,
            if size > 0 && size != 13 { 700 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w(family).as_ptr(),
        );
        let old = SelectObject(self.dc, font);
        SetTextColor(self.dc, color);
        let mut buf = w(s);
        DrawTextW(
            self.dc,
            buf.as_mut_ptr(),
            -1,
            &mut self.rect(x, y, width, h),
            flags | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(self.dc, old);
        DeleteObject(font);
    }
    fn hit(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32) {
        self.hits.push((self.rect(x, y, w, h), id))
    }
    unsafe fn btn(&mut self, id: i32, name: &str, x: i32, y: i32, w: i32, h: i32, bg: u32, fg: u32) {
        self.block(x, y, w, h, bg, 14);
        self.text(name, x, y, w, h, 13, fg, C);
        self.hit(id, x, y, w, h)
    }
    unsafe fn icon(&mut self, id: i32, name: &str, x: i32, y: i32, on: bool) {
        self.block(x, y, 36, 36, if on { WASH } else { SIDE }, 18);
        self.text(name, x, y, 36, 36, -17, if on { ACCENT } else { GREY }, C);
        self.hit(id, x, y, 36, 36)
    }
    unsafe fn image(&self, a: &App, id: usize, x: i32, y: i32, side: i32, bg: u32) {
        let n = self.px(side);
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = n;
        info.bmiHeader.biHeight = -n;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut cache = a.cache.borrow_mut();
        let pixels = cache
            .entry((id, n, bg))
            .or_insert_with(|| crate::art::make(id, n as u32, bg));
        StretchDIBits(
            self.dc,
            self.px(x),
            self.px(y),
            n,
            n,
            0,
            0,
            n,
            n,
            pixels.as_ptr() as _,
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
    unsafe fn slider(&mut self, id: i32, label: &str, y: i32, v: usize) {
        let (x, width) = track(self.tab, id);
        let mid = if self.tab == 60 && id == 114 {
            self.text(label, x - 70, y - 12, 60, 24, 13, WHITE, L);
            self.text(&format!("{v}%"), x + width + 8, y - 12, 42, 24, 13, ACCENT, R);
            y
        } else {
            self.text(label, x, y, width - 40, 21, 13, WHITE, L);
            self.text(&format!("{v}%"), x + width - 40, y, 40, 21, 12, ACCENT, R);
            y + 33
        };
        let n = (v as i32 * width + 50) / 100;
        self.block(x, mid - 2, width, 4, 0x514654, 4);
        if n > 0 {
            self.block(x, mid - 2, n, 4, BERRY, 4)
        }
        self.block(x + n - 6, mid - 6, 12, 12, ACCENT, 12);
        self.hit(id, x - 8, mid - 12, width + 16, 24)
    }
    unsafe fn toggle(&mut self, id: i32, x: i32, y: i32, width: i32, name: &str, on: bool) {
        self.block(x, y + 9, 36, 20, if on { BERRY } else { 0x6d5d70 }, 20);
        self.block(x + if on { 19 } else { 3 }, y + 12, 14, 14, WHITE, 14);
        self.text(name, x + 45, y, width - 45, 38, 13, WHITE, L);
        self.hit(id, x, y, width, 38);
    }
    unsafe fn radio(&mut self, id: i32, x: i32, y: i32, width: i32, name: &str, on: bool) {
        let bg = if on { WASH } else { SIDE };
        self.block(x, y, width, 37, bg, 16);
        self.block(x + 13, y + 10, 16, 16, if on { ACCENT } else { GREY }, 16);
        self.block(x + 15, y + 12, 12, 12, bg, 12);
        if on {
            self.block(x + 18, y + 15, 6, 6, ACCENT, 6)
        }
        self.text(
            name,
            x + 42,
            y,
            width - 52,
            37,
            13,
            if on { ACCENT } else { WHITE },
            L,
        );
        self.hit(id, x, y, width, 37);
    }
    pub unsafe fn paint(&mut self, a: &App) {
        let l = a.p.language;
        SetBkMode(self.dc, TRANSPARENT as _);
        self.block(0, 0, 1040, 650, BG, 0);
        self.block(0, 0, 1040, 43, SIDE, 0);
        self.block(0, 43, 1040, 1, LINE, 0);
        self.block(LEAD + 18, 6, 31, 31, BURGUNDY, 14);
        for (i, (y, h)) in [(8, 6), (5, 14), (11, 14), (5, 14), (8, 6)]
            .into_iter()
            .enumerate()
        {
            self.block(LEAD + 20 + i as i32 * 6, y + 6, 3, h, 0xEBdfff, 2)
        }
        self.text("VoiceRust", LEAD + 59, 0, 110, 42, 20, WHITE, L);
        self.text(
            concat!("v", env!("CARGO_PKG_VERSION")),
            LEAD + 169,
            2,
            65,
            40,
            11,
            GREY,
            L,
        );
        for (id, x, width, label) in [
            (60, 346, 126, l.t("Voice Effects", "Efek Suara")),
            (crate::ui::maker::TAB, 480, 126, crate::ui::maker::TITLE),
            (61, 614, 126, "Soundboard"),
            (71, 748, 94, l.t("Library", "Pustaka")),
            (64, 896, 44, "\u{e713}"),
        ] {
            let gear = id == 64;
            let active = a.tab == id || (gear && (62..=66).contains(&a.tab));
            if active {
                let edge = if gear { 8 } else { 18 };
                self.block(x + edge, 40, width - 2 * edge, 3, ACCENT, 3)
            }
            let size = if gear { -18 } else { 14 };
            self.text(label, x, 5, width, 33, size, if active { WHITE } else { GREY }, C);
            self.hit(id, x, 5, width, 33);
        }
        if !MAC {
            self.text("─", 960, 0, 40, 42, 13, GREY, C);
            self.hit(90, 960, 0, 40, 43);
            self.text("×", 1000, 0, 40, 42, 21, GREY, C);
            self.hit(91, 1000, 0, 40, 43);
        }
        if a.updates.visible {
            self.hits.retain(|(_, id)| matches!(id, 90 | 91));
            self.update_popup(a);
        } else if a.share.dialog.is_some() {
            self.hits.retain(|(_, id)| matches!(id, 90 | 91));
            self.share_popup(a);
        } else {
            if !matches!(a.tab, 60 | 62 | 65..=67) {
                self.block(736, 66, 280, 509, LINE, 28);
                self.block(737, 67, 278, 507, SIDE, 26);
            }
            match a.tab {
                60 => self.voice(a),
                61 => self.board(a),
                71 => self.library(a),
                crate::ui::maker::TAB => self.maker(a),
                _ => self.settings(a),
            }
        }
        self.block(0, 596, 1040, 1, LINE, 0);
        self.block(0, 597, 1040, 53, SIDE, 0);
        let enabled = a.p.enabled || a.holds.voice;
        let monitor = a.p.hear && a.p.monitor.is_some() && a.has_cable();
        for (id, x, name, on) in [
            (26, 24, l.t("Mic Input", "Mikrofon"), a.live()),
            (85, 224, l.t("Voice Changer", "Pengubah suara"), enabled),
            (502, 424, l.t("Mic Monitor", "Monitor mic"), monitor),
        ] {
            let fill = if !on {
                LINE
            } else if id == 26 {
                BURGUNDY
            } else {
                WASH
            };
            self.block(x, 605, 180, 36, fill, 12);
            self.block(x + 13, 619, 8, 8, if on { ACCENT } else { GREY }, 8);
            self.text(name, x + 30, 605, 104, 36, 13, WHITE, L);
            let state = if on {
                l.t("ON", "AKTIF")
            } else if id == 26 && a.waiting() {
                l.t("WAIT", "TUNGGU")
            } else {
                l.t("OFF", "MATI")
            };
            self.text(state, x + 110, 605, 60, 36, 11, if on { ACCENT } else { GREY }, R);
            self.hit(id, x, 605, 180, 36);
        }
        if a.tab == 60 {
            self.slider(114, "Volume", 623, a.p.mic)
        }
        let ptt = a.p.talk_key().is_some();
        let (mark, color) = if a.holds.bleep {
            ("BLEEP", ACCENT)
        } else if a.holds.mute || a.muted && !ptt {
            (l.t("MUTED", "BISU"), ACCENT)
        } else if a.talk.open && a.live() {
            (l.t("TALK", "BICARA"), ACCENT)
        } else if ptt {
            ("PTT", GREY)
        } else {
            ("", GREY)
        };
        self.text(mark, 626, 604, 76, 38, 14, color, L);
        if a.share.dialog.is_none() {
            self.text(&a.status, 24, 575, 990, 21, 13, GREY, L);
        }
    }
    unsafe fn voice(&mut self, a: &App) {
        let l = a.p.language;
        self.effect_strip(a);
        self.text(l.t("Voice Effects", "Efek Suara"), 24, 256, 170, 48, 23, WHITE, L);
        self.block(596, 262, 328, 36, 0, 14);
        self.hit(86, 596, 262, 328, 36);
        self.text("\u{e721}", 600, 262, 32, 36, -15, GREY, C);
        self.icon(80, "\u{e8cb}", 934, 262, a.alpha);
        self.icon(81, if a.only { "\u{e735}" } else { "\u{e734}" }, 980, 262, a.only);
        let mut buf = [0u16; 96];
        let n = GetWindowTextW(a.item(14), buf.as_mut_ptr(), 96);
        let query = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
        // Custom voices follow the built-in effects.
        let all = dsp::NAMES.len() + a.p.voices.len();
        let count = all - 1;
        let name = |i: usize| match i.checked_sub(dsp::NAMES.len()) {
            Some(i) => a.p.voices[i].name.as_str(),
            None => dsp::NAMES[i],
        };
        let matches = |i: usize| match i.checked_sub(dsp::NAMES.len()) {
            Some(n) => {
                let own = l.t("My voice", "Suara saya").to_lowercase();
                (!a.only || a.p.voices[n].star)
                    && (own.contains(&query) || name(i).to_lowercase().contains(&query))
            }
            None => i != dsp::RETIRED && (!a.only || a.p.stars[i]) && matches_effect(i, l, &query),
        };
        let mut ids: Vec<_> = (0..all).filter(|&i| matches(i)).collect();
        if a.alpha {
            ids.sort_by_key(|&i| name(i).to_lowercase())
        } else {
            ids.sort_by_key(|&i| (i != 0, i != dsp::CLEAN, i < dsp::NAMES.len()))
        }
        self.text(&format!("{:02} / {count:02}", ids.len()), 196, 257, 90, 48, 13, GREY, L);
        let pages = ids.len().div_ceil(CARDS).max(1);
        let page = a.effect_page.min(pages - 1);
        let hint = if pages > 1 {
            self.btn(82, "‹", 476, 265, 32, 30, if page > 0 { LINE } else { SIDE }, WHITE);
            self.text(&format!("{} / {pages}", page + 1), 508, 265, 44, 30, 13, GREY, C);
            let more = page + 1 < pages;
            self.btn(88, "›", 552, 265, 32, 30, if more { LINE } else { SIDE }, WHITE);
            if !more {
                // Nothing follows, so the button only shows where it was.
                self.hits.pop();
            }
            l.t("Right-click to add a shortcut", "Klik kanan untuk pintasan")
        } else {
            l.t("Right-click an effect to add a shortcut", "Klik kanan efek untuk menambah pintasan")
        };
        self.text(hint, 290, 257, if pages > 1 { 182 } else { 296 }, 48, 13, GREY, L);
        if ids.is_empty() {
            self.text(
                l.t("No matching effects", "Tidak ada efek yang cocok"),
                24,
                412,
                992,
                40,
                16,
                GREY,
                C,
            );
        }
        for (j, &i) in ids.iter().skip(page * CARDS).take(CARDS).enumerate() {
            let own = i.checked_sub(dsp::NAMES.len());
            let voice = own.map(|i| &a.p.voices[i]);
            let x = 24 + (j % 5) as i32 * 200;
            let y = 315 + (j / 5) as i32 * 89;
            let selected = match voice {
                Some(v) => a.p.custom == Some(v.id),
                None => a.p.custom.is_none() && a.p.mode == i,
            };
            let fill = if selected { WASH } else { SIDE };
            if selected {
                self.block(x, y, 192, 80, ROSE, 20);
            }
            let b = if selected { 2 } else { 0 };
            self.block(x + b, y + b, 192 - b * 2, 80 - b * 2, fill, 18);
            self.image(a, voice.map_or(i, |v| v.icon), x + 9, y + 11, 58, fill);
            if selected {
                self.block(x + 47, y + 48, 19, 19, ACCENT, 19);
                self.text("\u{e73e}", x + 47, y + 48, 19, 19, -11, BG, C);
            }
            let (owner, key) = match own {
                Some(n) => (shortcuts::VOICES + n, a.p.voices[n].key),
                None => (shortcuts::EFFECT + i, a.p.effect_keys[i]),
            };
            let top = y + if key.is_some() { 8 } else { 17 };
            self.text(name(i), x + 76, top, 112, 25, 15, WHITE, L);
            if let Some(key) = key {
                let color = if a.taken.contains(&owner) {
                    0x7070ff
                } else if a.p.shortcuts {
                    ACCENT
                } else {
                    GREY
                };
                self.text(&key.name(), x + 76, y + 53, 110, 18, 11, color, L);
            }
            let (en, id) = match own {
                Some(_) => ("My voice", "Suara saya"),
                None => EFFECT_DETAILS[i],
            };
            self.text(
                if a.capture == Some(owner) {
                    l.t("Press a key…", "Tekan tombol…")
                } else {
                    l.t(en, id)
                },
                x + 76,
                top + 25,
                103,
                20,
                13,
                if selected { ACCENT } else { GREY },
                L,
            );
            if voice.map_or_else(|| a.p.stars[i], |v| v.star) {
                self.text("\u{e735}", x + 167, y + 5, 18, 18, -11, ACCENT, C);
            }
            let id = own.map_or(400 + i as i32, |n| crate::ui::maker::PICK + n as i32);
            self.hit(id, x, y, 192, 80);
        }
    }

    unsafe fn effect_strip(&mut self, a: &App) {
        let l = a.p.language;
        let i = a.p.mode;
        let custom = a.p.chosen();
        self.block(24, 62, 992, 180, SIDE, 28);
        self.block(24, 62, 390, 180, WINE, 28);
        self.block(388, 62, 26, 180, WINE, 0);
        self.image(a, custom.map_or(i, |v| v.icon), 42, 72, 110, WINE);
        let mode = if a.p.enabled || a.holds.voice {
            l.t("EFFECT ON", "EFEK AKTIF")
        } else {
            l.t("BYPASS", "EFEK MATI")
        };
        self.text(mode, 166, 86, 174, 22, 11, ACCENT, L);
        let name = custom.map_or(dsp::NAMES[i], |v| &v.name);
        // Names of custom voices can be longer.
        let size = if name.chars().count() > 12 { 19 } else { 29 };
        self.text(name, 165, 105, 226, 44, size, WHITE, L);
        let input = if let Some(key) = a.p.talk_key().filter(|_| a.live()) {
            localized!(l, "Hold {} to talk", "Tahan {} untuk bicara", key.name())
        } else if a.live() {
            l.t("Mic on", "Mikrofon aktif").into()
        } else if a.waiting() {
            l.t("Waiting for device", "Menunggu perangkat").into()
        } else {
            l.t("Mic off", "Mikrofon mati").into()
        };
        let detail = match &a.p.adapted {
            Some((name, _)) => format!("{} · {name}", l.t("Local profile", "Profil lokal")),
            None => input,
        };
        self.text(&detail, 166, 150, 225, 22, 13, GREY, L);
        let fav = custom.map_or_else(|| a.p.stars[i], |v| v.star);
        self.icon(83, if fav { "\u{e735}" } else { "\u{e734}" }, 354, 78, fav);
        draw_meter(self.dc, a);
        if let Some(v) = custom {
            return self.voice_strip(l, v);
        }
        self.text(
            l.t("Tone controls", "Kontrol nada"),
            446,
            74,
            238,
            32,
            17,
            WHITE,
            L,
        );
        let labels = match i {
            dsp::DISTORTION => ["Drive", "Volume", l.t("Intelligibility", "Kejelasan"), "Mix"],
            dsp::CLEAN => [
                l.t("Noise reduction", "Reduksi derau"),
                l.t("Leveling", "Perataan"),
                l.t("Clarity", "Kejernihan"),
                "Mix",
            ],
            _ => ["Bass", "Middle", "Treble", "Mix"],
        };
        for (j, name) in labels.iter().enumerate() {
            self.slider(110 + j as i32, name, 116 + j as i32 / 2 * 60, a.p.eq()[j])
        }
        self.btn(
            84,
            if a.p.adapted.is_some() {
                l.t("Remove local profile", "Lepas profil lokal")
            } else {
                l.t("Reset", "Atur ulang")
            },
            806,
            76,
            176,
            29,
            LINE,
            WHITE,
        )
    }
    /// What a custom voice consists of, in place of the tone controls.
    unsafe fn voice_strip(&mut self, l: Language, v: &crate::voice::Voice) {
        self.text(l.t("My voice", "Suara saya"), 446, 74, 238, 32, 17, WHITE, L);
        let edit = l.t("Edit voice", "Ubah suara");
        self.btn(crate::ui::maker::EDIT_THIS, edit, 806, 76, 176, 29, ACCENT, BG);
        let blocks = v.blocks();
        let active: Vec<_> = blocks.iter().filter(|b| b.on).collect();
        let mode = if v.advanced {
            l.t("Advanced", "Lanjutan")
        } else {
            l.t("Simple", "Simpel")
        };
        let count = active.len();
        let about = localized!(l, "{mode} · {count} effects", "{mode} · {count} efek");
        self.text(&about, 446, 106, 340, 24, 13, GREY, L);
        let (mut x, mut y) = (446, 142);
        for b in active {
            let (en, id) = b.kind.spec().name;
            let name = l.t(en, id);
            let width = 24 + name.chars().count() as i32 * 7;
            if x + width > 986 {
                (x, y) = (446, y + 31);
            }
            if y > 210 {
                break;
            }
            self.block(x, y, width, 25, LINE, 12);
            self.text(name, x, y, width, 25, 13, WHITE, C);
            x += width + 8;
        }
    }
    unsafe fn profile_picker(&mut self, a: &App) {
        let open = a.board_cursor.is_some();
        self.block(762, 125, 232, 44, if open { ACCENT } else { 0x57415e }, 18);
        self.block(763, 126, 230, 42, BG, 16);
        self.block(771, 134, 26, 26, BURGUNDY, 12);
        for (i, h) in [7, 15, 10, 13].into_iter().enumerate() {
            self.block(777 + i as i32 * 4, 147 - h / 2, 2, h, 0xebdfff, 2);
        }
        self.text(a.p.board_title(), 808, 125, 151, 44, 14, WHITE, L);
        self.text(
            if open { "\u{e70e}" } else { "\u{e70d}" },
            961,
            125,
            26,
            44,
            -12,
            ACCENT,
            C,
        );
        self.hit(17, 762, 125, 232, 44);
        let Some(cursor) = a.board_cursor else { return };
        let count = a.p.other_boards.len() + 1;
        let start = cursor / settings::PAGE * settings::PAGE;
        let rows = (count - start).min(settings::PAGE);
        let height = rows as i32 * 39 + 12;
        self.block(762, 175, 232, height, LINE, 18);
        self.block(763, 176, 230, height - 2, BG, 16);
        for row in 0..rows {
            let i = start + row;
            let y = 181 + row as i32 * 39;
            let selected = i == a.p.board_index;
            if i == cursor {
                self.block(768, y, 220, 37, WASH, 13)
            }
            self.text(
                a.p.board_label(i),
                780,
                y,
                174,
                37,
                13,
                if selected { ACCENT } else { WHITE },
                L,
            );
            if selected {
                self.text("\u{e73e}", 957, y, 25, 37, -14, ACCENT, C)
            }
            self.hit(630 + row as i32, 768, y, 220, 37);
        }
        if count > settings::PAGE {
            let y = 184 + height;
            if start > 0 {
                self.btn(638, "‹", 762, y, 40, 32, LINE, WHITE)
            }
            self.text(
                &format!(
                    "{} / {}",
                    start / settings::PAGE + 1,
                    count.div_ceil(settings::PAGE)
                ),
                803,
                y,
                150,
                32,
                13,
                GREY,
                C,
            );
            if start + rows < count {
                self.btn(639, "›", 954, y, 40, 32, LINE, WHITE)
            }
        }
    }
    unsafe fn board(&mut self, a: &App) {
        let l = a.p.language;
        self.text("Soundboard", 24, 65, 210, 44, 25, WHITE, L);
        if let Some(pack) = &a.pack {
            let n = pack.progress();
            self.text(&localized!(l,"Downloading {n} / 100","Mengunduh {n} / 100"),253,65,320,44,13,ACCENT,C);
        } else if a.editing.is_none() && !a.confirming_delete {
            if a.p.popular_index().is_none() {
                self.btn(720, l.t("Get 100 clips · Includes explicit audio", "Unduh 100 klip · Termasuk konten eksplisit"), 253,69,320,36,WASH,ACCENT);
            }
        }
        self.text(
            &format!("{} / {}", a.p.pads.iter().flatten().count(), a.p.pads.len()),
            582,
            65,
            130,
            44,
            14,
            GREY,
            R,
        );
        let saved = SaveDC(self.dc);
        let view = self.rect(24, TRACK_TOP, 688, VIEW);
        IntersectClipRect(self.dc, view.left, view.top, view.right, view.bottom);
        let start = self.hits.len();
        for (k, path) in
            a.p.pads
                .iter()
                .enumerate()
                .skip((a.scroll / ROW) as usize * 4)
                .take(16)
        {
            let id = k as i32;
            let x = 24 + id % 4 * 169;
            let y = TRACK_TOP + 3 + id / 4 * ROW - a.scroll;
            if y + 145 <= TRACK_TOP || y >= TRACK_TOP + VIEW {
                continue;
            }
            let active = a.audio.as_ref().is_some_and(|p| p.sounding(Some(k)));
            let name = path
                .as_ref()
                .and_then(|p| p.file_stem())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("Slot {}", k + 1));
            let color = if active {
                ACCENT
            } else if path.is_some() {
                WASH
            } else {
                SIDE
            };
            self.block(x, y, 156, 115, color, 22);
            self.hit(pad_id(k, PLAY), x, y, 156, 115);
            let fg = if active { BG } else { WHITE };
            if path.is_none() {
                self.text(&format!("{:02}", k + 1), x + 12, y + 7, 54, 23, 12, GREY, L);
                self.block(x + 59, y + 27, 38, 38, LINE, 38);
                self.text("\u{e710}", x + 59, y + 27, 38, 38, -16, ACCENT, C);
                self.text(l.t("Add clip", "Tambah klip"), x, y + 74, 156, 24, 13, WHITE, C);
            } else {
                let owner = shortcuts::pad_owner(k);
                self.text(
                    &format!("{:02}", k + 1),
                    x + 12,
                    y + 7,
                    30,
                    34,
                    12,
                    if active { BG } else { ACCENT },
                    L,
                );
                if let Some(key) = a.p.keys[owner] {
                    self.text(
                        &key.name(),
                        x + 40,
                        y + 7,
                        106,
                        34,
                        11,
                        if active {
                            BG
                        } else if a.taken.contains(&owner) {
                            0x7070ff
                        } else if a.p.shortcuts {
                            ACCENT
                        } else {
                            GREY
                        },
                        R,
                    )
                }
                self.text(&name, x + 12, y + 41, 132, 26, 14, fg, L);
                let slider = PAD_VOLUME + id;
                let (left, width) = track(a.tab, slider);
                let v = a.p.pad_volumes[k];
                let n = (width * v as i32 + 50) / 100;
                self.block(
                    left,
                    y + 88,
                    width,
                    4,
                    if active { 0x92627b } else { 0x614c61 },
                    4,
                );
                if n > 0 {
                    self.block(left, y + 88, n, 4, if active { BURGUNDY } else { BERRY }, 4)
                }
                self.block(left + n - 5, y + 85, 10, 10, if active { BG } else { ACCENT }, 10);
                self.text(&format!("{v}%"), x + 108, y + 76, 39, 28, 12, fg, R);
                self.hit(slider, x + 5, y + 72, 146, 37);
                for (op, offset, glyph) in [
                    (EDIT, 0, "\u{e70f}"),
                    (CLEAR, 53, "\u{e74d}"),
                    (BIND, 106, "\u{e765}"),
                ] {
                    let waiting = op == BIND && a.capture == Some(owner);
                    let color = if waiting {
                        BG
                    } else if op == CLEAR {
                        0x9993ff
                    } else if op == BIND && a.p.keys[owner].is_some() {
                        ACCENT
                    } else {
                        WHITE
                    };
                    self.block(
                        x + offset,
                        y + 120,
                        50,
                        25,
                        if waiting { ACCENT } else { LINE },
                        12,
                    );
                    self.text(glyph, x + offset, y + 120, 50, 25, -15, color, C);
                    self.hit(pad_id(k, op), x + offset, y + 120, 50, 25);
                }
            }
        }
        if a.p.pads.len() < MAX_SLOTS {
            let index = a.p.pads.len() as i32;
            let x = 24 + index % 4 * 169;
            let y = TRACK_TOP + 3 + index / 4 * ROW - a.scroll;
            if y + 115 > TRACK_TOP && y < TRACK_TOP + VIEW {
                self.block(x, y, 156, 115, 0x593659, 22);
                self.block(x + 1, y + 1, 154, 113, WASH, 20);
                self.text("\u{e710}", x, y + 16, 156, 44, -22, ACCENT, C);
                self.text(l.t("Add slot", "Tambah slot"), x, y + 62, 156, 30, 14, ACCENT, C);
                self.hit(640, x, y, 156, 115);
            }
        }
        RestoreDC(self.dc, saved);
        for (r, _) in &mut self.hits[start..] {
            r.top = r.top.max(view.top);
            r.bottom = r.bottom.min(view.bottom)
        }
        if a.max_scroll() > 0 {
            self.block(706, TRACK_TOP, 6, VIEW, LINE, 6);
            self.block(706, TRACK_TOP + a.thumb_top(), 6, a.thumb(), GREY, 6);
            self.hit(117, 699, TRACK_TOP, 20, VIEW);
        }
        self.text(l.t("Profile", "Profil"), 762, 81, 150, 35, 21, WHITE, L);
        self.text(
            &format!("{} / {}", a.p.board_index + 1, a.p.other_boards.len() + 1),
            915,
            81,
            79,
            35,
            13,
            GREY,
            R,
        );
        let danger = 0x9993ff;
        if a.confirming_delete {
            self.text(
                l.t("Delete this profile?", "Hapus profil ini?"),
                762,
                124,
                232,
                26,
                16,
                danger,
                L,
            );
            self.text(a.p.board_title(), 762, 152, 232, 26, 14, WHITE, L);
            self.text(
                l.t(
                    "Slots and shortcuts will be lost.",
                    "Slot dan pintasan akan hilang.",
                ),
                762,
                185,
                232,
                21,
                13,
                GREY,
                L,
            );
            self.text(
                l.t("Audio files will be kept.", "Berkas audio tetap tersimpan."),
                762,
                206,
                232,
                21,
                13,
                GREY,
                L,
            );
            self.btn(625, l.t("Cancel", "Batal"), 762, 269, 110, 35, LINE, WHITE);
            self.btn(627, l.t("Delete", "Hapus"), 884, 269, 110, 35, danger, BG);
        } else if a.editing.is_some() {
            self.block(762, 144, 232, 44, 0, 14);
            self.btn(624, l.t("Save", "Simpan"), 762, 202, 110, 35, ACCENT, BG);
            self.btn(625, l.t("Cancel", "Batal"), 884, 202, 110, 35, LINE, WHITE);
        } else {
            self.profile_picker(a);
            if a.board_cursor.is_some() {
                return;
            }
            self.btn(622, l.t("New", "Baru"), 762, 181, 142, 36, BURGUNDY, WHITE);
            self.block(912, 181, 36, 36, LINE, 14);
            self.text("\u{e72d}", 912, 181, 36, 36, -16, WHITE, C);
            self.hit(crate::ui::share::SHARE_BOARD, 912, 181, 36, 36);
            self.block(958, 181, 36, 36, LINE, 14);
            self.text("\u{e70f}", 958, 181, 36, 36, -16, WHITE, C);
            self.hit(623, 958, 181, 36, 36);
            if a.p.other_boards.is_empty() {
                self.text(
                    l.t("Keep at least one profile", "Sisakan minimal satu profil"),
                    762,
                    228,
                    232,
                    35,
                    13,
                    GREY,
                    C,
                );
            } else {
                self.btn(
                    626,
                    l.t("Delete profile", "Hapus profil"),
                    762,
                    228,
                    232,
                    35,
                    0x291c39,
                    danger,
                );
            }
        }
        self.block(762, 313, 232, 1, LINE, 0);
        self.slider(115, l.t("Profile volume", "Volume profil"), 329, a.p.sound);
        let playing = a.playing();
        let running = playing && !a.audio.as_ref().is_some_and(Audio::paused);
        self.block(762, 390, 110, 40, BURGUNDY, 16);
        self.text(
            if running { "\u{e769}" } else { "\u{e768}" },
            762,
            390,
            110,
            40,
            -18,
            WHITE,
            C,
        );
        self.hit(36, 762, 390, 110, 40);
        self.block(884, 390, 110, 40, LINE, 16);
        self.block(932, 403, 14, 14, if playing { WHITE } else { GREY }, 4);
        self.hit(35, 884, 390, 110, 40);
        self.toggle(
            331,
            762,
            462,
            232,
            l.t("Global shortcuts", "Pintasan global"),
            a.p.shortcuts,
        );
        self.toggle(336, 762, 510, 232, l.t("Overlap clips", "Tumpuk klip"), a.p.overlap);
    }
    unsafe fn settings(&mut self, a: &App) {
        let l = a.p.language;
        for (id, name, x) in [
            (64, "Audio", 24),
            (62, l.t("General", "Umum"), 138),
            (63, l.t("Keybinds", "Pintasan"), 252),
        ] {
            // Privacy and terms are opened from General, which also leads back.
            let active = a.tab == id || (id == 62 && matches!(a.tab, 65 | 66));
            self.btn(
                id,
                name,
                x,
                66,
                104,
                36,
                if active { WASH } else { SIDE },
                if active { ACCENT } else { GREY },
            );
        }
        if matches!(a.tab, 65 | 66) {
            return self.notice(a);
        }
        if a.tab == 62 {
            return self.general(a);
        }
        if a.tab == 63 {
            return self.keybinds(a);
        }
        self.icon(73, "\u{e72c}", 676, 66, true);
        for side in 0..2 {
            let top = 117 + side as i32 * 210;
            let (items, selected) = a.options(side);
            let page = a.device_page[side];
            let id = 608 + side as i32 * 2;
            self.text(
                if side == 0 {
                    l.t("Input", "Masukan")
                } else {
                    l.t("Output", "Keluaran")
                },
                24,
                top,
                300,
                30,
                18,
                WHITE,
                L,
            );
            if items.len() > 4 {
                if page > 0 {
                    self.btn(id, "‹", 590, top, 32, 29, LINE, WHITE)
                }
                self.text(
                    &format!("{} / {}", page + 1, items.len().div_ceil(4)),
                    622,
                    top,
                    58,
                    29,
                    13,
                    GREY,
                    C,
                );
                if (page + 1) * 4 < items.len() {
                    self.btn(id + 1, "›", 680, top, 32, 29, LINE, WHITE)
                }
            }
            for (row, item) in items.iter().skip(page * 4).take(4).enumerate() {
                let list = if side == 0 { &a.inputs } else { &a.ears };
                let label = match item {
                    None => l.t("Off", "Mati").to_string(),
                    Some(n) if n.is_empty() => if MAC {
                        l.t("System default", "Bawaan sistem")
                    } else {
                        l.t("Windows default", "Bawaan Windows")
                    }
                    .to_string(),
                    Some(n) if !list.contains(n) => format!("{} · {n}", l.t("Offline", "Terputus")),
                    Some(n) => n.clone(),
                };
                self.radio(
                    600 + side as i32 * 4 + row as i32,
                    24,
                    top + 36 + row as i32 * 42,
                    688,
                    &label,
                    selected == page * 4 + row,
                );
            }
        }
        let warning = if MAC && !a.has_cable() {
            l.t(
                "Virtual microphone unavailable. Install BlackHole 2ch and refresh this list.",
                "Mikrofon virtual belum tersedia. Pasang BlackHole 2ch, lalu muat ulang daftar ini.",
            )
        } else if MAC && a.lost {
            l.t(
                "Select headphones instead of the virtual device in macOS sound settings.",
                "Pilih headphone sebagai keluaran di pengaturan suara macOS.",
            )
        } else if !a.has_cable() {
            l.t(
                "Virtual microphone unavailable. Install VB-CABLE and restart Windows.",
                "Mikrofon virtual belum tersedia. Pasang VB-CABLE dan mulai ulang Windows.",
            )
        } else if a.lost {
            l.t(
                "Select headphones instead of VB-CABLE in Windows sound settings.",
                "Pilih headphone sebagai keluaran di pengaturan suara Windows.",
            )
        } else {
            ""
        };
        self.text(warning, 24, 543, 688, 32, 13, 0x30a5ff, L);
        self.text("Volume", 762, 81, 232, 35, 21, WHITE, L);
        self.slider(114, l.t("Voice", "Suara"), 146, a.p.mic);
        self.slider(115, l.t("Soundboard", "Klip"), 222, a.p.sound);
        self.slider(116, l.t("Output", "Keluaran"), 298, a.p.monitor_volume);
        if a.has_cable() && a.p.monitor.as_ref().is_some_and(|n| !n.is_empty()) {
            self.toggle(616, 762, 382, 254,
                l.t("Clips use system output", "Klip ikut output sistem"),
                a.p.clips_follow_default);
        }
    }
    unsafe fn notice(&self, a: &App) {
        let mut y = 116;
        for line in notice_lines(a.tab, a.p.language) {
            if let Some(title) = line.strip_prefix("# ") {
                self.text(title, 24, y, 992, 30, 21, WHITE, L);
                y += 30;
            } else if let Some(heading) = line.strip_prefix("## ") {
                self.text(heading, 24, y + 6, 992, 24, 15, ACCENT, L);
                y += 32;
            } else {
                self.text(line, 24, y, 992, 20, 13, WHITE, L);
                y += 20;
            }
        }
    }
    unsafe fn general(&mut self, a: &App) {
        let l = a.p.language;
        let label = if a.updates.release.is_some() {
            l.t("Update ready", "Versi baru")
        } else {
            l.t("Updates", "Pembaruan")
        };
        self.btn(700, label, 826, 134, 190, 36, WASH, ACCENT);
        self.text(l.t("Language", "Bahasa"), 24, 136, 992, 32, 19, WHITE, L);
        self.radio(612, 24, 184, 490, "English", l == Language::English);
        self.radio(613, 526, 184, 490, "Bahasa Indonesia", l == Language::Indonesian);
        self.block(24, 256, 992, 1, LINE, 0);
        self.text(
            l.t("Startup and closing", "Saat membuka dan menutup aplikasi"),
            24,
            286,
            992,
            32,
            19,
            WHITE,
            L,
        );
        self.block(24, 334, 992, 94, SIDE, 20);
        self.toggle(
            614,
            42,
            344,
            956,
            l.t("Run in background", "Jalankan di latar belakang"),
            a.p.background,
        );
        let hint = if a.p.background {
            l.t(
                "Closing the window keeps audio and shortcuts active, including the mic if it is on.",
                "Saat jendela ditutup, audio dan pintasan tetap aktif. Mikrofon yang menyala tetap aktif.",
            )
        } else {
            l.t(
                "Closing the window exits VoiceRust and stops all audio and shortcuts.",
                "Menutup jendela akan menghentikan VoiceRust, audio, dan semua pintasan.",
            )
        };
        self.text(hint, 42, 383, 956, 27, 13, GREY, L);
        self.block(24, 440, 992, 94, SIDE, 20);
        self.toggle(
            615,
            42,
            450,
            956,
            l.t(
                "Run on startup",
                if MAC {
                    "Jalankan saat masuk ke Mac"
                } else {
                    "Jalankan saat Windows dimulai"
                },
            ),
            a.startup,
        );
        self.text(
            if MAC {
                l.t(
                    "Open VoiceRust automatically when you log in to this Mac.",
                    "Buka VoiceRust secara otomatis saat Anda masuk ke Mac ini.",
                )
            } else {
                l.t(
                    "Open VoiceRust automatically when you sign in to Windows.",
                    "Buka VoiceRust secara otomatis saat Anda masuk ke Windows.",
                )
            },
            42,
            489,
            956,
            27,
            13,
            GREY,
            L,
        );
        for (id, name, x) in [
            (65, l.t("Privacy Policy", "Kebijakan Privasi"), 24),
            (66, l.t("Terms of Service", "Ketentuan Layanan"), 164),
        ] {
            self.text(name, x, 541, 130, 30, 13, ACCENT, L);
            self.hit(id, x, 541, 130, 30);
        }
    }
    unsafe fn keybinds(&mut self, a: &App) {
        let l = a.p.language;
        self.toggle(
            332,
            762,
            275,
            232,
            l.t("Activation sound", "Bunyi aktivasi"),
            a.p.alert,
        );
        let system = shortcuts::SYSTEM.iter().enumerate().map(|(i, &(owner, name))| {
            (340 + i as i32, owner, l.t(name, shortcuts::ID_NAMES[i]), a.p.keys[owner])
        });
        let talk = (352, shortcuts::TALK, shortcuts::talk_name(l), a.p.talk);
        for (row, (id, owner, name, key)) in std::iter::once(talk).chain(system).enumerate() {
            let y = 119 + row as i32 * 35;
            self.text(name, 24, y, 345, 30, 14, WHITE, L);
            let active = if owner == shortcuts::TALK { a.p.ptt } else { a.p.shortcuts };
            let wait = a.capture == Some(owner);
            let label = if wait {
                l.t("Press a key…", "Tekan tombol…").to_string()
            } else {
                key.map_or_else(|| l.t("Add keybind", "Tambah pintasan").to_string(), |k| k.name())
            };
            self.btn(
                id,
                &label,
                377,
                y,
                335,
                30,
                if wait { ACCENT } else { SIDE },
                if wait {
                    BG
                } else if a.taken.contains(&owner) {
                    0x7070ff
                } else if !active {
                    GREY
                } else {
                    WHITE
                },
            );
        }
        self.text(l.t("Keybinds", "Pintasan"), 762, 81, 232, 35, 21, WHITE, L);
        self.toggle(
            331,
            762,
            131,
            232,
            l.t("Global shortcuts", "Pintasan global"),
            a.p.shortcuts,
        );
        self.toggle(
            333,
            762,
            179,
            232,
            l.t("Room reverb", "Gema ruangan"),
            a.p.ambience,
        );
        self.toggle(334, 762, 227, 232, l.t("Mute", "Bisukan"), a.muted);
        self.toggle(335, 762, 323, 232, shortcuts::talk_name(l), a.p.talk_key().is_some());
        let help = if MAC {
            l.t("Use Ctrl or Option with another\nkey. F1–F20 and numpad keys also\nwork on their own.\n\nEsc cancels. Delete clears a key.\nHold the key for push actions.","Gunakan Ctrl atau Option bersama\ntombol lain. F1–F20 dan numpad\nbisa digunakan sendiri.\n\nEsc untuk batal. Delete untuk hapus.\nTahan tombol untuk aksi sementara.")
        } else {
            l.t("Use Ctrl or Alt with another key.\nF1–F24 and numpad keys also\nwork on their own. Push to talk\naccepts any key.\n\nEsc cancels. Delete clears a key.\nHold the key for push actions.","Gunakan Ctrl atau Alt bersama\ntombol lain. F1–F24 dan numpad\nbisa digunakan sendiri. Tahan untuk\nbicara menerima semua tombol.\n\nEsc untuk batal. Delete untuk hapus.\nTahan tombol untuk aksi sementara.")
        };
        for (i, line) in help.lines().enumerate() {
            self.text(line, 762, 380 + i as i32 * 23, 232, 23, 13, GREY, L)
        }
    }
    unsafe fn library(&mut self, a: &App) {
        let l = a.p.language;
        let lib = &a.library;
        self.text(l.t("Library", "Pustaka"), 24, 65, 150, 44, 25, WHITE, L);
        self.library_views(a);
        self.block(24, 118, 596, 36, 0, 18);
        self.hit(87, 24, 118, 596, 36);
        self.text("\u{e721}", 28, 118, 28, 36, -15, WHITE, C);
        if a.share.view != crate::ui::share::View::Clips {
            return self.shared(a);
        }
        self.block(630, 118, 36, 36, WASH, 18);
        self.block(639, 128, 8, 6, ACCENT, 3);
        self.block(639, 130, 18, 13, ACCENT, 4);
        self.block(641, 132, 14, 9, WASH, 2);
        self.block(641, 134, 14, 1, ACCENT, 0);
        self.hit(132, 630, 118, 36, 36);
        self.icon(138, "\u{e72c}", 676, 118, false);
        self.text(l.t("NAME", "NAMA"), 66, 156, 280, 24, 11, GREY, L);
        self.text("FOLDER", 388, 156, 180, 24, 11, GREY, L);
        self.text("FORMAT", 598, 156, 100, 24, 11, GREY, R);
        for (j, &i) in lib.shown.iter().skip(lib.start).take(library::PER).enumerate() {
            let clip = &lib.clips[i];
            let selected = lib.chosen == lib.start + j;
            let y = 182 + j as i32 * 44;
            let color = if selected { ACCENT } else { WHITE };
            self.block(24, y, 688, 40, if selected { WASH } else { SIDE }, 14);
            self.text("\u{e8d6}", 28, y, 35, 40, -15, color, C);
            self.text(&clip.name, 66, y, 310, 40, 14, color, L);
            self.text(&clip.folder, 388, y, 200, 40, 13, GREY, L);
            self.text(&clip.format, 598, y, 100, 40, 13, GREY, R);
            self.hit(140 + j as i32, 24, y, 688, 40);
        }
        if lib.shown.is_empty() {
            self.text(
                if lib.clips.is_empty() {
                    &lib.notice
                } else {
                    l.t("No matching clips", "Tidak ada klip yang cocok")
                },
                24,
                270,
                688,
                50,
                16,
                GREY,
                C,
            )
        } else {
            self.text(&lib.notice, 24, 538, 399, 37, 13, GREY, L);
            if lib.start > 0 {
                self.btn(133, "‹", 477, 538, 48, 37, LINE, WHITE)
            }
            let end = (lib.start + library::PER).min(lib.shown.len());
            self.text(
                &format!("{} – {} / {}", lib.start + 1, end, lib.shown.len()),
                527,
                538,
                132,
                37,
                13,
                WHITE,
                C,
            );
            if end < lib.shown.len() {
                self.btn(134, "›", 664, 538, 48, 37, LINE, WHITE)
            }
        }
        self.text(
            l.t("Sound preview", "Pratinjau klip"),
            762,
            81,
            232,
            35,
            21,
            WHITE,
            L,
        );
        if let Some(clip) = lib.clip() {
            self.text("\u{e8d6}", 762, 135, 232, 80, -36, ACCENT, C);
            self.text(&clip.name, 762, 224, 232, 26, 14, WHITE, C);
            self.text(&clip.format, 762, 250, 232, 25, 13, GREY, C);
            self.btn(
                135,
                l.t("▶   Preview", "▶   Pratinjau"),
                762,
                290,
                170,
                36,
                BG,
                WHITE,
            );
            self.btn(35, "■", 945, 290, 49, 36, BG, WHITE);
            self.slider(115, "Volume", 353, a.p.sound);
            self.btn(
                136,
                l.t("+   Add to slot", "+   Tambah ke slot"),
                762,
                428,
                232,
                37,
                ACCENT,
                BG,
            );
            let free = a.p.pads.iter().filter(|p| p.is_none()).count();
            self.text(
                &format!(
                    "{} · {free}/{} {}",
                    a.p.board_title(),
                    a.p.pads.len(),
                    l.t("free", "kosong")
                ),
                762,
                472,
                232,
                28,
                13,
                GREY,
                C,
            )
        }
    }
}

impl Canvas {
    unsafe fn update_popup(&mut self, a: &App) {
        use updates::Phase::*;
        let l = a.p.language;
        let u = &a.updates;
        let version = u
            .release
            .as_ref()
            .map_or(updates::CURRENT, |r| r.version.as_str());
        let check = l.t("Check for updates", "Periksa pembaruan");
        let retry = l.t("Retry", "Coba lagi");
        let (status, action) = match u.phase {
            Idle => (l.t("Check for a newer stable version.", "Periksa versi stabil terbaru."), check),
            Checking => (l.t("Checking for updates…", "Memeriksa pembaruan…"), ""),
            Current => (l.t("You're up to date.", "Anda sudah memakai versi terbaru."), check),
            Available => (l.t("A newer version is available. Download it now and install when ready.", "Versi baru tersedia. Unduh sekarang dan pasang saat Anda siap."), l.t("Download", "Unduh")),
            Downloading => (l.t("Downloading and checking the file…", "Mengunduh dan memeriksa berkas…"), ""),
            Opening => (l.t("Opening installer…", "Membuka pemasang…"), ""),
            Ready if MAC => (l.t("Verified. Quit VoiceRust and drag the app into Applications after opening the disk image.", "Berkas terverifikasi. Buka DMG, keluar dari VoiceRust, lalu seret aplikasi ke Applications."), l.t("Open DMG", "Buka DMG")),
            Ready => (l.t("Verified. Confirm in Setup to close VoiceRust and stop audio.", "Berkas terverifikasi. Konfirmasi di pemasang akan menutup VoiceRust dan menghentikan audio."), l.t("Install update", "Pasang pembaruan")),
            Opened => (l.t("Follow the installation steps in the window that opened.", "Ikuti langkah pemasangan di jendela yang terbuka."), ""),
            CheckFailed => (l.t("Could not verify the latest release. Check your connection and try again.", "Rilis terbaru gagal diverifikasi. Periksa koneksi dan coba lagi."), retry),
            DownloadFailed => (l.t("Download or verification failed. No file was opened.", "Unduhan atau verifikasi gagal. Berkas tidak dibuka."), retry),
            OpenFailed => (l.t("Couldn't open the installer. Download the file again.", "Pemasang tidak bisa dibuka. Unduh ulang berkas."), retry),
        };
        self.block(130, 65, 780, 507, LINE, 32);
        self.block(131, 66, 778, 505, SIDE, 30);
        self.block(132, 67, 776, 135, WINE, 28);
        self.block(132, 172, 776, 30, WINE, 0);
        let title = if u.release.is_some() {
            l.t("NEW VERSION", "VERSI BARU")
        } else {
            l.t("INSTALLED VERSION", "VERSI TERPASANG")
        };
        self.text(title, 164, 82, 380, 22, 12, ACCENT, L);
        self.text(&format!("VoiceRust {version}"), 163, 106, 460, 46, 30, WHITE, L);
        self.text(status, 164, 156, 712, 30, 13, WHITE, L);
        if let Some(r) = &u.release {
            let platform = if MAC { "macOS" } else { "Windows x64" };
            self.text(
                &format!("{platform}  ·  {:.1} MB", r.mb()),
                560,
                110,
                315,
                36,
                14,
                ACCENT,
                R,
            );
        }
        self.text(
            l.t("What's new", "Catatan perubahan"),
            164,
            216,
            500,
            34,
            18,
            WHITE,
            L,
        );
        let lines = u.lines(l);
        let pages = lines.len().div_ceil(7);
        let page = u.page.min(pages - 1);
        if pages > 1 {
            if page > 0 {
                self.btn(703, "‹", 739, 216, 36, 32, LINE, WHITE);
            }
            self.text(&format!("{} / {pages}", page + 1), 775, 216, 64, 32, 13, GREY, C);
            if page + 1 < pages {
                self.btn(704, "›", 839, 216, 36, 32, LINE, WHITE);
            }
        }
        for (i, line) in lines.iter().skip(page * 7).take(7).enumerate() {
            let y = 261 + i as i32 * 25;
            let text = if let Some(item) = line.strip_prefix("- ") {
                self.block(165, y + 10, 6, 6, ACCENT, 6);
                item
            } else {
                line
            };
            self.text(text, 184, y, 692, 24, 13, WHITE, L);
        }
        self.block(164, 452, 712, 1, LINE, 0);
        self.text(
            l.t(
                "Checks and downloads contact cdn.finty.space. Audio stays on your device.",
                "Pemeriksaan dan unduhan menghubungi cdn.finty.space. Audio tetap di perangkat Anda.",
            ),
            164,
            461,
            715,
            26,
            13,
            GREY,
            L,
        );
        let close = if u.release.is_some() && !matches!(u.phase, Opened) {
            l.t("Later", "Nanti")
        } else {
            l.t("Close", "Tutup")
        };
        self.btn(
            701,
            close,
            if action.is_empty() { 755 } else { 540 },
            505,
            120,
            42,
            LINE,
            WHITE,
        );
        if !action.is_empty() {
            self.btn(
                if matches!(u.phase, Ready) { 706 } else { 702 },
                action,
                674,
                505,
                201,
                42,
                ACCENT,
                BG,
            );
        }
    }
}
