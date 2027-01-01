use super::*;
use crate::hotkey::{self, Key};
use std::time::{Duration, Instant};
// Preserve the original stop binding immediately after the soundboard slots.
pub(super) const STOP: usize = 24;
const VOICE: usize = STOP + 1;
const VOICE_ON: usize = STOP + 2;
const VOICE_OFF: usize = STOP + 3;
const PUSH_VOICE: usize = STOP + 4;
const HEAR: usize = STOP + 5;
const HEAR_ON: usize = STOP + 6;
const HEAR_OFF: usize = STOP + 7;
const BACKGROUND: usize = STOP + 8;
const MUTE: usize = STOP + 9;
const PUSH_MUTE: usize = STOP + 10;
const BLEEP: usize = STOP + 11;
pub(super) const OWNERS: usize = BLEEP + 1;
pub(super) const SYSTEM: [(usize, &str); 12] = [
    (VOICE, "Voice changer On/Off"),
    (VOICE_ON, "Voice changer On"),
    (VOICE_OFF, "Voice changer Off"),
    (PUSH_VOICE, "Push to Voice changer"),
    (HEAR, "Mic Monitor On/Off"),
    (HEAR_ON, "Mic Monitor On"),
    (HEAR_OFF, "Mic Monitor Off"),
    (BACKGROUND, "Background effects On/Off"),
    (MUTE, "Mute voice On/Off"),
    (PUSH_MUTE, "Push to Mute"),
    (BLEEP, "Push to Bleep out"),
    (STOP, "Stop all sounds"),
];
/// Push to talk has its own place in the settings, because `keys` is stored by
/// position. This is also the largest id that Windows allows for a hot key.
pub(super) const TALK: usize = 0xbffe;
/// The first of one shortcut per effect. They are stored like the effects, by
/// position in `effect_keys`.
pub(super) const EFFECT: usize = 0xb000;
const EFFECT_END: usize = EFFECT + dsp::NAMES.len();
/// The first of one shortcut per custom voice, which keeps it in `Voice::key`.
pub(super) const VOICES: usize = 0xb100;
const VOICES_END: usize = VOICES + crate::voice::MAX_VOICES;
/// Keeps the end of the last word after the key is released.
const TAIL: Duration = Duration::from_millis(150);
#[derive(Default)]
pub(super) struct Talk {
    pub open: bool,
    last: Option<Instant>,
}
impl Talk {
    /// Returns true when the microphone has to open or close.
    fn update(&mut self, down: bool, now: Instant) -> bool {
        if down {
            self.last = Some(now)
        }
        let open = self
            .last
            .is_some_and(|t| now.saturating_duration_since(t) < TAIL);
        std::mem::replace(&mut self.open, open) != open
    }
}
/// `talk` is None without push to talk, otherwise whether its key is held. The key
/// also speaks through Mute, but never through Push to Mute.
pub(super) fn silenced(muted: bool, push_mute: bool, talk: Option<bool>) -> bool {
    push_mute || talk.map_or(muted, |open| !open)
}
#[derive(Default, PartialEq)]
pub(super) struct Holds {
    pub voice: bool,
    pub mute: bool,
    pub bleep: bool,
}
pub(super) const ID_NAMES: [&str; 12] = [
    "Alihkan pengubah suara",
    "Aktifkan pengubah suara",
    "Matikan pengubah suara",
    "Tahan untuk mengubah suara",
    "Alihkan monitor mic",
    "Aktifkan monitor mic",
    "Matikan monitor mic",
    "Alihkan efek latar",
    "Alihkan mode bisu",
    "Tahan untuk membisukan",
    "Tahan untuk menyensor",
    "Hentikan semua klip",
];
// Preserve the legacy system key positions 24..36 in settings.json.
pub(super) fn pad_owner(slot: usize) -> usize {
    if slot < STOP {
        slot
    } else {
        slot + SYSTEM.len()
    }
}
fn owner_slot(owner: usize) -> Option<usize> {
    match owner {
        0..STOP => Some(owner),
        OWNERS.. => Some(owner - SYSTEM.len()),
        _ => None,
    }
}
pub(super) fn talk_name(lang: Language) -> &'static str {
    lang.t("Push to talk", "Tahan untuk bicara")
}
fn owner_name(lang: Language, i: usize) -> String {
    match i {
        TALK => return talk_name(lang).into(),
        EFFECT..EFFECT_END => return dsp::NAMES[i - EFFECT].into(),
        _ => {}
    }
    SYSTEM.iter().find(|(owner, _)| *owner == i).map_or_else(
        || format!("Slot {}", owner_slot(i).unwrap() + 1),
        |(_, name)| {
            lang.t(
                name,
                ID_NAMES[SYSTEM.iter().position(|v| v.0 == i).unwrap()],
            )
            .to_string()
        },
    )
}
impl Pref {
    fn key_mut(&mut self, owner: usize) -> &mut Option<Key> {
        match owner {
            EFFECT..EFFECT_END => &mut self.effect_keys[owner - EFFECT],
            VOICES..VOICES_END => &mut self.voices[owner - VOICES].key,
            _ => &mut self.keys[owner],
        }
    }
    /// Every shortcut that is registered with the system, with its owner.
    fn owned(&self) -> impl Iterator<Item = (usize, Key)> + '_ {
        let effects = self.effect_keys.iter().enumerate();
        let voices = self.voices.iter().enumerate();
        self.keys
            .iter()
            .enumerate()
            .chain(effects.map(|(i, k)| (EFFECT + i, k)))
            .chain(voices.map(|(i, v)| (VOICES + i, &v.key)))
            .filter_map(|(owner, k)| Some((owner, (*k)?)))
    }
    /// Takes the key away from every other shortcut. Returns the previous owner.
    fn free(&mut self, key: Key) -> Option<usize> {
        let owner = self.owned().find(|(_, k)| *k == key)?.0;
        *self.key_mut(owner) = None;
        Some(owner)
    }
    /// Gives the key to one owner only. Returns the previous one.
    fn assign(&mut self, owner: usize, key: Key) -> Option<usize> {
        let before = self.free(key);
        *self.key_mut(owner) = Some(key);
        before.filter(|&o| o != owner)
    }
}
impl App {
    fn owner_name(&self, owner: usize) -> String {
        match owner {
            VOICES..VOICES_END => self.p.voices[owner - VOICES].name.clone(),
            _ => owner_name(self.p.language, owner),
        }
    }
    // RegisterHotKey only reports presses. Poll just the active chords until release.
    pub(super) unsafe fn release_keys(&mut self) {
        let down = |vk| GetAsyncKeyState(vk as i32) < 0;
        let held = |i: usize| {
            self.p.keys[i].is_some_and(|k| {
                down(k.vk)
                    && [
                        (MOD_CONTROL, VK_CONTROL),
                        (MOD_ALT, VK_MENU),
                        (MOD_SHIFT, VK_SHIFT),
                    ]
                    .iter()
                    .all(|&(bit, vk)| k.mods & bit == 0 || down(vk as u32))
            })
        };
        let old = std::mem::take(&mut self.holds);
        self.holds.voice = old.voice && held(PUSH_VOICE);
        self.holds.mute = old.mute && held(PUSH_MUTE);
        self.holds.bleep = old.bleep && held(BLEEP);
        if self.holds == Holds::default() {
            KillTimer(self.hw, 2);
        }
        if self.holds != old {
            self.sync();
        }
    }
    /// Looks at one key only and never sees what else is typed.
    pub(super) unsafe fn talk_poll(&mut self) {
        let Some(key) = self.p.talk_key() else {
            return;
        };
        let others = self.p.owned().filter(|_| self.p.shortcuts).map(|(_, k)| k);
        let down = hotkey::talks(key, others, |vk| GetAsyncKeyState(vk as i32) < 0);
        if self.talk.update(down, Instant::now()) {
            self.sync();
        }
    }
    /// Push to talk also works while the other shortcuts are off. Otherwise that
    /// switch would leave a microphone that never opens.
    unsafe fn talk_apply(&mut self) {
        self.talk = Talk::default();
        KillTimer(self.hw, 4);
        #[cfg(target_os = "macos")]
        UnregisterHotKey(self.hw, TALK as i32 + 1);
        if let Some(_key) = self.p.talk_key().filter(|_| self.capture.is_none()) {
            #[cfg(target_os = "macos")]
            if RegisterHotKey(self.hw, TALK as i32 + 1, _key.mods | MOD_NOREPEAT, _key.vk) == 0 {
                self.taken.push(TALK);
            }
            SetTimer(self.hw, 4, 15, None);
        }
        self.sync();
    }
    pub(super) unsafe fn talk_toggle(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if self.p.talk.is_none() {
            // Without a key the microphone could never open.
            return self.shortcut_command(352);
        }
        self.p.ptt ^= true;
        self.shortcuts_apply();
        self.talk_label();
        self.save()?;
        Ok(())
    }
    unsafe fn talk_label(&mut self) {
        let l = self.p.language;
        let msg = match self.p.talk_key() {
            Some(k) => localized!(
                l,
                "Push to talk on   •   Hold {} to speak",
                "Tahan untuk bicara aktif   •   Tahan {} saat berbicara",
                k.name()
            ),
            None if self.muted => l
                .t("Push to talk off. You are muted.", "Tahan untuk bicara nonaktif. Mikrofon dibisukan.")
                .into(),
            None => l
                .t(
                    "Push to talk off. The microphone stays open while it is on.",
                    "Tahan untuk bicara nonaktif. Mikrofon terbuka terus selama menyala.",
                )
                .into(),
        };
        self.label(100, &msg);
    }
    unsafe fn talk_capture(&mut self, key: Key) {
        if key.mods == 0 && matches!(key.vk as u16, VK_DELETE | VK_BACK) {
            self.p.talk = None;
            self.p.ptt = false;
        } else {
            if let Err(why) = key.check_talk() {
                return self.try_again(why);
            }
            let before = (self.p.talk, self.p.ptt);
            let moved = self.p.free(key);
            self.p.talk = Some(key);
            self.p.ptt = true;
            self.capture = None;
            self.shortcuts_apply();
            if self.taken.contains(&TALK) {
                (self.p.talk, self.p.ptt) = before;
                if let Some(owner) = moved {
                    *self.p.key_mut(owner) = Some(key);
                }
                self.capture = Some(TALK);
                self.shortcuts_apply();
                return self.in_use(key);
            }
        }
        self.capture = None;
        self.shortcuts_apply();
        self.talk_label();
        if let Err(e) = self.save() {
            self.label(100, &self.p.language.error(&e.to_string()));
        }
    }
    unsafe fn try_again(&mut self, why: &str) {
        let why = self.p.language.message(why);
        self.label(
            100,
            &localized!(
                self.p.language,
                "{why}. Try again or press Esc.",
                "{why}. Coba lagi atau tekan Esc."
            ),
        );
    }
    unsafe fn in_use(&mut self, key: Key) {
        self.label(
            100,
            &localized!(
                self.p.language,
                "{} is in use by another app. Try another key.",
                "{} dipakai aplikasi lain. Coba yang lain.",
                key.name()
            ),
        );
    }
    /// Empty slots release their key so other programs can use it.
    pub(super) unsafe fn shortcuts_apply(&mut self) {
        if self.holds != Holds::default() {
            self.holds = Holds::default();
            KillTimer(self.hw, 2);
            self.sync();
        }
        self.taken.clear();
        for i in 0..self.registered_keys {
            UnregisterHotKey(self.hw, i as i32 + 1);
        }
        for i in (EFFECT..EFFECT_END).chain(VOICES..VOICES_END) {
            UnregisterHotKey(self.hw, i as i32 + 1);
        }
        self.registered_keys = self.p.keys.len();
        if self.p.shortcuts && self.capture.is_none() {
            for (i, k) in self.p.owned() {
                let used = i >= EFFECT
                    || owner_slot(i)
                        .is_none_or(|slot| self.p.pads.get(slot).is_some_and(Option::is_some));
                if used && RegisterHotKey(self.hw, i as i32 + 1, k.mods | MOD_NOREPEAT, k.vk) == 0 {
                    self.taken.push(i);
                }
            }
        }
        self.talk_apply();
    }
    pub(super) unsafe fn shortcuts_init(&mut self) {
        self.shortcuts_apply();
        if !self.taken.is_empty() {
            let n = self.taken.len();
            self.label(
                100,
                &localized!(
                    self.p.language,
                    "Shortcuts in use by another app: {n}",
                    "{n} tombol pintas sedang dipakai aplikasi lain"
                ),
            );
        }
    }
    pub(super) unsafe fn shortcut_cancel(&mut self) {
        if self.capture.take().is_some() {
            self.shortcuts_apply();
            self.label(
                100,
                self.p.language.t(
                    "Shortcut assignment canceled",
                    "Pengaturan tombol pintas dibatalkan",
                ),
            );
        }
    }
    pub(super) unsafe fn shortcut_command(
        &mut self,
        id: i32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if id == 331 {
            self.p.shortcuts ^= true;
            self.shortcuts_apply();
            self.save()?;
            self.label(
                100,
                if self.p.shortcuts {
                    self.p
                        .language
                        .t("Global shortcuts enabled", "Tombol pintas global aktif")
                } else {
                    self.p
                        .language
                        .t("Global shortcuts disabled", "Tombol pintas global nonaktif")
                },
            );
            return Ok(());
        }
        let owner = match id {
            340..=351 => SYSTEM[(id - 340) as usize].0,
            352 => TALK,
            EFFECT_BIND.. if id < EFFECT_BIND + dsp::NAMES.len() as i32 => {
                EFFECT + (id - EFFECT_BIND) as usize
            }
            maker::BIND_VOICE.. if id < PAD_BASE => VOICES + (id - maker::BIND_VOICE) as usize,
            _ => pad_owner(pad_action(id).unwrap().0),
        };
        if owner >= VOICES && owner != TALK && owner - VOICES >= self.p.voices.len() {
            return Ok(());
        }
        self.capture = Some(owner);
        // Release our own keys, otherwise Windows would not deliver them here.
        self.shortcuts_apply();
        SetFocus(self.hw);
        self.label(
            100,
            &localized!(
                self.p.language,
                "{}   •   Press a key combination. Esc cancels, Delete clears.",
                "{}   •   Tekan kombinasi tombol. Esc batal, Delete hapus.",
                self.owner_name(owner)
            ),
        );
        Ok(())
    }
    /// Returns true when the key press belongs to an ongoing capture.
    pub(super) unsafe fn shortcut_key(&mut self, vk: u32) -> bool {
        let Some(owner) = self.capture else {
            return false;
        };
        if hotkey::is_modifier(vk) {
            return true;
        }
        let held = |k: u16| GetKeyState(k as i32) < 0;
        let mut mods = 0;
        for (k, bit) in [
            (VK_CONTROL, MOD_CONTROL),
            (VK_MENU, MOD_ALT),
            (VK_SHIFT, MOD_SHIFT),
            (VK_LWIN, MOD_WIN),
            (VK_RWIN, MOD_WIN),
        ] {
            if held(k) {
                mods |= bit
            }
        }
        if mods == 0 && vk == VK_ESCAPE as u32 {
            self.shortcut_cancel();
            return true;
        }
        if owner == TALK {
            self.talk_capture(Key { mods, vk });
            return true;
        }
        let msg = if mods == 0 && matches!(vk as u16, VK_DELETE | VK_BACK) {
            *self.p.key_mut(owner) = None;
            self.capture = None;
            self.shortcuts_apply();
            localized!(
                self.p.language,
                "Removed shortcut for {}",
                "Tombol pintas {} dihapus",
                self.owner_name(owner)
            )
        } else {
            let key = match (Key { mods, vk }).check() {
                Ok(k) => k,
                Err(why) => {
                    self.try_again(why);
                    return true;
                }
            };
            // Taking it away would open the microphone without a warning.
            if self.p.talk == Some(key) {
                self.try_again("Tombol itu dipakai untuk bicara");
                return true;
            }
            let voices = |p: &Pref| p.voices.iter().map(|v| v.key).collect::<Vec<_>>();
            let before = (self.p.keys.clone(), self.p.effect_keys.clone(), voices(&self.p));
            let moved = self.p.assign(owner, key);
            let enabled = std::mem::replace(&mut self.p.shortcuts, true);
            self.capture = None;
            self.shortcuts_apply();
            if self.taken.contains(&owner) {
                let keys;
                (self.p.keys, self.p.effect_keys, keys) = before;
                for (v, key) in self.p.voices.iter_mut().zip(keys) {
                    v.key = key;
                }
                self.p.shortcuts = enabled;
                self.capture = Some(owner);
                self.shortcuts_apply();
                self.in_use(key);
                return true;
            }
            match moved {
                Some(i) => localized!(
                    self.p.language,
                    "{}   •   {}   •   moved from {}",
                    "{}   •   {}   •   dipindah dari {}",
                    self.owner_name(owner),
                    key.name(),
                    self.owner_name(i)
                ),
                None => format!(
                    "{}   •   {}",
                    self.owner_name(owner),
                    key.name()
                ),
            }
        };
        self.label(100, &msg);
        if let Err(e) = self.save() {
            self.label(100, &self.p.language.error(&e.to_string()));
        }
        true
    }
    pub(super) unsafe fn shortcut_pressed(&mut self, id: usize) {
        if !self.p.shortcuts || self.capture.is_some() {
            return;
        }
        let owner = id.wrapping_sub(1);
        let command = match owner {
            STOP => 35,
            VOICE => 85,
            VOICE_ON | VOICE_OFF => {
                if self.p.enabled == (owner == VOICE_ON) {
                    return;
                }
                85
            }
            HEAR => 502,
            HEAR_ON => 503,
            HEAR_OFF => 504,
            BACKGROUND => 333,
            MUTE => 334,
            PUSH_VOICE | PUSH_MUTE | BLEEP => {
                if SetTimer(self.hw, 2, 15, None) == 0 {
                    return;
                }
                match owner {
                    PUSH_VOICE => self.holds.voice = true,
                    PUSH_MUTE => self.holds.mute = true,
                    _ => self.holds.bleep = true,
                }
                self.sync();
                return;
            }
            // The key is for hearing that effect, so it also turns effects on.
            EFFECT..EFFECT_END => {
                self.p.enabled = true;
                400 + (owner - EFFECT) as i32
            }
            VOICES..VOICES_END if owner - VOICES < self.p.voices.len() => {
                self.p.enabled = true;
                maker::PICK + (owner - VOICES) as i32
            }
            EFFECT_END.. => return,
            _ => match owner_slot(owner) {
                Some(i) if i < self.p.pads.len() => pad_id(i, PLAY),
                _ => return,
            },
        };
        if let Err(e) = self.command(command, None) {
            self.label(100, &self.p.language.error(&e.to_string()));
        } else if self.p.alert
            && ((STOP + 1..OWNERS).contains(&owner) || (EFFECT..VOICES_END).contains(&owner))
        {
            MessageBeep(MB_OK);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn push_to_talk_keeps_the_last_word() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut talk = Talk::default();
        assert!(!talk.update(false, at(0)) && !talk.open);
        assert!(talk.update(true, at(15)) && talk.open);
        assert!(!talk.update(true, at(900)) && talk.open);
        assert!(!talk.update(false, at(1049)) && talk.open);
        assert!(!talk.update(true, at(1049)) && talk.open, "pressed again in time");
        assert!(talk.update(false, at(1199)) && !talk.open);
        assert!(!talk.update(false, at(1300)));
    }
    #[test]
    fn one_owner_per_key() {
        let key = |vk| Key { mods: 0, vk };
        let mut p = Pref::default();
        assert_eq!(p.assign(VOICE, key(0x70)), None);
        assert_eq!(p.assign(EFFECT + 1, key(0x70)), Some(VOICE));
        assert_eq!(p.assign(EFFECT + 1, key(0x70)), None);
        assert_eq!(p.assign(EFFECT + 1, key(0x71)), None);
        assert_eq!(p.owned().collect::<Vec<_>>(), [(EFFECT + 1, key(0x71))]);
        assert_eq!(p.assign(EFFECT + dsp::CLEAN, key(0x71)), Some(EFFECT + 1));
        assert_eq!(p.assign(0, key(0x71)), Some(EFFECT + dsp::CLEAN));
        assert_eq!(p.owned().collect::<Vec<_>>(), [(0, key(0x71))]);
        assert_eq!((p.free(key(0x71)), p.free(key(0x71))), (Some(0), None));
        p.voices = [1, 2].map(|id| crate::voice::Voice::new("A".into(), id)).into();
        assert_eq!(p.assign(EFFECT, key(0x72)), None);
        assert_eq!(p.assign(VOICES + 1, key(0x72)), Some(EFFECT));
        assert_eq!(p.owned().collect::<Vec<_>>(), [(VOICES + 1, key(0x72))]);
        assert_eq!(p.voices[1].key, Some(key(0x72)));
    }
    #[test]
    fn shortcut_ids_never_overlap() {
        assert!(pad_owner(MAX_SLOTS) < EFFECT && EFFECT_END <= VOICES);
        assert!(VOICES_END <= TALK && TALK < 0xbfff);
        let names: Vec<_> = (EFFECT..EFFECT_END)
            .map(|i| owner_name(Language::English, i))
            .collect();
        assert_eq!(names, dsp::NAMES);
    }
    #[test]
    fn push_to_talk_opens_mute_but_not_push_to_mute() {
        assert!(!silenced(false, false, None) && silenced(true, false, None));
        assert!(silenced(false, false, Some(false)), "closed until the key is held");
        assert!(!silenced(false, false, Some(true)) && !silenced(true, false, Some(true)));
        assert!(silenced(false, true, Some(true)) && silenced(false, true, None));
    }
}
