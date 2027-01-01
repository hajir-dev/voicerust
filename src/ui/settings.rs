use super::*;
use crate::hotkey::Key;

#[derive(Default, Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub(super) enum Language {
    #[default]
    English,
    Indonesian,
}
impl Language {
    pub fn t<'a>(self, en: &'a str, id: &'a str) -> &'a str {
        if self == Self::English {
            en
        } else {
            id
        }
    }
}
#[derive(Serialize, Deserialize)]
pub(super) struct Board {
    name: String,
    pads: Vec<Option<PathBuf>>,
    keys: Vec<Option<Key>>,
    #[serde(default)]
    pad_volumes: Vec<usize>,
    volume: usize,
}
pub(super) const PAGE: usize = 8;
impl Pref {
    fn resize_keys(&mut self) {
        self.keys.resize(
            shortcuts::OWNERS + self.pads.len().saturating_sub(shortcuts::STOP),
            None,
        );
    }
    pub(super) fn add_slot(&mut self) -> bool {
        if self.pads.len() >= MAX_SLOTS {
            return false;
        }
        self.pads.push(None);
        self.pad_volumes.push(100);
        self.resize_keys();
        true
    }
    pub(super) fn normalize_slots(&mut self) {
        // Before revision 2 every board was padded to 24 on load.
        if self.revision < 2 {
            fn trim(pads: &mut Vec<Option<PathBuf>>, keys: &[Option<Key>]) {
                let used = pads
                    .iter()
                    .rposition(Option::is_some)
                    .max(keys.iter().take(shortcuts::STOP).rposition(Option::is_some));
                pads.truncate(DEFAULT_SLOTS.max(used.map_or(0, |i| i + 1)));
            }
            trim(&mut self.pads, &self.keys);
            for board in &mut self.other_boards {
                trim(&mut board.pads, &board.keys)
            }
            self.revision = 2;
        }
        self.pads
            .resize(self.pads.len().clamp(DEFAULT_SLOTS, MAX_SLOTS), None);
        self.pad_volumes.resize(self.pads.len(), 100);
        for v in &mut self.pad_volumes {
            *v = (*v).min(100)
        }
        self.resize_keys();
    }

    pub(super) fn board_label(&self, index: usize) -> &str {
        if index == self.board_index {
            return self.board_title();
        }
        let name = &self.other_boards[index - usize::from(index > self.board_index)].name;
        if name.is_empty() {
            self.language.t("Default", "Bawaan")
        } else {
            name
        }
    }

    pub(super) fn board_title(&self) -> &str {
        if self.board_name.is_empty() {
            self.language.t("Default", "Bawaan")
        } else {
            &self.board_name
        }
    }
    pub(super) fn popular_index(&self) -> Option<usize> {
        if self.popular_boards.len() != popular::CATEGORIES
            || self.popular_boards.iter().any(|i| i.is_none_or(|n| n > self.other_boards.len())) {
            return None;
        }
        self.popular_boards[0]
    }

    pub(super) fn add_pack(&mut self, paths: Vec<PathBuf>) -> usize {
        self.imported_100 = true;
        self.popular_boards.resize(popular::CATEGORIES, None);
        let mut first_added = None;
        for (slot, clips) in paths.chunks_exact(popular::PER_CATEGORY).enumerate() {
            if self.popular_boards[slot].is_some_and(|i| i <= self.other_boards.len()) {
                continue;
            }
            let base = clips[0].parent().unwrap().file_name().unwrap().to_string_lossy();
            let mut name = base.to_string();
            for n in 2.. {
                if !(0..=self.other_boards.len()).any(|i| self.board_label(i).eq_ignore_ascii_case(&name)) {
                    break;
                }
                name = format!("{base} ({n})");
            }
            self.other_boards.push(Board {
                name,
                pads: clips.iter().cloned().map(Some).collect(),
                keys: vec![],
                pad_volumes: vec![],
                volume: 45,
            });
            self.popular_boards[slot] = Some(self.other_boards.len());
            first_added.get_or_insert(self.other_boards.len());
        }
        first_added.or_else(||self.popular_index()).unwrap_or(self.board_index)
    }

