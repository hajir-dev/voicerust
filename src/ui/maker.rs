//! The editor for custom voices: what its buttons and sliders do. `canvas::maker`
//! draws it.
use super::*;
use crate::voice::{self, Block, Kind, Param, Unit, Voice, MACROS, MAX_BLOCKS, MAX_VOICES, PRESETS};

pub(super) const TAB: i32 = 67;
/// The same in every language, like a product name.
pub(super) const TITLE: &str = "Voice Forge";
/// The field for a new name.
pub(super) const FIELD: i32 = 18;
/// Voices in the list at once.
pub(super) const PER: usize = 8;

// Buttons. They stay below PAD_BASE, where the slots of the soundboard begin.
pub(super) const NEW: i32 = 900;
pub(super) const COPY: i32 = 901;
pub(super) const DELETE: i32 = 902;
pub(super) const DELETE_YES: i32 = 903;
pub(super) const CANCEL: i32 = 904;
pub(super) const RENAME: i32 = 905;
pub(super) const RENAME_OK: i32 = 906;
pub(super) const SIMPLE: i32 = 907;
pub(super) const ADVANCED: i32 = 908;
pub(super) const IMPORT: i32 = 909;
pub(super) const EXPORT: i32 = 910;
pub(super) const ICONS: i32 = 911;
pub(super) const ADD: i32 = 912;
pub(super) const UP: i32 = 913;
pub(super) const DOWN: i32 = 914;
pub(super) const REMOVE: i32 = 915;
pub(super) const TWIN: i32 = 916;
pub(super) const DEFAULTS: i32 = 917;
pub(super) const POWER: i32 = 918;
pub(super) const USE: i32 = 919;
pub(super) const CLEAN: i32 = 920;
pub(super) const FROM_SIMPLE: i32 = 921;
pub(super) const BACK: i32 = 922;
pub(super) const NEXT: i32 = 923;
pub(super) const KEY: i32 = 924;
pub(super) const EDIT_THIS: i32 = 925;
/// Each of these starts one range.
pub(super) const ICON: i32 = 930;
pub(super) const KIND: i32 = 950;
pub(super) const ROW_PICK: i32 = 980;
pub(super) const ROW_POWER: i32 = 1000;
pub(super) const PRESET: i32 = 1020;
pub(super) const LESS: i32 = 1040;
pub(super) const MORE: i32 = 1060;
/// Chooses a voice, by its position.
pub(super) const PICK: i32 = 1100;
pub(super) const BIND_VOICE: i32 = 1200;
const LAST: i32 = BIND_VOICE + MAX_VOICES as i32 - 1;

