//! Draws the editor for custom voices. `ui::maker` reacts to it.
use super::*;
use crate::{
    rack::{self, Curve},
    ui::maker::*,
    voice::{self, Block, Kind, Param, Unit, Voice, MACROS, MAX_BLOCKS, MAX_VOICES, PRESETS},
};
const DANGER: u32 = 0x9993ff;
const TRACK: u32 = 0x514654;
/// The part right of the list.
const X: i32 = 242;
const WIDTH: i32 = 774;
const TOP: i32 = 128;
const HEIGHT: i32 = 442;
/// The controls of one effect.
const RIGHT: i32 = 494;
const SPAN: i32 = 506;

impl Canvas {
    /// A slider with its name and value above. The filled part starts at `zero`.
    unsafe fn knob(&mut self, id: i32, [name, hint, value]: [&str; 3], [x, y, width]: [i32; 3], place: f32, zero: f32) {
        let hovered = self.hover == id;
        self.text(name, x, y, width - 62, 18, 13, WHITE, L);
        if !hint.is_empty() {
            self.text(hint, x + 110, y, width - 180, 18, 11, GREY, L);
        }
        self.text(value, x + width - 90, y, 90, 18, 12, ACCENT, R);
        let (from, to) = ((zero * width as f32) as i32, (place * width as f32) as i32);
        self.block(x, y + 23, width, 4, TRACK, 4);
        if from != to {
            self.block(x + from.min(to), y + 23, (to - from).abs(), 4, BERRY, 4);
        }
        if zero > 0. {
            self.block(x + from - 1, y + 20, 2, 10, GREY, 0);
        }
        let side = if hovered { 14 } else { 12 };
        let fill = if hovered { WHITE } else { ACCENT };
        self.block(x + to - side / 2, y + 25 - side / 2, side, side, fill, side);
        self.hit(id, x - MARGIN, y + 13, width + 2 * MARGIN, 24);
    }
    unsafe fn param(&mut self, l: Language, i: i32, p: &Param, v: f32, [x, y, width]: [i32; 3]) {
        let Unit::Pick(names) = p.unit else {
            let zero = if p.min < 0. && p.max > 0. { p.place(0.) } else { 0. };
            return self.knob(KNOB + i, [l.t(p.en, p.id), "", &p.show(v)], [x, y, width], p.place(v), zero);
        };
        self.text(l.t(p.en, p.id), x, y, width - 120, 30, 13, WHITE, L);
        let w = 124;
        let x = x + width - w;
        let (en, id) = names[(v as usize).min(names.len() - 1)];
        self.block(x, y + 3, w, 26, LINE, 12);
        self.text("‹", x, y + 1, 22, 26, 16, ACCENT, C);
        self.text("›", x + w - 22, y + 1, 22, 26, 16, ACCENT, C);
        self.text(l.t(en, id), x + 20, y + 3, w - 40, 26, 12, WHITE, C);
        self.hit(LESS + i, x, y + 3, w / 2, 26);
        self.hit(MORE + i, x + w / 2, y + 3, w - w / 2, 26);
    }
    unsafe fn gain_knob(&mut self, l: Language, v: &Voice, at: [i32; 3]) {
        let p = &voice::GAIN;
        self.knob(GAIN, [l.t(p.en, p.id), "", &p.show(v.gain)], at, p.place(v.gain), p.place(0.));
    }
    pub(super) unsafe fn maker(&mut self, a: &App) {
        let l = a.p.language;
        self.voice_list(a);
        let Some(v) = a.opened() else {
            self.block(X, 62, WIDTH, 508, SIDE, 26);
            for (text, y, size, color) in [
                (l.t("Build your own voice", "Buat suara Anda sendiri"), 210, 27, WHITE),
                (
                    l.t(
                        "Simple mode shapes a voice with ten sliders.",
                        "Mode Simpel membentuk suara dengan sepuluh slider.",
                    ),
                    262,
                    13,
                    GREY,
                ),
                (
                    l.t(
                        "Advanced mode chains up to 15 of 20 effects and opens every control.",
                        "Mode Lanjutan merangkai hingga 15 dari 20 efek dan membuka semua kontrolnya.",
                    ),
                    286,
                    13,
                    GREY,
                ),
            ] {
                self.text(text, X, y, WIDTH, 36, size, color, C);
            }
            self.btn(NEW, l.t("Create a voice", "Buat suara"), 519, 346, 220, 42, ACCENT, BG);
            return;
        };
        self.voice_head(a, v);
        if a.maker.panel == Panel::Icons {
            self.icons(a, v);
        } else if v.advanced {
            self.advanced(a, v);
        } else {
            self.simple(a, v);
        }
    }
    unsafe fn voice_list(&mut self, a: &App) {
        let l = a.p.language;
        self.block(24, 62, 206, 508, SIDE, 26);
        self.text(l.t("My voices", "Suara saya"), 40, 68, 120, 32, 16, WHITE, L);
        let count = a.p.voices.len();
        self.text(&format!("{count} / {MAX_VOICES}"), 150, 68, 64, 32, 12, GREY, R);
        self.btn(NEW, l.t("+   New voice", "+   Suara baru"), 36, 102, 182, 34, BURGUNDY, WHITE);
        let start = a.maker.page * PER;
        for (row, v) in a.p.voices.iter().skip(start).take(PER).enumerate() {
            let y = 144 + row as i32 * 46;
            let open = a.maker.open == Some(v.id);
            let fill = if open { WASH } else { SIDE };
            self.block(32, y, 190, 42, fill, 16);
            self.image(a, v.icon, 38, y + 5, 32, fill);
            let used = a.p.custom == Some(v.id);
            self.text(&v.name, 78, y, 122, 42, 14, if open { ACCENT } else { WHITE }, L);
            if used {
                self.block(206, y + 17, 8, 8, ACCENT, 8);
            }
            self.hit(PICK + (start + row) as i32, 32, y, 190, 42);
        }
        if count > PER {
            let pages = count.div_ceil(PER);
            if a.maker.page > 0 {
                self.btn(BACK, "‹", 36, 526, 30, 32, LINE, WHITE);
            }
            self.text(&format!("{}/{pages}", a.maker.page + 1), 66, 526, 36, 32, 12, GREY, C);
            if a.maker.page + 1 < pages {
                self.btn(NEXT, "›", 102, 526, 30, 32, LINE, WHITE);
            }
            self.btn(IMPORT, l.t("Import", "Impor"), 140, 526, 78, 32, LINE, WHITE);
        } else {
            self.btn(IMPORT, l.t("Import a voice", "Impor suara"), 36, 526, 182, 32, LINE, WHITE);
        }
    }
    unsafe fn voice_head(&mut self, a: &App, v: &Voice) {
        let l = a.p.language;
        self.block(X, 62, WIDTH, 58, WINE, 22);
        self.image(a, v.icon, 252, 67, 48, WINE);
        self.hit(ICONS, 252, 67, 48, 48);
        // A small pencil shows that the picture can be changed.
        self.block(286, 99, 17, 17, ACCENT, 17);
        self.text("\u{e70f}", 286, 99, 17, 17, -9, BG, C);
        if a.maker.deleting {
            self.text(
                &localized!(l, "Delete {}?", "Hapus {}?", v.name),
                316,
                62,
                440,
                58,
                18,
                DANGER,
                L,
            );
            self.btn(CANCEL, l.t("Cancel", "Batal"), 776, 73, 108, 36, LINE, WHITE);
            self.btn(DELETE_YES, l.t("Delete", "Hapus"), 894, 73, 108, 36, DANGER, BG);
            return;
        }
        if a.maker.naming {
            self.block(312, 73, 250, 36, 0, 14);
            self.btn(RENAME_OK, l.t("Save", "Simpan"), 572, 73, 90, 36, ACCENT, BG);
            self.btn(CANCEL, l.t("Cancel", "Batal"), 670, 73, 90, 36, LINE, WHITE);
            return;
        }
        self.text(&v.name, 314, 65, 196, 25, 18, WHITE, L);
        let used = a.p.custom == Some(v.id);
        let (state, color) = if !used {
            (l.t("Use this voice", "Pakai suara ini"), WHITE)
        } else if a.p.enabled || a.holds.voice {
            (l.t("In use", "Sedang dipakai"), ACCENT)
        } else {
            (l.t("Voice Changer is off", "Pengubah suara mati"), GREY)
        };
        if used {
            self.text(state, 314, 90, 196, 20, 12, color, L);
        } else {
            self.btn(USE, state, 314, 91, 122, 20, BURGUNDY, color);
        }
        self.block(518, 73, 218, 36, SIDE, 16);
        for (id, name, x, on) in [
            (SIMPLE, l.t("Simple", "Simpel"), 520, !v.advanced),
            (ADVANCED, l.t("Advanced", "Lanjutan"), 627, v.advanced),
        ] {
            let (bg, fg) = if on { (ACCENT, BG) } else { (SIDE, GREY) };
            self.btn(id, name, x, 75, 107, 32, bg, fg);
        }
        let waiting = a.p.voices.iter().position(|o| o.id == v.id);
        let waiting = a.capture.is_some() && a.capture == waiting.map(|i| shortcuts::VOICES + i);
        for (i, (id, glyph, on)) in [
            (RENAME, "\u{e70f}", false),
            (KEY, "\u{e765}", waiting || v.key.is_some()),
            (COPY, "\u{e8c8}", false),
            (EXPORT, "\u{e74e}", false),
            (crate::ui::share::SHARE_VOICE, "\u{e72d}", false),
            (DELETE, "\u{e74d}", false),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 749 + i as i32 * 43;
            self.icon(id, glyph, x, 73, on);
        }
    }
    unsafe fn icons(&mut self, a: &App, v: &Voice) {
        let l = a.p.language;
        self.block(X, TOP, WIDTH, HEIGHT, SIDE, 26);
        self.text(l.t("Choose a picture", "Pilih gambar"), 262, 140, 400, 34, 17, WHITE, L);
        self.btn(ICONS, l.t("Close", "Tutup"), 894, 142, 108, 32, LINE, WHITE);
        for i in 0..dsp::NAMES.len() {
            let (x, y) = (276 + (i % 5) as i32 * 148, 192 + (i / 5) as i32 * 122);
            let fill = if i == v.icon { WASH } else { SIDE };
            if i == v.icon {
                self.block(x - 2, y - 2, 116, 116, ROSE, 30);
            }
            self.block(x, y, 112, 112, fill, 28);
            self.image(a, i, x + 8, y + 8, 96, fill);
            self.hit(ICON + i as i32, x, y, 112, 112);
        }
    }
    unsafe fn simple(&mut self, a: &App, v: &Voice) {
        let l = a.p.language;
        self.block(X, TOP, WIDTH, HEIGHT, SIDE, 26);
        self.text(l.t("Starting point", "Titik awal"), 262, 136, 300, 28, 16, WHITE, L);
        for (i, ((en, id), _, macros)) in PRESETS.iter().enumerate() {
            let (x, y) = (262 + (i % 5) as i32 * 148, 168 + (i / 5) as i32 * 38);
            let on = *macros == v.simple.macros;
            let (bg, fg) = if on { (ACCENT, BG) } else { (LINE, WHITE) };
            self.btn(PRESET + i as i32, l.t(en, id), x, y, 142, 32, bg, fg);
        }
        for (i, m) in MACROS.iter().enumerate() {
            let p = m.param();
            let value = v.simple.macros[i] as f32;
            let at = [262 + (i / 5) as i32 * 380, 258 + (i % 5) as i32 * 50, 354];
            let zero = p.place(0.);
            let text = [l.t(m.name.0, m.name.1), l.t(m.ends.0, m.ends.1), &p.show(value)];
            self.knob(MACRO + i as i32, text, at, p.place(value), zero);
        }
        self.block(262, 512, 734, 1, LINE, 0);
        self.toggle(
            CLEAN,
            262,
            522,
            354,
            l.t("Remove microphone noise", "Hapus derau mikrofon"),
            v.simple.clean,
        );
        self.gain_knob(l, v, [642, 524, 354]);
    }
    unsafe fn advanced(&mut self, a: &App, v: &Voice) {
        let l = a.p.language;
        self.block(X, TOP, 226, HEIGHT, SIDE, 26);
        self.text(l.t("Effects", "Efek"), 260, 134, 100, 28, 16, WHITE, L);
        let count = format!("{} / {MAX_BLOCKS}", v.chain.len());
        self.text(&count, 380, 134, 72, 28, 12, GREY, R);
        for (i, b) in v.chain.iter().enumerate() {
            let y = 164 + i as i32 * 23;
            let open = i == a.maker.block && a.maker.panel != Panel::Add;
            self.block(250, y, 210, 21, if open { WASH } else { SIDE }, 10);
            let light = if b.on { ACCENT } else { TRACK };
            self.block(259, y + 6, 9, 9, light, 9);
            self.hit(ROW_POWER + i as i32, 250, y, 28, 23);
            let (en, id) = b.kind.spec().name;
            let color = if !b.on {
                GREY
            } else if open {
                ACCENT
            } else {
                WHITE
            };
            self.text(&(i + 1).to_string(), 278, y, 20, 21, 11, GREY, L);
            self.text(l.t(en, id), 300, y, 154, 21, 13, color, L);
            self.hit(ROW_PICK + i as i32, 278, y, 182, 23);
        }
        if v.chain.len() < MAX_BLOCKS {
            let on = a.maker.panel == Panel::Add;
            let (bg, fg) = if on { (ACCENT, BG) } else { (BURGUNDY, WHITE) };
            self.btn(ADD, l.t("+   Add effect", "+   Tambah efek"), 252, 528, 206, 34, bg, fg);
        } else {
            self.text(l.t("All 15 places are used", "15 tempat sudah terisi"), 252, 528, 206, 34, 12, GREY, C);
        }
        self.block(478, TOP, 538, HEIGHT, SIDE, 26);
        if a.maker.panel == Panel::Add {
            return self.kinds(l);
        }
        match a.opened_block() {
            Some(b) => self.effect(l, b, a.maker.block, v.chain.len()),
            None => {
                let empty = l.t("No effects yet. Your voice stays natural.", "Belum ada efek. Suara Anda tetap alami.");
                self.text(empty, 478, 300, 538, 40, 14, GREY, C);
            }
        }
        self.block(RIGHT, 522, SPAN, 1, LINE, 0);
        self.gain_knob(l, v, [RIGHT, 530, 236]);
        let delay = rack::delay(&v.chain);
        self.text(
            &localized!(l, "Added delay {delay:.0} ms", "Jeda tambahan {delay:.0} ms"),
            744,
            526,
            128,
            18,
            12,
            GREY,
            L,
        );
        self.text(
            l.t("Wheel: fine · Right-click: reset", "Roda: halus · Klik kanan: atur ulang"),
            744,
            544,
            258,
            20,
            11,
            GREY,
            L,
        );
        if v.edited {
            let (name, bg, fg) = if a.maker.replacing {
                (l.t("Replace all?", "Ganti semua?"), DANGER, BG)
            } else {
                (l.t("Copy Simple", "Salin Simpel"), LINE, WHITE)
            };
            self.btn(FROM_SIMPLE, name, 880, 525, 122, 22, bg, fg);
        }
    }
    unsafe fn kinds(&mut self, l: Language) {
        self.text(l.t("Add an effect", "Tambah efek"), RIGHT, 136, 300, 32, 18, WHITE, L);
        self.btn(ADD, l.t("Close", "Tutup"), 894, 138, 106, 30, LINE, WHITE);
        let mut about = l.t(
            "New effects go behind the one that is open.",
            "Efek baru diletakkan setelah efek yang terbuka.",
        );
        for (i, kind) in Kind::ALL.iter().enumerate() {
            let spec = kind.spec();
            let id = KIND + i as i32;
            let (x, y) = (RIGHT + (i / 10) as i32 * 257, 180 + (i % 10) as i32 * 34);
            let hovered = self.hover == id;
            self.block(x, y, 249, 30, if hovered { WASH } else { LINE }, 13);
            let color = if hovered { ACCENT } else { WHITE };
            self.text(l.t(spec.name.0, spec.name.1), x + 14, y, 225, 30, 13, color, L);
            self.hit(id, x, y, 249, 30);
            if hovered {
                about = l.t(spec.about.0, spec.about.1);
            }
        }
        self.text(about, RIGHT, 528, SPAN, 30, 13, GREY, L);
    }
    unsafe fn effect(&mut self, l: Language, b: &Block, i: usize, count: usize) {
        let spec = b.kind.spec();
        self.text(l.t(spec.name.0, spec.name.1), RIGHT, 134, 204, 34, 18, WHITE, L);
        self.toggle(POWER, 702, 134, 92, if b.on { l.t("On", "Aktif") } else { l.t("Off", "Mati") }, b.on);
        for (n, (id, glyph, usable)) in [
            (UP, "\u{e70e}", i > 0),
            (DOWN, "\u{e70d}", i + 1 < count),
            (TWIN, "\u{e8c8}", count < MAX_BLOCKS),
            (DEFAULTS, "\u{e72c}", true),
            (REMOVE, "\u{e74d}", true),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 804 + n as i32 * 40;
            self.block(x, 135, 36, 32, LINE, 14);
            let color = if !usable {
                TRACK
            } else if id == REMOVE {
                DANGER
            } else {
                WHITE
            };
            self.text(glyph, x, 135, 36, 32, -14, color, C);
            if usable {
                self.hit(id, x, 135, 36, 32);
            }
        }
        let about = match self.hover {
            UP => l.t("Move this effect up", "Naikkan efek ini"),
            DOWN => l.t("Move this effect down", "Turunkan efek ini"),
            TWIN => l.t("Duplicate this effect", "Duplikat efek ini"),
            DEFAULTS => l.t("Reset all controls of this effect", "Atur ulang semua kontrol efek ini"),
            REMOVE => l.t("Remove this effect", "Hapus efek ini"),
            _ => l.t(spec.about.0, spec.about.1),
        };
        self.text(about, RIGHT, 168, SPAN, 24, 13, GREY, L);
        let mut top = 200;
        let picture = rack::curve(b, (SPAN / 3) as usize);
        if let Some((kind, points)) = &picture {
            self.curve(kind, points, b.on);
            top = 292;
        }
        // The equalizer fills three columns, one row per band.
        let columns = if spec.params.len() > 12 { 3 } else { 2 };
        let rows = spec.params.len().div_ceil(columns) as i32;
        let height = ((518 - top) / rows).min(52);
        let gap = 24;
        let width = (SPAN - gap * (columns as i32 - 1)) / columns as i32;
        for (n, p) in spec.params.iter().enumerate() {
            let x = RIGHT + (n % columns) as i32 * (width + gap);
            let y = top + (n / columns) as i32 * height;
            self.param(l, n as i32, p, b.values[n], [x, y, width]);
        }
    }
    unsafe fn curve(&mut self, kind: &Curve, points: &[f32], on: bool) {
        const Y: i32 = 198;
        const H: i32 = 86;
        self.block(RIGHT, Y, SPAN, H, BG, 10);
        let color = if on { BERRY } else { TRACK };
        let tip = if on { ACCENT } else { GREY };
        if let Curve::Tone = kind {
            let [low, high] = rack::RANGE;
            for (hz, name) in [(100., "100"), (1000., "1k"), (10000., "10k")] {
                let x = RIGHT + ((hz / low).ln() / (high / low).ln() * SPAN as f32) as i32;
                self.block(x, Y, 1, H, LINE, 0);
                self.text(name, x + 4, Y + H - 16, 30, 15, 11, GREY, L);
            }
        }
        for (i, v) in points.iter().enumerate() {
            let x = RIGHT + i as i32 * 3;
            let width = 3.min(RIGHT + SPAN - x);
            let (from, to) = match kind {
                Curve::Tone => (Y + H / 2, Y + H / 2 - (v * (H / 2 - 3) as f32) as i32),
                Curve::Level => (Y + H, Y + H - 2 - (v * (H - 5) as f32) as i32),
            };
            if from != to {
                self.block(x, from.min(to), width, (from - to).abs(), color, 0);
            }
            self.block(x, to - 1, width, 2, tip, 0);
        }
    }
}