    /// Adds a shared soundboard behind the others. Returns the name it got.
    pub(super) fn add_board(&mut self, name: &str, volume: usize, clips: Vec<(PathBuf, usize)>) -> String {
        let taken = |n: &str| (0..=self.other_boards.len()).any(|i| self.board_label(i).eq_ignore_ascii_case(n));
        let name = (1..)
            .map(|n| if n == 1 { name.to_owned() } else { format!("{name} {n}") })
            .find(|n| !taken(n) && !matches!(n.to_lowercase().as_str(), "default" | "bawaan"))
            .unwrap();
        let (pads, pad_volumes) = clips.into_iter().map(|(p, v)| (Some(p), v)).unzip();
        self.other_boards.push(Board {
            name: name.clone(),
            pads,
            keys: vec![],
            pad_volumes,
            volume,
        });
        name
    }

    // Keep the current board in the legacy fields. System shortcuts stay global.
    pub(super) fn switch_board(&mut self, target: usize) {
        let keys = (0..self.pads.len())
            .map(|i| self.keys[shortcuts::pad_owner(i)])
            .collect();
        let old = Board {
            name: std::mem::take(&mut self.board_name),
            pads: std::mem::take(&mut self.pads),
            keys,
            pad_volumes: std::mem::take(&mut self.pad_volumes),
            volume: self.sound,
        };
        self.other_boards.insert(self.board_index, old);
        self.activate_board(target);
    }
    fn delete_board(&mut self) {
        if !self.other_boards.is_empty() {
            for slot in &mut self.popular_boards {
                *slot = slot.filter(|&i| i != self.board_index)
                    .map(|i| i - usize::from(i > self.board_index));
            }
            self.activate_board(self.board_index.min(self.other_boards.len() - 1));
        }
    }
    fn activate_board(&mut self, target: usize) {
        let next = self.other_boards.remove(target);
        self.board_index = target;
        self.board_name = next.name;
        self.pads = next.pads;
        self.pad_volumes = next.pad_volumes;
        self.normalize_slots();
        self.keys[..shortcuts::STOP].fill(None);
        self.sound = next.volume.min(100);
        for i in 0..self.pads.len() {
            self.keys[shortcuts::pad_owner(i)] = next.keys.get(i).copied().flatten().filter(|k| {
                k.check().is_ok()
                    && !self.keys[shortcuts::STOP..shortcuts::OWNERS].contains(&Some(*k))
                    && self.talk != Some(*k)
                    && !self.effect_keys.contains(&Some(*k))
                    && !self.voices.iter().any(|v| v.key == Some(*k))
            });
        }
    }
}
impl App {
    // None means monitoring off, empty string follows the Windows default.
    pub(super) fn options(&self, side: usize) -> (Vec<Option<String>>, usize) {
        let input = side == 0;
        let mut items = vec![];
        if !input && self.has_cable() {
            items.push(None)
        }
        items.push(Some(String::new()));
        let list = if input { &self.inputs } else { &self.ears };
        items.extend(list.iter().cloned().map(Some));
        let selected = if input {
            Some(self.p.input.clone())
        } else if self.has_cable() {
            self.p.monitor.clone()
        } else {
            Some(self.p.monitor.clone().unwrap_or_default())
        };
        let index = items
            .iter()
            .position(|v| *v == selected)
            .unwrap_or_else(|| {
                items.push(selected);
                items.len() - 1
            });
        (items, index)
    }
    pub(super) unsafe fn close_menu(&mut self) {
        if self.board_cursor.take().is_some() {
            InvalidateRect(self.hw, null(), 0);
        }
    }
    pub(super) unsafe fn move_menu(&mut self, delta: i32) {
        if let Some(index) = self.board_cursor {
            self.board_cursor = Some(
                index
                    .saturating_add_signed(delta as isize)
                    .min(self.p.other_boards.len()),
            );
            InvalidateRect(self.hw, null(), 0);
        }
    }
    pub(super) unsafe fn board_command(
        &mut self,
        id: i32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let edit = self.item(16);
        let count = self.p.other_boards.len() + 1;
        let lang = self.p.language;
        let delete = id == 627 && self.confirming_delete && count > 1;
        let target = match id {
            17 if !self.confirming_delete && self.editing.is_none() => {
                self.board_cursor = if self.board_cursor.is_some() {
                    None
                } else {
                    Some(self.p.board_index)
                };
                return Ok(());
            }
            638 | 639 => {
                self.move_menu(if id == 638 {
                    -(PAGE as i32)
                } else {
                    PAGE as i32
                });
                return Ok(());
            }
            630..=637 => {
                let Some(cursor) = self.board_cursor.take() else {
                    return Ok(());
                };
                let index = cursor / PAGE * PAGE + (id - 630) as usize;
                if index >= count {
                    return Ok(());
                }
                index
            }
            626 if count > 1 && self.editing.is_none() => {
                self.confirming_delete = true;
                self.board_cursor = None;
                return Ok(());
            }
            622 | 623 => {
                self.editing = Some(id == 622);
                self.board_cursor = None;
                SetWindowTextW(
                    edit,
                    w(if id == 622 { "" } else { self.p.board_title() }).as_ptr(),
                );
                ShowWindow(edit, SW_SHOW);
                SetFocus(edit);
                SendMessageW(edit, 0xb1, 0, -1);
                return Ok(());
            }
            624 if self.editing.is_some() => {
                let mut buf = [0u16; 32];
                let n = GetWindowTextW(edit, buf.as_mut_ptr(), 32);
                let name = String::from_utf16_lossy(&buf[..n as usize])
                    .trim()
                    .to_owned();
                let new = self.editing == Some(true);
                if name.is_empty()
                    || self
                        .p
                        .other_boards
                        .iter()
                        .any(|b| b.name.eq_ignore_ascii_case(&name))
                    || (new && self.p.board_title().eq_ignore_ascii_case(&name))
                    || (matches!(name.to_lowercase().as_str(), "default" | "bawaan")
                        && (new || !self.p.board_name.is_empty()))
                {
                    SetFocus(edit);
                    return Err(lang
                        .t("Enter a unique name", "Masukkan nama yang unik")
                        .into());
                }
                if new {
                    self.p.other_boards.push(Board {
                        name,
                        pads: vec![],
                        keys: vec![],
                        pad_volumes: vec![],
                        volume: 60,
                    });
                    count
                } else {
                    self.p.board_name = name;
                    self.p.board_index
                }
            }
            _ => self.p.board_index,
        };
        self.confirming_delete = false;
        self.editing = None;
        ShowWindow(edit, SW_HIDE);
        if delete || target != self.p.board_index {
            if let Some(audio) = &mut self.audio {
                audio.stop()
            }
            self.last_clip = None;
            if delete {
                self.p.delete_board()
            } else {
                self.p.switch_board(target)
            }
            self.scroll = 0;
            self.shortcuts_apply();
        }

        Ok(())
    }
}
impl Language {
    pub fn message<'a>(self, s: &'a str) -> &'a str {
        if self == Self::Indonesian {
            return s;
        }
        match s {
            "Perangkat tidak tersedia. Pilih perangkat lain." => {
                "Device unavailable. Choose another device."
            }
            "Format mikrofon tidak didukung" => "Unsupported microphone format",
            "sama dengan Output" => "same as output",
            "Tombol Windows tidak bisa dipakai" => "The Windows key is unavailable",
            "Tombol itu tidak bisa dipakai" => "Unsupported key",
            "Tombol itu dipakai untuk bicara" => "Push to talk uses that key",
            "Tambahkan Ctrl atau Alt, atau pakai F1–F24 dan numpad" => {
                "Add Ctrl or Alt, or use F1–F24 or the numpad"
            }
            "Kombinasi itu dipakai Windows" => "Windows uses this shortcut",
            "Tambahkan Ctrl atau Option, atau pakai F1–F20 dan numpad" => {
                "Add Ctrl or Option, or use F1–F20 or the numpad"
            }
            "Kombinasi itu dipakai macOS" => "macOS uses this shortcut",
            "Izinkan akses mikrofon pada dialog macOS" => {
                "Allow microphone access in the macOS dialog"
            }
            "Akses mikrofon ditolak. Izinkan di System Settings → Privacy & Security → Microphone." => {
                "Microphone access denied. Allow it in System Settings → Privacy & Security → Microphone."
            }
            "Pindahkan VoiceRust ke folder Applications dahulu" => {
                "Move VoiceRust to the Applications folder first"
            }
            "Perangkat BlackHole tidak ditemukan" => "BlackHole device not found",
            "Izin admin dibatalkan. Nama tidak berubah." => {
                "Administrator prompt canceled. Name unchanged."
            }
            "Windows menolak menjalankan sebagai admin" => "Windows denied administrator access",
            "Windows tidak mengizinkan perubahan nama perangkat" => {
                "Windows prevented renaming the audio devices"
            }
            "Perangkat VB-CABLE tidak ditemukan" => "VB-CABLE device not found",
            _ => s,
        }
    }
    pub fn error(self, s: &str) -> String {
        format!("{}   •   {}", self.t("Error", "Gagal"), self.message(s))
    }
}

