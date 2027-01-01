//! Draws the shared part of the library and the dialog for sharing. `ui::share`
//! reacts to them.
use super::*;
use crate::ui::share::*;
const DANGER: u32 = 0x9993ff;

impl Canvas {
    /// Chooses between the own clips and what others share.
    pub(super) unsafe fn library_views(&mut self, a: &App) {
        let l = a.p.language;
        let names = [
            l.t("My clips", "Klip saya"),
            l.t("Voices", "Suara"),
            l.t("Soundboards", "Soundboard"),
            l.t("My shares", "Kiriman saya"),
        ];
        for (i, name) in names.into_iter().enumerate() {
            let on = a.share.view == VIEWS[i];
            let (bg, fg) = if on { (WASH, ACCENT) } else { (SIDE, GREY) };
            self.btn(VIEW_PICK + i as i32, name, 176 + i as i32 * 135, 69, 131, 34, bg, fg);
        }
    }
    pub(super) unsafe fn shared(&mut self, a: &App) {
        let l = a.p.language;
        let s = &a.share;
        let mine = s.view == View::Mine;
        self.icon(ORDER, "\u{e8cb}", 630, 118, s.top);
        self.icon(RELOAD, "\u{e72c}", 676, 118, false);
        self.text(l.t("NAME", "NAMA"), 72, 156, 260, 24, 11, GREY, L);
        let second = if mine { "STATUS" } else { l.t("BY", "OLEH") };
        self.text(second, 388, 156, 180, 24, 11, GREY, L);
        self.text(l.t("ADDED", "DIPAKAI"), 598, 156, 100, 24, 11, GREY, R);
        for (i, item) in s.items.iter().enumerate() {
            let on = i == s.chosen;
            let y = 182 + i as i32 * 44;
            let (fill, color) = if on { (WASH, ACCENT) } else { (SIDE, WHITE) };
            self.block(24, y, 688, 40, fill, 14);
            match &item.sound {
                Some(v) => self.image(a, v.icon, 32, y + 5, 30, fill),
                None => self.text("\u{e8d6}", 30, y, 35, 40, -15, color, C),
            }
            self.text(&item.name, 72, y, 306, 40, 14, color, L);
            let about = if mine { state(l, &item.state).0 } else { &item.author };
            self.text(about, 388, y, 200, 40, 13, GREY, L);
            self.text(&format!("{}×", item.uses), 598, y, 100, 40, 13, GREY, R);
            self.hit(ITEM + i as i32, 24, y, 688, 40);
        }
        let notice = match s.phase {
            Phase::Loading if s.items.is_empty() => l.t("Loading…", "Memuat…"),
            Phase::Failed => l.t(
                "The library of other users is unavailable. Check your connection.",
                "Pustaka pengguna lain tidak tersedia. Periksa koneksi.",
            ),
            _ if !s.items.is_empty() => "",
            _ if mine => l.t(
                "Nothing shared yet. Use the share button in Voice Forge or Soundboard.",
                "Belum ada kiriman. Gunakan tombol bagikan di Voice Forge atau Soundboard.",
            ),
            _ => l.t("Nothing found", "Tidak ada yang ditemukan"),
        };
        self.text(notice, 24, 270, 688, 50, 15, GREY, C);
        if matches!(s.phase, Phase::Failed) {
            self.btn(RELOAD, l.t("Try again", "Coba lagi"), 298, 326, 140, 36, LINE, WHITE);
        }
        if s.pages() > 1 {
            if s.page > 0 {
                self.btn(BACK, "‹", 477, 538, 48, 37, LINE, WHITE);
            }
            self.text(&format!("{} / {}", s.page + 1, s.pages()), 527, 538, 132, 37, 13, WHITE, C);
            if s.page + 1 < s.pages() {
                self.btn(NEXT, "›", 664, 538, 48, 37, LINE, WHITE);
            }
        }
        if let Some(item) = s.item() {
            self.shared_item(a, item);
        }
    }
    unsafe fn shared_item(&mut self, a: &App, item: &Item) {
        let l = a.p.language;
        let s = &a.share;
        let mine = s.view == View::Mine;
        match &item.sound {
            Some(v) => self.image(a, v.icon, 842, 80, 72, SIDE),
            None => self.text("\u{e8d6}", 762, 80, 232, 72, -36, ACCENT, C),
        }
        self.text(&item.name, 762, 156, 232, 28, 17, WHITE, C);
        let by = localized!(l, "by {}", "oleh {}", item.author);
        self.text(&by, 762, 183, 232, 21, 13, GREY, C);
        // What is inside: effects of a voice or clips of a soundboard.
        let (title, lines): (String, Vec<String>) = match &item.sound {
            Some(v) => {
                let used = v.blocks().into_iter().filter(|b| b.on);
                let names: Vec<_> = used
                    .map(|b| {
                        let (en, id) = b.kind.spec().name;
                        l.t(en, id).to_string()
                    })
                    .collect();
                (localized!(l, "{} effects", "{} efek", names.len()), names)
            }
            None => {
                let mb = item.size as f64 / 1e6;
                let n = item.details.len();
                (localized!(l, "{n} clips · {mb:.1} MB", "{n} klip · {mb:.1} MB"), item.details.clone())
            }
        };
        self.block(762, 214, 232, 1, LINE, 0);
        self.text(&title, 762, 220, 232, 24, 12, ACCENT, L);
        const ROWS: usize = 7;
        let more = lines.len() > ROWS;
        let shown = if more { ROWS - 1 } else { ROWS };
        for (i, line) in lines.iter().take(shown).enumerate() {
            self.text(line, 762, 244 + i as i32 * 21, 232, 21, 13, WHITE, L);
        }
        if more {
            let rest = lines.len() - shown;
            let text = localized!(l, "and {rest} more", "dan {rest} lainnya");
            self.text(&text, 762, 244 + shown as i32 * 21, 232, 21, 13, GREY, L);
        }
        self.block(762, 402, 232, 1, LINE, 0);
        match s.ask {
            Some(Ask::Report) => {
                self.text(l.t("What is wrong?", "Apa masalahnya?"), 762, 408, 232, 26, 14, WHITE, L);
                for (i, (en, id)) in REASONS.iter().enumerate() {
                    self.btn(REASON + i as i32, l.t(en, id), 762, 438 + i as i32 * 31, 232, 28, LINE, WHITE);
                }
                self.btn(NO, l.t("Cancel", "Batal"), 762, 533, 232, 28, SIDE, GREY);
                return;
            }
            Some(Ask::Remove) => {
                self.text(l.t("Stop sharing this?", "Berhenti membagikan?"), 762, 410, 232, 26, 14, DANGER, L);
                self.text(
                    l.t("Copies of others will stay.", "Salinan orang lain tetap ada."),
                    762,
                    434,
                    232,
                    22,
                    13,
                    GREY,
                    L,
                );
                self.btn(NO, l.t("Cancel", "Batal"), 762, 468, 110, 36, LINE, WHITE);
                self.btn(REMOVE, l.t("Remove", "Hapus"), 884, 468, 110, 36, DANGER, BG);
                return;
            }
            None => {}
        }
        if mine {
            let (_, about) = state(l, &item.state);
            for (i, line) in about.lines().enumerate() {
                self.text(line, 762, 410 + i as i32 * 20, 232, 20, 13, GREY, L);
            }
            self.btn(REMOVE, l.t("Stop sharing", "Berhenti membagikan"), 762, 468, 232, 36, 0x291c39, DANGER);
            return;
        }
        let get = if s.busy() {
            l.t("Please wait…", "Mohon tunggu…")
        } else if item.sound.is_some() {
            l.t("+   Add to Voice Forge", "+   Tambah ke Voice Forge")
        } else {
            l.t("+   Add to Soundboard", "+   Tambah ke Soundboard")
        };
        self.btn(GET, get, 762, 414, 232, 38, ACCENT, BG);
        if item.sound.is_some() {
            let on = s.trial.is_some();
            let name = if on { l.t("■   Stop trying", "■   Berhenti mencoba") } else { l.t("▶   Try it live", "▶   Coba langsung") };
            self.btn(TRY, name, 762, 460, 232, 36, if on { WASH } else { LINE }, if on { ACCENT } else { WHITE });
        }
        self.btn(REPORT, l.t("Report", "Laporkan"), 762, 530, 232, 28, SIDE, GREY);
    }
    pub(super) unsafe fn share_popup(&mut self, a: &App) {
        let l = a.p.language;
        let s = &a.share;
        let board = matches!(s.dialog, Some(Dialog::Board));
        self.block(230, 90, 580, 450, LINE, 32);
        self.block(231, 91, 578, 448, SIDE, 30);
        let title = localized!(l, "Share {}", "Bagikan {}", a.share_name());
        self.text(&title, 264, 112, 512, 40, 23, WHITE, L);
        let about = if board {
            l.t(
                "Everyone can find this profile in the library after a review.",
                "Semua orang bisa menemukan profil ini di Pustaka setelah ditinjau.",
            )
        } else {
            l.t(
                "Everyone can find this voice in the library.",
                "Semua orang bisa menemukan suara ini di Pustaka.",
            )
        };
        self.text(about, 264, 150, 512, 24, 13, GREY, L);
        self.text(
            l.t("Your name for others", "Nama Anda bagi orang lain"),
            264,
            188,
            512,
            26,
            14,
            WHITE,
            L,
        );
        self.block(264, 218, 512, 39, 0, 14);
        self.text(l.t("What is sent", "Yang dikirim"), 264, 276, 512, 26, 14, WHITE, L);
        let lines = if board {
            [
                l.t("The profile name, this name and its clips (up to 24, 30 seconds each).", "Nama profil, nama ini, dan semua klipnya (maksimal 24, masing-masing 30 detik)."),
                l.t("Clip names are included. Folders, tags and shortcuts are not.", "Nama klip ikut dikirim. Lokasi folder, tag, dan pintasan tidak."),
                l.t("You can stop sharing at any time. Copies of others will stay.", "Anda bisa berhenti membagikan kapan saja. Salinan orang lain tetap ada."),
            ]
        } else {
            [
                l.t("The name of the voice, this name, its picture and effect settings.", "Nama suara, nama ini, gambar pilihan, dan pengaturan efeknya."),
                l.t("No recordings and no shortcuts.", "Tanpa rekaman dan tanpa pintasan."),
                l.t("You can stop sharing at any time. Copies of others will stay.", "Anda bisa berhenti membagikan kapan saja. Salinan orang lain tetap ada."),
            ]
        };
        for (i, line) in lines.into_iter().enumerate() {
            let y = 304 + i as i32 * 24;
            self.block(266, y + 9, 6, 6, ACCENT, 6);
            self.text(line, 284, y, 494, 24, 13, GREY, L);
        }
        let agree = if board {
            l.t("I may share these clips and accept the terms", "Saya berhak membagikan klip ini dan menyetujui ketentuan")
        } else {
            l.t("I accept the terms", "Saya menyetujui ketentuan")
        };
        self.toggle(AGREE, 264, 390, 400, agree, s.agreed);
        self.text(l.t("Read terms", "Baca ketentuan"), 676, 390, 100, 38, 13, ACCENT, R);
        self.hit(TERMS, 676, 390, 100, 38);
        // In place of the line at the bottom, which is far from the button.
        self.text(&a.status, 264, 434, 512, 24, 13, 0x30a5ff, L);
        self.btn(CLOSE, l.t("Cancel", "Batal"), 440, 474, 120, 42, LINE, WHITE);
        let ready = s.agreed && !s.busy();
        let name = if s.busy() { l.t("Sending…", "Mengirim…") } else { l.t("Share", "Bagikan") };
        let (bg, fg) = if ready { (ACCENT, BG) } else { (LINE, GREY) };
        self.btn(SEND, name, 576, 474, 200, 42, bg, fg);
        if !ready {
            self.hits.pop();
        }
    }
}
/// The state of an own item, short and explained.
fn state(l: Language, state: &str) -> (&'static str, &'static str) {
    match state {
        "live" => (
            l.t("Shared", "Dibagikan"),
            l.t("Everyone can find it.", "Semua orang bisa menemukannya."),
        ),
        "waiting" => (
            l.t("In review", "Ditinjau"),
            l.t("It appears for others\nafter a review.", "Tampil untuk orang lain\nsetelah ditinjau."),
        ),
        _ => (
            l.t("Hidden", "Disembunyikan"),
            l.t("Hidden after reports\nor a review.", "Disembunyikan setelah\nlaporan atau peninjauan."),
        ),
    }
}