/// Sliders, far above the volumes of the soundboard.
pub(super) const KNOB: i32 = 200_000;
pub(super) const MACRO: i32 = KNOB + 50;
pub(super) const GAIN: i32 = KNOB + 90;
/// Free space of a slider beside its track, which makes the ends easy to reach.
pub(super) const MARGIN: i32 = 8;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Panel {
    #[default]
    None,
    Icons,
    Add,
}
#[derive(Default)]
pub(super) struct Maker {
    /// The voice in the editor. It only sounds while it is also chosen.
    pub open: Option<u32>,
    pub block: usize,
    pub page: usize,
    pub panel: Panel,
    pub deleting: bool,
    pub naming: bool,
    /// The next click replaces the effects with those of the simple editor.
    pub replacing: bool,
    /// The button or slider below the mouse.
    pub hover: i32,
    /// Changed by the wheel, saved with the next tick.
    unsaved: bool,
}
impl Maker {
    /// Closes everything that waits for an answer.
    pub fn settle(&mut self) {
        self.panel = Panel::None;
        self.deleting = false;
        self.naming = false;
        self.replacing = false;
    }
}
pub(super) fn owns(id: i32) -> bool {
    (NEW..=LAST).contains(&id)
}
/// Zero is easy to hit when a control goes both ways.
fn notch(p: &Param, place: f32) -> f32 {
    if p.min < 0. && p.max > 0. && (place - p.place(0.)).abs() < 0.015 {
        p.fit(0.)
    } else {
        p.at(place)
    }
}
impl Pref {
    pub(super) fn voice(&self, id: Option<u32>) -> Option<&Voice> {
        self.voices.iter().find(|v| Some(v.id) == id)
    }
    /// The custom voice that replaces the built-in effect.
    pub(super) fn chosen(&self) -> Option<&Voice> {
        self.voice(self.custom)
    }
    fn free_id(&self) -> u32 {
        (1..).find(|id| self.voice(Some(*id)).is_none()).unwrap()
    }
    pub(super) fn normalize_voices(&mut self) {
        self.voices.truncate(MAX_VOICES);
        for i in 0..self.voices.len() {
            self.voices[i].normalize(dsp::NAMES.len());
            let id = self.voices[i].id;
            if id == 0 || self.voices[..i].iter().any(|v| v.id == id) {
                self.voices[i].id = 0;
                self.voices[i].id = self.free_id();
            }
        }
        self.custom = self.chosen().map(|v| v.id);
    }
    /// A name that no other voice has.
    fn free_name(&self, base: &str) -> String {
        let taken = |n: &str| self.voices.iter().any(|v| v.name.eq_ignore_ascii_case(n));
        (1..)
            .map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") })
            .find(|n| !taken(n))
            .unwrap()
    }
    /// Stores a voice behind the others. None when there is no room.
    fn add_voice(&mut self, mut voice: Voice) -> Option<u32> {
        if self.voices.len() >= MAX_VOICES {
            return None;
        }
        voice.id = self.free_id();
        voice.key = None;
        let room = voice::NAME_LENGTH - 3;
        let short: String = voice.name.chars().take(room).collect();
        voice.name = self.free_name(short.trim());
        let id = voice.id;
        self.voices.push(voice);
        Some(id)
    }
}
impl App {
    pub(super) fn opened(&self) -> Option<&Voice> {
        self.p.voice(self.maker.open)
    }
    fn opened_mut(&mut self) -> Option<&mut Voice> {
        let id = self.maker.open;
        self.p.voices.iter_mut().find(|v| Some(v.id) == id)
    }
    /// The effect whose controls are shown.
    pub(super) fn opened_block(&self) -> Option<&Block> {
        self.opened()?.chain.get(self.maker.block)
    }
    pub(super) fn maker_open(&mut self) {
        let first = self.p.voices.first().map(|v| v.id);
        let wanted = self.p.custom.or(self.maker.open);
        self.maker_show(self.p.voice(wanted).map(|v| v.id).or(first));
    }
    fn maker_show(&mut self, id: Option<u32>) {
        self.maker.settle();
        if self.maker.open != id {
            self.maker.block = 0;
        }
        self.maker.open = id;
        if let Some(i) = self.p.voices.iter().position(|v| Some(v.id) == id) {
            self.maker.page = i / PER;
        }
    }
    fn choose_voice(&mut self, id: u32) {
        self.p.adapted = None;
        self.p.custom = Some(id);
        self.maker_show(Some(id));
    }
    pub(super) fn keep_voice(&mut self, voice: Voice) -> Result<String, Box<dyn std::error::Error>> {
        let l = self.p.language;
        let id = self.p.add_voice(voice).ok_or(l.t(
            "Delete a voice first. 40 is the limit.",
            "Hapus satu suara dahulu. Batasnya 40.",
        ))?;
        self.choose_voice(id);
        Ok(localized!(
            l,
            "Voice added   •   {}",
            "Suara ditambahkan   •   {}",
            self.opened().unwrap().name
        ))
    }
    unsafe fn hide_field(&self) {
        ShowWindow(self.item(FIELD), SW_HIDE);
    }
    /// A name for the file that is suggested when a voice is shared.
    pub(super) fn voice_file_name(&self) -> String {
        let name: String = self
            .opened()
            .map_or("voice", |v| &v.name)
            .chars()
            .map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' })
            .collect();
        format!("{}.{}", name.trim(), voice::FILE_TYPE)
    }
    pub(super) unsafe fn maker_command(
        &mut self,
        id: i32,
        picked: Option<PathBuf>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if (BIND_VOICE..=LAST).contains(&id) {
            return self.shortcut_command(id);
        }
        let l = self.p.language;
        let slot = self.maker.block;
        let replacing = std::mem::take(&mut self.maker.replacing);
        let mut msg = String::new();
        // These work everywhere. All others need the editor.
        if (PICK..PICK + MAX_VOICES as i32).contains(&id) {
            let Some(v) = self.p.voices.get((id - PICK) as usize) else {
                return Ok(());
            };
            let (id, name) = (v.id, v.name.clone());
            self.hide_field();
            self.choose_voice(id);
            msg = localized!(l, "Selected voice   •   {name}", "Suara dipilih   •   {name}");
        } else if id == EDIT_THIS {
            self.show_tab(TAB);
        } else if self.tab != TAB {
            return Ok(());
        } else {
            match id {
                NEW => {
                    self.hide_field();
                    let name = self.p.free_name(l.t("My voice", "Suara saya"));
                    msg = self.keep_voice(Voice::new(name, 0))?;
                }
                IMPORT => {
                    let Some(file) = picked else { return Ok(()) };
                    let wrong = l.t("This file is not a voice", "Berkas ini bukan suara");
                    if std::fs::metadata(&file)?.len() > voice::FILE_LIMIT {
                        return Err(wrong.into());
                    }
                    let voice = Voice::read(&std::fs::read(file)?, dsp::NAMES.len()).ok_or(wrong)?;
                    self.hide_field();
                    msg = self.keep_voice(voice)?;
                }
                BACK => self.maker.page = self.maker.page.saturating_sub(1),
                NEXT if (self.maker.page + 1) * PER < self.p.voices.len() => self.maker.page += 1,
                _ if self.opened().is_none() => return Ok(()),
                COPY => {
                    let voice = self.opened().unwrap().clone();
                    msg = self.keep_voice(voice)?;
                }
                EXPORT => {
                    let Some(file) = picked else { return Ok(()) };
                    let mut voice = self.opened().unwrap().clone();
                    // Only the sound is shared.
                    (voice.id, voice.key, voice.star) = (0, None, false);
                    std::fs::write(file, serde_json::to_vec_pretty(&voice)?)?;
                    msg = localized!(l, "Voice saved   •   {}", "Suara disimpan   •   {}", voice.name);
                }
                USE => {
                    let id = self.opened().unwrap().id;
                    self.choose_voice(id);
                }
                DELETE => {
                    self.hide_field();
                    self.maker.settle();
                    self.maker.deleting = true;
                }
                DELETE_YES if self.maker.deleting => {
                    let id = self.maker.open;
                    let i = self.p.voices.iter().position(|v| Some(v.id) == id).unwrap();
                    let name = self.p.voices.remove(i).name;
                    self.p.normalize_voices();
                    let next = self.p.voices.get(i).or(self.p.voices.last()).map(|v| v.id);
                    self.maker_show(next);
                    // Later voices move up, and their shortcuts with them.
                    self.shortcuts_apply();
                    msg = localized!(l, "Voice deleted   •   {name}", "Suara dihapus   •   {name}");
                }
                CANCEL => {
                    self.hide_field();
                    self.maker.settle();
                }
                RENAME => {
                    self.maker.settle();
                    self.maker.naming = true;
                    let field = self.item(FIELD);
                    SetWindowTextW(field, w(&self.opened().unwrap().name).as_ptr());
                    ShowWindow(field, SW_SHOW);
                    SetFocus(field);
                    SendMessageW(field, 0xb1, 0, -1);
                    InvalidateRect(self.hw, null(), 0);
                    return Ok(());
                }
                RENAME_OK if self.maker.naming => {
                    let mut buf = [0u16; 64];
                    let n = GetWindowTextW(self.item(FIELD), buf.as_mut_ptr(), 64);
                    let name = String::from_utf16_lossy(&buf[..n as usize]).trim().to_owned();
                    if name.is_empty() {
                        SetFocus(self.item(FIELD));
                        return Err(l.t("Enter a name", "Masukkan nama").into());
                    }
                    let voice = self.opened_mut().unwrap();
                    voice.name = name;
                    voice.normalize(dsp::NAMES.len());
                    self.hide_field();
                    self.maker.settle();
                }
                KEY => {
                    let open = self.maker.open;
                    let i = self.p.voices.iter().position(|v| Some(v.id) == open).unwrap();
                    return self.shortcut_command(BIND_VOICE + i as i32);
                }
                SIMPLE | ADVANCED => {
                    self.maker.panel = Panel::None;
                    let voice = self.opened_mut().unwrap();
                    if id == SIMPLE {
                        voice.advanced = false;
                    } else if !voice.advanced {
                        voice.go_advanced();
                        self.maker.block = 0;
                    }
                }
                FROM_SIMPLE if !replacing => {
                    self.maker.replacing = true;
                    msg = l
                        .t(
                            "This replaces all your advanced effects. Click again to confirm.",
                            "Semua efek lanjutan Anda akan diganti. Klik lagi untuk melanjutkan.",
                        )
                        .into();
                }
                FROM_SIMPLE => {
                    self.opened_mut().unwrap().copy_simple();
                    self.maker.block = 0;
                    self.maker.panel = Panel::None;
                }
                ICONS | ADD => {
                    let panel = if id == ICONS { Panel::Icons } else { Panel::Add };
                    self.maker.panel = if self.maker.panel == panel { Panel::None } else { panel };
                }
                ICON.. if id < ICON + dsp::NAMES.len() as i32 => {
                    self.opened_mut().unwrap().icon = (id - ICON) as usize;
                    self.maker.panel = Panel::None;
                }
                CLEAN => self.opened_mut().unwrap().simple.clean ^= true,
                PRESET.. if id < PRESET + PRESETS.len() as i32 => {
                    let (_, icon, macros) = PRESETS[(id - PRESET) as usize];
                    let voice = self.opened_mut().unwrap();
                    // Keeps a picture that was chosen by hand.
                    if PRESETS.iter().any(|p| p.1 == voice.icon) {
                        voice.icon = icon;
                    }
                    voice.simple.macros = macros;
                }
                _ => self.chain_command(id, slot),
            }
        }
        self.sync();
        self.label(100, &msg);
        self.save()?;
        Ok(())
    }
    /// Changes the effects of the advanced editor.
    fn chain_command(&mut self, id: i32, slot: usize) {
        let Some(voice) = self.opened_mut().filter(|v| v.advanced) else {
            return;
        };
        let chain = &mut voice.chain;
        let count = chain.len();
        let mut next = slot;
        let mut edited = true;
        match id {
            KIND.. if id < KIND + Kind::ALL.len() as i32 => {
                if count >= MAX_BLOCKS {
                    return;
                }
                // Behind the effect that is open, where the eye already is.
                next = if count == 0 { 0 } else { slot + 1 };
                chain.insert(next, Block::new(Kind::ALL[(id - KIND) as usize]));
            }
            ROW_PICK.. if id < ROW_PICK + MAX_BLOCKS as i32 => {
                next = ((id - ROW_PICK) as usize).min(count.saturating_sub(1));
                edited = false;
            }
            ROW_POWER.. if id < ROW_POWER + MAX_BLOCKS as i32 => {
                let Some(b) = chain.get_mut((id - ROW_POWER) as usize) else {
                    return;
                };
                b.on ^= true;
            }
            _ if slot >= count => return,
            UP if slot > 0 => {
                chain.swap(slot, slot - 1);
                next = slot - 1;
            }
            DOWN if slot + 1 < count => {
                chain.swap(slot, slot + 1);
                next = slot + 1;
            }
            REMOVE => {
                chain.remove(slot);
                next = slot.min(chain.len().saturating_sub(1));
            }
            TWIN if count < MAX_BLOCKS => {
                chain.insert(slot + 1, chain[slot].clone());
                next = slot + 1;
            }
            DEFAULTS => chain[slot].values = Block::new(chain[slot].kind).values,
            POWER => chain[slot].on ^= true,
            LESS.. if id < MORE + voice::MAX_PARAMS as i32 => {
                let (i, step) = if id < MORE { (id - LESS, -1) } else { (id - MORE, 1) };
                let params = chain[slot].kind.params();
                let Some(p) = params.get(i as usize) else { return };
                let Unit::Pick(names) = p.unit else { return };
                let v = &mut chain[slot].values[i as usize];
                *v = (*v as i32 + step).rem_euclid(names.len() as i32) as f32;
            }
            _ => return,
        }
        voice.edited |= edited;
        self.maker.block = next;
        self.maker.panel = Panel::None;
    }
    /// Lets `change` set the value behind a slider. It gets the control and the
    /// present value.
    fn knob(&mut self, id: i32, change: impl Fn(&Param, f32) -> f32) {
        let slot = self.maker.block;
        let Some(voice) = self.opened_mut() else { return };
        match id {
            GAIN => voice.gain = change(&voice::GAIN, voice.gain),
            MACRO.. if id < MACRO + MACROS.len() as i32 => {
                let i = (id - MACRO) as usize;
                let value = &mut voice.simple.macros[i];
                *value = change(MACROS[i].param(), *value as f32) as i32;
            }
            _ => {
                let Some(block) = voice.chain.get_mut(slot).filter(|_| voice.advanced) else {
                    return;
                };
                let i = (id - KNOB) as usize;
                let Some(p) = block.kind.params().get(i) else { return };
                block.values[i] = change(p, block.values[i]);
                voice.edited = true;
            }
        }
    }
    /// Follows the mouse on a slider.
    pub(super) unsafe fn knob_drag(&mut self, x: i32) {
        let id = self.drag;
        let Some((r, _)) = self.hits.iter().find(|(_, n)| *n == id) else {
            return;
        };
        let margin = self.px(MARGIN);
        let width = (r.right - r.left - 2 * margin).max(1);
        let place = ((x - r.left - margin) as f32 / width as f32).clamp(0., 1.);
        self.knob(id, |p, _| notch(p, place));
        self.sync();
    }
    /// Fine steps with the wheel. Returns false away from a slider.
    pub(super) unsafe fn knob_wheel(&mut self, delta: i32) -> bool {
        let id = self.maker.hover;
        if id < KNOB {
            return false;
        }
        // Trackpads send many small steps.
        self.wheel += delta;
        let steps = self.wheel / 120;
        self.wheel -= steps * 120;
        if steps != 0 {
            self.knob(id, |p, v| p.nudge(v, steps));
            self.maker.unsaved = true;
            self.sync();
        }
        true
    }
    pub(super) unsafe fn knob_reset(&mut self, id: i32) {
        self.knob(id, |p, _| p.default);
        self.maker.unsaved = true;
        self.sync();
    }
    pub(super) unsafe fn maker_poll(&mut self) {
        if std::mem::take(&mut self.maker.unsaved) {
            if let Err(e) = self.save() {
                self.label(100, &self.p.language.error(&e.to_string()));
            }
        }
    }
}
/// Asks for a voice to open.
#[cfg(target_os = "macos")]
pub(super) unsafe fn open_dialog(_: HWND) -> Option<PathBuf> {
    crate::mac::choose_voice(voice::FILE_TYPE)
}
/// Asks where to save a voice.
#[cfg(target_os = "macos")]
pub(super) unsafe fn save_dialog(_: HWND, name: &str) -> Option<PathBuf> {
    crate::mac::save_voice(name)
}
#[cfg(windows)]
unsafe fn dialog(h: HWND, name: &str, save: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 32768];
    for (to, from) in buf.iter_mut().zip(name.encode_utf16()) {
        *to = from;
    }
    let filter = w(&format!("VoiceRust (*.{0})\0*.{0}\0\0", voice::FILE_TYPE));
    let extension = w(voice::FILE_TYPE);
    let mut f: OPENFILENAMEW = zeroed();
    f.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    f.hwndOwner = h;
    f.lpstrFilter = filter.as_ptr();
    f.lpstrDefExt = extension.as_ptr();
    f.lpstrFile = buf.as_mut_ptr();
    f.nMaxFile = buf.len() as u32;
    let done = if save {
        f.Flags = OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR;
        GetSaveFileNameW(&mut f)
    } else {
        f.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
        GetOpenFileNameW(&mut f)
    };
    if done == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..buf.iter().position(|&u| u == 0)?]).into())
}
#[cfg(windows)]
pub(super) unsafe fn open_dialog(h: HWND) -> Option<PathBuf> {
    dialog(h, "", false)
}
#[cfg(windows)]
pub(super) unsafe fn save_dialog(h: HWND, name: &str) -> Option<PathBuf> {
    dialog(h, name, true)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        App {
            tab: TAB,
            scale: 1.25,
            p: normalize(Pref::default()),
            ..Default::default()
        }
    }
    /// Draws the page and returns the ids of everything that can be clicked.
    unsafe fn ids(app: &mut App) -> Vec<i32> {
        let dc = CreateCompatibleDC(null_mut());
        app.paint(dc);
        DeleteDC(dc);
        for (r, id) in &app.hits {
            if owns(*id) || *id >= KNOB {
                assert!(r.left >= 0 && r.right <= app.px(1040), "{id} leaves the window");
                assert!(r.top >= app.px(44) && r.bottom <= app.px(575), "{id} leaves the page");
            }
        }
        app.hits.iter().map(|h| h.1).collect()
    }
    /// Changes the state like `maker_command`, which also writes the settings.
    fn add(app: &mut App, name: &str) -> u32 {
        app.keep_voice(Voice::new(name.into(), 0)).unwrap();
        app.maker.open.unwrap()
    }
    #[test]
    fn ids_do_not_overlap() {
        let many = [
            (ICON, dsp::NAMES.len()),
            (KIND, Kind::ALL.len()),
            (ROW_PICK, MAX_BLOCKS),
            (ROW_POWER, MAX_BLOCKS),
            (PRESET, PRESETS.len()),
            (LESS, voice::MAX_PARAMS),
            (MORE, voice::MAX_PARAMS),
            (PICK, MAX_VOICES),
            (BIND_VOICE, MAX_VOICES),
        ];
        let mut end = EDIT_THIS;
        for (start, n) in many {
            assert!(start > end, "{start}");
            end = start + n as i32 - 1;
        }
        assert!(end < PAD_BASE && EFFECT_BIND + (dsp::NAMES.len() as i32) < NEW);
        assert!(PAD_VOLUME + (MAX_SLOTS as i32) < KNOB);
        assert!(KNOB + (voice::MAX_PARAMS as i32) < MACRO && MACRO + (MACROS.len() as i32) < GAIN);
    }
    #[test]
    fn voices_get_names_and_places_of_their_own() {
        let mut a = app();
        let (one, two) = (add(&mut a, "Kapten"), add(&mut a, "Kapten"));
        assert_ne!(one, two);
        assert_eq!(a.p.voices[1].name, "Kapten 2");
        assert_eq!(a.p.custom, Some(two));
        let p = serde_json::to_vec(&a.p).unwrap();
        let p = normalize(serde_json::from_slice(&p).unwrap());
        assert_eq!((p.voices, p.custom), (a.p.voices.clone(), Some(two)));
        // Damaged settings neither lose the voices nor choose a missing one.
        a.p.voices[1].id = one;
        a.p.custom = Some(99);
        a.p.normalize_voices();
        assert!(a.p.voices[1].id != one && a.p.custom.is_none());
        while a.p.voices.len() < MAX_VOICES {
            add(&mut a, "x");
        }
        assert!(a.keep_voice(Voice::new("y".into(), 0)).is_err());
    }
    #[test]
    fn unknown_effects_never_cost_the_settings() {
        let p = normalize(
            serde_json::from_str(
                r#"{"revision":2,"mic":70,"voices":[{"nonsense":1},{"name":"A","simple":{}, "id":3,
                "chain":[{"kind":"later"},{"kind":"reverb"}]}],"custom":3}"#,
            )
            .unwrap(),
        );
        assert_eq!((p.mic, p.voices.len(), p.custom), (70, 1, Some(3)));
        assert_eq!(p.voices[0].chain.len(), 1);
    }
    #[test]
    fn the_page_offers_what_fits_its_state() {
        let mut a = app();
        unsafe {
            let empty = ids(&mut a);
            assert!(empty.contains(&NEW) && empty.contains(&IMPORT) && !empty.contains(&DELETE));
            add(&mut a, "A");
            let simple = ids(&mut a);
            for i in 0..MACROS.len() as i32 {
                assert!(simple.contains(&(MACRO + i)) && simple.contains(&(PRESET + i)));
            }
            assert!(simple.contains(&GAIN) && !simple.contains(&ADD) && !simple.contains(&KNOB));
            let id = a.maker.open;
            let voice = a.opened_mut().unwrap();
            voice.go_advanced();
            voice.chain = Kind::ALL[..MAX_BLOCKS].iter().map(|k| Block::new(*k)).collect();
            for i in 0..MAX_BLOCKS {
                a.chain_command(ROW_PICK + i as i32, a.maker.block);
                let seen = ids(&mut a);
                let kind = a.opened_block().unwrap().kind;
                for (n, p) in kind.params().iter().enumerate() {
                    let n = n as i32;
                    if matches!(p.unit, Unit::Pick(_)) {
                        assert!(seen.contains(&(LESS + n)) && seen.contains(&(MORE + n)));
                    } else {
                        assert!(seen.contains(&(KNOB + n)), "{kind:?} {}", p.en);
                    }
                }
                assert!((0..15).all(|r| seen.contains(&(ROW_POWER + r))));
            }
            a.maker.panel = Panel::Icons;
            assert!((0..15).all(|i| ids(&mut a).contains(&(ICON + i))));
            a.maker.panel = Panel::None;
            a.maker.deleting = true;
            assert!(ids(&mut a).contains(&DELETE_YES));
            a.maker.settle();
            a.chain_command(REMOVE, 3);
            a.maker.panel = Panel::Add;
            let kinds = ids(&mut a);
            assert!((0..Kind::ALL.len() as i32).all(|i| kinds.contains(&(KIND + i))));
            assert_eq!(a.maker.open, id);
        }
    }
    #[test]
    fn sliders_follow_the_mouse() {
        let mut a = app();
        add(&mut a, "A");
        unsafe {
            ids(&mut a);
            let middle = |a: &App, id| {
                let r = a.hits.iter().find(|h| h.1 == id).unwrap().0;
                (r.left, (r.left + r.right) / 2, r.right)
            };
            a.drag = MACRO;
            let (left, centre, right) = middle(&a, MACRO);
            for (x, want) in [(left, -100), (centre + 2, 0), (right, 100), (right + 400, 100)] {
                a.knob_drag(x);
                assert_eq!(a.opened().unwrap().simple.macros[0], want);
            }
            a.maker.hover = MACRO;
            assert!(a.knob_wheel(-240));
            assert_eq!(a.opened().unwrap().simple.macros[0], 98);
            a.knob_reset(MACRO);
            assert_eq!(a.opened().unwrap().simple.macros[0], 0);
            a.maker.hover = NEW;
            assert!(!a.knob_wheel(120));
            a.opened_mut().unwrap().go_advanced();
            a.chain_command(KIND + 3, 0);
            ids(&mut a);
            a.drag = KNOB + 1;
            a.knob_drag(middle(&a, KNOB + 1).2);
            assert_eq!(a.opened_block().unwrap().values[1], 20.);
            a.knob_reset(KNOB + 1);
            assert_eq!(a.opened_block().unwrap().values[1], 3.);
        }
    }
    #[test]
    fn chain_can_be_rearranged() {
        let mut a = app();
        add(&mut a, "A");
        a.opened_mut().unwrap().go_advanced();
        let kinds = |a: &App| a.opened().unwrap().chain.iter().map(|b| b.kind).collect::<Vec<_>>();
        for k in [0, 1, 2] {
            a.chain_command(KIND + k, a.maker.block);
        }
        let [x, y, z] = [Kind::ALL[0], Kind::ALL[1], Kind::ALL[2]];
        assert_eq!((kinds(&a), a.maker.block), (vec![x, y, z], 2));
        a.chain_command(UP, 2);
        assert_eq!((kinds(&a), a.maker.block), (vec![x, z, y], 1));
        a.chain_command(TWIN, 1);
        assert_eq!((kinds(&a), a.maker.block), (vec![x, z, z, y], 2));
        a.chain_command(REMOVE, 2);
        a.chain_command(DOWN, 2);
        assert_eq!((kinds(&a), a.maker.block), (vec![x, z, y], 2));
        a.chain_command(ROW_POWER, 2);
        assert!(!a.opened().unwrap().chain[0].on && a.opened().unwrap().edited);
        for _ in 0..30 {
            a.chain_command(KIND + 5, a.maker.block);
        }
        assert_eq!(a.opened().unwrap().chain.len(), MAX_BLOCKS);
        let filter = a.maker.block;
        a.chain_command(LESS, filter);
        assert_eq!(a.opened_block().unwrap().values[0], 3.);
        a.chain_command(MORE, filter);
        assert_eq!(a.opened_block().unwrap().values[0], 0.);
    }
    #[test]
    fn effects_page_shows_custom_voices_on_further_pages() {
        let mut a = app();
        for _ in 0..12 {
            add(&mut a, "A");
        }
        a.p.custom = None;
        a.tab = 60;
        unsafe {
            let count = |v: &[i32]| {
                v.iter().filter(|&&i| (PICK..PICK + 40).contains(&i) || (400..500).contains(&i)).count()
            };
            let first = ids(&mut a);
            assert!(count(&first) == 15 && first.contains(&400) && first.contains(&PICK));
            assert!(!first.contains(&(400 + dsp::RETIRED as i32)));
            a.effect_page = 1;
            let second = ids(&mut a);
            assert_eq!(count(&second), 11);
            assert!(!second.contains(&(400 + dsp::RETIRED as i32)));
            assert!(!second.iter().any(|i| first.contains(i) && (400..500).contains(i)));
            a.only = true;
            a.p.stars.fill(false);
            a.p.voices[4].star = true;
            let only = ids(&mut a);
            assert!(count(&only) == 1 && only.contains(&(PICK + 4)));
        }
    }
    #[test]
    fn shared_names_are_valid_files() {
        let mut a = app();
        add(&mut a, "A/B: <C>?");
        assert_eq!(a.voice_file_name(), "A_B_ _C__.vrvoice");
    }
}