#[test]
fn legacy_board_and_language_round_trip() {
    let mut p = normalize(serde_json::from_str(r#"{"pads":["old.wav"],"sound":42}"#).unwrap());
    assert_eq!(p.language, Language::English);
    p.language = Language::Indonesian;
    let key = Some(Key { mods: 0, vk: 0x72 });
    p.keys[0] = key;
    p.keys[shortcuts::STOP] = Some(Key { mods: 0, vk: 0x73 });
    p.other_boards.push(Board {
        name: "Gaming".into(),
        pads: vec![],
        keys: vec![],
        pad_volumes: vec![],
        volume: 60,
    });
    p.switch_board(1);
    assert_eq!(p.pads.len(), DEFAULT_SLOTS);
    assert!(p.pads[0].is_none() && p.keys[0].is_none());
    assert_eq!(p.keys[shortcuts::STOP].unwrap().vk, 0x73);
    p.pads[3] = Some("new.wav".into());
    let mut p = normalize(serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap());
    assert_eq!(p.language, Language::Indonesian);
    assert_eq!(p.board_title(), "Gaming");
    p.switch_board(0);
    assert_eq!(p.pads[0], Some("old.wav".into()));
    assert_eq!(p.sound, 42);
    assert_eq!(p.keys[0], key);
    p.switch_board(1);
    assert_eq!(p.pads[3], Some("new.wav".into()));
}
#[test]
fn device_choices_keep_missing_selection_and_system_default() {
    let mut a = App::default();
    a.inputs = vec!["USB".into()];
    a.p.input = "Offline".into();
    let (options, index) = a.options(0);
    assert_eq!(options[0], Some(String::new()));
    assert_eq!(options[index], Some("Offline".into()));
    a.outputs
        .push("CABLE Input (VB-Audio Virtual Cable)".into());
    a.p.monitor = None;
    assert_eq!(a.options(1).0[0], None);
    a.p.monitor = Some(String::new());
    assert_eq!(a.options(1).1, 1);
}

#[test]
fn deletion_preserves_order_and_the_last_board() {
    let mut p = normalize(Pref::default());
    p.pads[0] = Some("first.wav".into());
    for name in ["Second", "Third"] {
        p.other_boards.push(Board {
            name: name.into(),
            pads: vec![Some(format!("{name}.wav").into())],
            keys: vec![],
            pad_volumes: vec![],
            volume: 40,
        });
    }
    p.switch_board(1);
    p.delete_board();
    assert_eq!(p.board_index, 1);
    assert_eq!(p.board_title(), "Third");
    assert_eq!(p.pads[0], Some("Third.wav".into()));
    p.delete_board();
    p.delete_board();
    assert_eq!(p.board_index, 0);
    assert_eq!(p.pads[0], Some("first.wav".into()));
    assert!(p.other_boards.is_empty());
}

#[test]
fn profile_menu_at_150_percent() {
    let mut app = App {
        tab: 61,
        scale: 1.5,
        p: normalize(Pref::default()),
        ..Default::default()
    };
    for i in 1..11 {
        app.p.other_boards.push(Board {
            name: format!("Studio {i}"),
            pads: vec![],
            keys: vec![],
            pad_volumes: vec![],
            volume: 60,
        });
    }
    app.p.switch_board(8);
    assert_eq!(app.p.board_label(0), "Default");
    assert_eq!(app.p.board_label(8), "Studio 8");
    assert_eq!(app.p.board_label(9), "Studio 9");
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        app.board_command(17).unwrap();
        app.paint(dc);
        let visible = |id| app.hits.iter().any(|(_, n)| *n == id);
        assert!(visible(638) && visible(630) && visible(632));
        assert!(!visible(633) && !visible(626) && !visible(115));
        app.board_command(632).unwrap();
        assert_eq!(app.p.board_title(), "Studio 10");
        assert!(app.board_cursor.is_none());
        app.paint(dc);
        assert!(app
            .hits
            .iter()
            .any(|(r, n)| *n == 17 && r.left == app.px(762)));
        DeleteDC(dc);
    }
}

#[test]
fn variable_slots_survive_switch_and_reload() {
    let mut p = normalize(Pref::default());
    assert_eq!(p.pads.len(), 10);
    for _ in 10..29 {
        assert!(p.add_slot())
    }
    let i = shortcuts::pad_owner(24);
    assert_eq!(i, shortcuts::OWNERS);
    p.keys[shortcuts::STOP] = Some(Key { mods: 0, vk: 0x73 });
    p.keys[i] = Some(Key { mods: 0, vk: 0x74 });
    p.pad_volumes[24] = 32;
    p.pads[24] = Some("extra.wav".into());
    p.other_boards.push(Board {
        name: "Second".into(),
        pads: vec![],
        keys: vec![],
        pad_volumes: vec![],
        volume: 60,
    });
    p.switch_board(1);
    assert_eq!(p.pads.len(), 10);
    assert!(p.add_slot());
    p.switch_board(0);
    let mut p = normalize(serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap());
    assert_eq!(p.pads.len(), 29);
    assert_eq!(p.pad_volumes[24], 32);
    assert_eq!(p.keys[i].unwrap().vk, 0x74);
    assert_eq!(p.keys[shortcuts::STOP].unwrap().vk, 0x73);
    assert_eq!(p.pads[24], Some("extra.wav".into()));
    p.switch_board(1);
    assert_eq!(p.pads.len(), 11);
    assert_eq!(p.pad_volumes, vec![100; 11]);
}
#[test]
fn old_profiles_only_trim_unused_trailing_slots() {
    let mut p = Pref::default();
    p.revision = 1;
    p.pads.resize(24, None);
    p.pads[15] = Some("keep.wav".into());
    p.keys[20] = Some(Key { mods: 0, vk: 0x71 });
    p.other_boards.push(Board {
        name: "Old".into(),
        pads: vec![None; 24],
        keys: vec![None; 24],
        pad_volumes: vec![],
        volume: 42,
    });
    let mut p = normalize(p);
    assert_eq!(p.pads.len(), 21);
    assert!(p.pads[15].is_some());
    p.switch_board(1);
    assert_eq!(p.pads.len(), 10);
    p.switch_board(0);
    assert_eq!(p.keys[20].unwrap().vk, 0x71);
}
