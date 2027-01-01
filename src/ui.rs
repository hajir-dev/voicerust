macro_rules! localized {
    ($lang:expr,$en:literal,$id:literal $(,$arg:expr)* $(,)?) => {
        match $lang { Language::English=>format!($en,$($arg),*),Language::Indonesian=>format!($id,$($arg),*) }
    }
}
mod settings;
use settings::{Board, Language};
mod canvas;
mod library;
mod maker;
mod share;
mod shortcuts;
mod updates;
mod net;
mod clip_api;
mod popular;
#[cfg_attr(target_os = "macos", path = "mac/tray.rs")]
mod tray;
#[cfg_attr(target_os = "macos", path = "mac/startup.rs")]
mod startup;
use crate::{
    audio::{self, Audio, Controls, Fault, Play},
    dsp,
    recovery::{Retry, Step},
    win32::*,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    mem::zeroed,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{atomic::Ordering::Relaxed, Arc},
};
/// Header space for the window buttons, which macOS puts on the left.
const LEAD: i32 = if MAC { 58 } else { 0 };
const MAC: bool = cfg!(target_os = "macos");
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Pref {
    language: Language,
    background: bool,
    clips_follow_default: bool,
    imported_100: bool,
    popular_boards: Vec<Option<usize>>,
    board_name: String,
    board_index: usize,
    other_boards: Vec<Board>,
    /// Missing in files from 0.10 and earlier, which used a quiet default.
    #[serde(default)]
    revision: u32,
    adapted: Option<(String, [usize; 4])>,
    stars: Vec<bool>,
    enabled: bool,
    tone: Vec<[usize; 4]>,
    input: String,
    /// What the user hears. None is off and an empty name is the Windows default.
    monitor: Option<String>,
    monitor_volume: usize,
    hear: bool,
    /// The cable has been set up once. Later choices of the user are kept.
    cable_ready: bool,
    mode: usize,
    mic: usize,
    sound: usize,
    pads: Vec<Option<PathBuf>>,
    pad_volumes: Vec<usize>,
    library: Option<PathBuf>,
    keys: Vec<Option<crate::hotkey::Key>>,
    /// The microphone only opens while the `talk` key is held.
    ptt: bool,
    talk: Option<crate::hotkey::Key>,
    effect_keys: Vec<Option<crate::hotkey::Key>>,
    shortcuts: bool,
    alert: bool,
    ambience: bool,
    /// Clips play together instead of replacing each other.
    overlap: bool,
    #[serde(deserialize_with = "crate::voice::lenient")]
    voices: Vec<crate::voice::Voice>,
    /// The custom voice that sounds instead of the effect `mode`.
    custom: Option<u32>,
    /// The name that others see on shared items.
    author: String,
}
impl Default for Pref {
    fn default() -> Self {
        Self {
            language: Language::English,
            background: true,
            clips_follow_default: true,
            imported_100: false,
            popular_boards: vec![],
            board_name: String::new(),
            board_index: 0,
            other_boards: vec![],
            revision: 2,
            adapted: None,
            stars: vec![true, true, true, true, false, false, false],
            enabled: true,
            tone: (0..dsp::NAMES.len()).map(dsp::defaults).collect(),
            input: String::new(),
            monitor: None,
            monitor_volume: 100,
            hear: false,
            cable_ready: false,
            mode: 0,
            mic: 100,
            sound: 60,
            pads: vec![None; DEFAULT_SLOTS],
            pad_volumes: vec![100; DEFAULT_SLOTS],
            library: None,
            keys: vec![None; shortcuts::OWNERS],
            ptt: false,
            talk: None,
            effect_keys: vec![None; dsp::NAMES.len()],
            shortcuts: true,
            alert: true,
            ambience: false,
            overlap: false,
            voices: vec![],
            custom: None,
            author: String::new(),
        }
    }
}
impl Pref {
    /// The push to talk key while that mode is on.
    fn talk_key(&self) -> Option<crate::hotkey::Key> {
        self.talk.filter(|_| self.ptt)
    }
    fn eq(&self) -> [usize; 4] {
        self.adapted
            .as_ref()
            .map_or(self.tone[self.mode], |(_, v)| *v)
    }
    fn eq_mut(&mut self) -> &mut [usize; 4] {
        match self.adapted.as_mut() {
            Some((_, v)) => v,
            None => &mut self.tone[self.mode],
        }
    }
}
fn path() -> PathBuf {
    #[cfg(target_os = "macos")]
    let root = crate::mac::data_dir();
    #[cfg(windows)]
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    root.join("VoiceRust/settings.json")
}
fn load() -> Pref {
    let p: Pref = std::fs::read(path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    normalize(p)
}
fn normalize(mut p: Pref) -> Pref {
    if p.revision == 0 {
        // 50 was the untouched default and halved every voice.
        if p.mic == 50 {
            p.mic = 100;
        }
        p.revision = 1;
    }
    p.board_index = p.board_index.min(p.other_boards.len());
    p.normalize_slots();
    p.effect_keys.resize(dsp::NAMES.len(), None);
    for k in p.keys.iter_mut().chain(&mut p.effect_keys) {
        *k = k.filter(|k| k.check().is_ok());
    }
    p.normalize_voices();
    p.talk = p.talk.filter(|k| k.check_talk().is_ok());
    p.stars.resize(dsp::NAMES.len(), false);
    p.tone.truncate(dsp::NAMES.len());
    while p.tone.len() < dsp::NAMES.len() {
        p.tone.push(dsp::defaults(p.tone.len()));
    }
    p.mode = p.mode.min(dsp::NAMES.len() - 1);
    // Its shortcut is free again, and who used it hears the natural voice.
    p.effect_keys[dsp::RETIRED] = None;
    p.stars[dsp::RETIRED] = false;
    if p.mode == dsp::RETIRED {
        p.mode = 0;
    }
    for n in p.tone.iter_mut().flatten() {
        *n = (*n).min(100)
    }
    if let Some((_, v)) = p.adapted.as_mut() {
        for gain in v {
            *gain = (*gain).min(100);
        }
    }
    p.mic = p.mic.min(100);
    p.sound = p.sound.min(100);
    p.monitor_volume = p.monitor_volume.min(100);
    p
}
#[derive(Default)]
struct App {
    updates: updates::Updates,
    pack: Option<popular::Download>,
    device_page: [usize; 2],
    editing: Option<bool>,
    confirming_delete: bool,
    board_cursor: Option<usize>,
    library: library::Library,
    maker: maker::Maker,
    share: share::Share,
    /// Page of the effects, which custom voices can fill.
    effect_page: usize,
    scroll: i32,
    grab: i32,
    wheel: i32,
    holds: shortcuts::Holds,
    talk: shortcuts::Talk,
    muted: bool,
    capture: Option<usize>,
    taken: Vec<usize>,
    registered_keys: usize,
    /// Turns the microphone on at the next tick, once.
    wake: bool,
    /// Windows itself plays into the cable, so the user hears nothing.
    lost: bool,
    naming: Option<std::sync::mpsc::Receiver<Result<&'static str, String>>>,
    hw: HWND,
    p: Pref,
    controls: Arc<Controls>,
    audio: Option<Audio>,
    /// Waits for a device that disappeared while the microphone was on.
    retry: Option<Retry>,
    /// When the last device returned and how many attempts that took.
    returned: Option<(std::time::Instant, usize)>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    /// Outputs a person can listen to, without virtual cables.
    ears: Vec<String>,
    clips: crate::clips::Clips,
    last_clip: Option<usize>,
    font: HFONT,
    tab: i32,
    status: String,
    startup: bool,
    hits: Vec<(RECT, i32)>,
    drag: i32,
    alpha: bool,
    only: bool,
    peaks: [u8; 32],
    cache: RefCell<std::collections::HashMap<(usize, i32, u32), Vec<u8>>>,
    scale: f32,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)}}
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
const BG: u32 = 0x161215;

const DEFAULT_SLOTS: usize = 10;
// Four commands per pad must fit the low word of WM_COMMAND.
const PAD_BASE: i32 = 2000;
const MAX_SLOTS: usize = (65536 - PAD_BASE as usize) / 4;
/// Sets the shortcut of an effect, by position like the commands from 400.
const EFFECT_BIND: i32 = 800;
const PLAY: i32 = 0;
const EDIT: i32 = 1;
const CLEAR: i32 = 2;
const BIND: i32 = 3;
fn pad_id(i: usize, op: i32) -> i32 {
    PAD_BASE + 4 * i as i32 + op
}
fn pad_action(id: i32) -> Option<(usize, i32)> {
    if !(PAD_BASE..=65535).contains(&id) {
        return None;
    }
    let code = id - PAD_BASE;
    Some(((code / 4) as usize, code % 4))
}
// Slider hits stay local to the mouse handler, outside the WM_COMMAND range.
const PAD_VOLUME: i32 = 65536;
const ROW: i32 = 151;
const VIEW: i32 = ROW * 3;
impl App {
    fn playable_clip(&self) -> Option<usize> {
        self.last_clip
            .filter(|&i| self.p.pads.get(i).is_some_and(Option::is_some))
            .or_else(|| self.p.pads.iter().position(Option::is_some))
    }
    fn max_scroll(&self) -> i32 {
        let cells = (self.p.pads.len() + 1).min(MAX_SLOTS);
        (ROW * cells.div_ceil(4) as i32 - VIEW).max(0)
    }
    fn thumb(&self) -> i32 {
        (VIEW * VIEW / (VIEW + self.max_scroll())).max(22)
    }
    fn thumb_top(&self) -> i32 {
        self.scroll * (VIEW - self.thumb()) / self.max_scroll().max(1)
    }
}
const TRACK_TOP: i32 = 122;
const WHITE: u32 = 0xffffff;
#[cfg(target_os = "macos")]
unsafe fn picker(_: HWND) -> Option<PathBuf> {
    crate::mac::choose_clip()
}
#[cfg(windows)]
unsafe fn picker(h: HWND) -> Option<PathBuf> {
    let mut buf = [0u16; 32768];
    let filter = w("Audio (WAV, MP3, OGG, FLAC)\0*.wav;*.mp3;*.ogg;*.flac\0\0");
    let mut f: OPENFILENAMEW = zeroed();
    f.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    f.hwndOwner = h;
    f.lpstrFilter = filter.as_ptr();
    f.lpstrFile = buf.as_mut_ptr();
    f.nMaxFile = buf.len() as u32;
    f.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
    if GetOpenFileNameW(&mut f) == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..buf.iter().position(|&u| u == 0)?]).into())
}
impl App {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn live(&self) -> bool {
        self.audio.as_ref().is_some_and(Audio::live)
    }
    fn playing(&self) -> bool {
        self.audio.as_ref().is_some_and(Audio::playing)
    }
    /// The microphone is off, but turns on again when its device returns.
    fn waiting(&self) -> bool {
        self.retry.is_some() && !self.live()
    }
    unsafe fn item(&self, id: i32) -> HWND {
        GetDlgItem(self.hw, id)
    }
    unsafe fn label(&mut self, _id: i32, s: &str) {
        self.status = s.into();
        InvalidateRect(self.hw, null(), 0);
    }
    unsafe fn add(&self, id: i32, s: &str, x: i32, y: i32, width: i32, height: i32) {
        let (class, style) = ("EDIT", WS_TABSTOP | ES_AUTOHSCROLL as u32);
        let h = CreateWindowExW(
            0,
            w(class).as_ptr(),
            w(s).as_ptr(),
            WS_VISIBLE | WS_CHILD | style,
            self.px(x),
            self.px(y),
            self.px(width),
            self.px(height),
            self.hw,
            id as _,
            GetModuleHandleW(null()),
            null(),
        );
        SendMessageW(h, WM_SETFONT, self.font as usize, 1);
    }
    fn has_cable(&self) -> bool {
        crate::devices::cable(&self.outputs).is_some()
    }
    /// Main output and monitor. Other programs listen to the cable. Without one,
    /// everything goes straight to the device the user hears.
    fn route(&self) -> (String, Option<String>) {
        match crate::devices::cable(&self.outputs) {
            Some(cable) => (cable.clone(), self.p.monitor.clone()),
            None => (self.p.monitor.clone().unwrap_or_default(), None),
        }
    }
    /// Clip volume on the main output and the share of it on the monitor.
    fn levels(&self, slot: Option<usize>) -> (f32, usize) {
        let gain = slot
            .and_then(|i| self.p.pad_volumes.get(i))
            .copied()
            .unwrap_or(100);
        let clip = self.p.sound as f32 * gain as f32 / 100.;
        let own = self.p.monitor_volume;
        if self.has_cable() {
            (clip, own)
        } else {
            (clip * own as f32 / 100., 100)
        }
    }
    /// Uses a newly installed VB-CABLE without asking, once.
    unsafe fn adopt_cable(&mut self) {
        if self.p.cable_ready || !self.has_cable() {
            return;
        }
        let now = |name: &str, input| match name {
            "" => audio::default_name(input),
            n => Some(n.to_string()),
        };
        let monitor = self.p.monitor.clone().unwrap_or_default();
        // Real devices the user already chose are kept.
        let Some(plan) = crate::devices::plan(
            &self.inputs,
            &self.outputs,
            now(&self.p.input, true).as_deref(),
            now(&monitor, false).as_deref(),
        ) else {
            return;
        };
        self.p.input = plan.input;
        self.p.monitor = plan.monitor;
        self.audio = None;
        self.retry = None;
        self.wake = true;
        self.p.cable_ready = true;
        self.naming = Some(crate::micname::start(false));
        if let Err(e) = self.save() {
            self.label(100, &e.to_string());
        }
    }
    unsafe fn devices(&mut self) {
        self.inputs = audio::devices(true);
        self.outputs = audio::devices(false);
        self.adopt_cable();
        self.listed();
    }
    /// Updates everything that follows from the two device lists.
    fn listed(&mut self) {
        self.lost = crate::devices::cable(&self.outputs).cloned() == audio::default_name(false)
            && crate::devices::cable(&self.outputs).is_some();
        self.ears = self.outputs.clone();
        self.ears.retain(|n| !crate::devices::is_virtual(n));
        for side in 0..2 {
            self.device_page[side] = self.options(side).1 / 4;
        }
    }
    unsafe fn init(&mut self) {
        self.add(16, "", 772, 155, 207, 22);
        SendMessageW(self.item(16), 0xc5, 24, 0);
        ShowWindow(self.item(16), SW_HIDE);
        self.add(maker::FIELD, "", 322, 80, 230, 23);
        SendMessageW(self.item(maker::FIELD), 0xc5, crate::voice::NAME_LENGTH, 0);
        ShowWindow(self.item(maker::FIELD), SW_HIDE);
        self.add(share::FIELD, "", 276, 226, 488, 23);
        SendMessageW(self.item(share::FIELD), 0xc5, 24, 0);
        ShowWindow(self.item(share::FIELD), SW_HIDE);
        self.add(15, "", 56, 125, 552, 23);
        SendMessageW(self.item(15), 0xc5, 72, 0);
        self.add(14, "", 634, 270, 275, 22);
        SendMessageW(self.item(14), 0xc5, 92, 0);
        self.import_cached_pack();
        self.devices();
        if self.naming.is_none()
            && self.p.cable_ready
            && crate::devices::needs_line_names(&self.outputs)
            && !cfg!(debug_assertions)
        {
            self.naming = Some(crate::micname::start(true));
        }
        #[cfg(target_os = "macos")]
        crate::mac::set_menu(self.p.language == Language::Indonesian);
        self.show_tab(60);
        self.updates.check(true);
        self.sync();
        self.shortcuts_init();
        self.wake = true;
        SetTimer(self.hw, 1, 300, None);
        SetTimer(self.hw, 3, 65, None);
    }
    unsafe fn show_tab(&mut self, id: i32) {
        if self.tab != id {
            if let Some(a) = self.audio.as_mut().filter(|a| a.sounding(None)) {
                a.stop();
            }
        }
        self.editing = None;
        ShowWindow(self.item(16), SW_HIDE);
        ShowWindow(self.item(maker::FIELD), SW_HIDE);
        self.maker.settle();
        self.share_settle();
        self.tab = id;
        if id == maker::TAB {
            self.maker_open();
        }
        self.confirming_delete = false;
        self.board_cursor = None;
        if id == 71 {
            self.library_open();
        }
        if id == 62 {
            self.startup = std::env::current_exe()
                .and_then(|exe| startup::enabled(&exe))
                .unwrap_or(false);
        }
        if id == 64 {
            // A cable installed meanwhile shows up without a restart.
            self.devices();
        }
        for (n, t) in [(14, 60), (15, 71)] {
            ShowWindow(self.item(n), if t == id { SW_SHOW } else { SW_HIDE });
        }
    }
    unsafe fn sync(&self) {
        for (k, v) in self.controls.tone.iter().zip(self.p.eq()) {
            k.store(v, Relaxed)
        }
        self.controls
            .bypass
            .store(!(self.p.enabled || self.holds.voice || self.share.trial.is_some()), Relaxed);
        let talk = self.p.talk_key().map(|_| self.talk.open);
        self.controls.muted.store(
            shortcuts::silenced(self.muted, self.holds.mute, talk),
            Relaxed,
        );
        self.controls.bleep.store(self.holds.bleep, Relaxed);
        self.controls.ambience.store(self.p.ambience, Relaxed);
        let custom = self.share.trial.as_ref().or(self.p.chosen());
        self.controls.custom.send(custom.map(crate::rack::Patch::new));
        self.controls
            .effect
            .store(custom.map_or(self.p.mode, |_| dsp::CUSTOM), Relaxed);
        self.controls.gain.store(self.p.mic, Relaxed);
        self.controls.hear.store(self.p.hear, Relaxed);
        self.controls.monitor.store(self.p.monitor_volume, Relaxed);
        if let Some(a) = &self.audio {
            a.volumes(|slot| self.levels(slot))
        }
        InvalidateRect(self.hw, null(), 0);
    }
    fn save(&self) -> std::io::Result<()> {
        let file = path();
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, serde_json::to_vec_pretty(&self.p)?)
    }
    unsafe fn adjust(&mut self, x: i32, y: i32) {
        if self.drag == 117 {
            let pos = (y as f32 / self.scale).round() as i32 - TRACK_TOP - self.grab;
            let travel = (VIEW - self.thumb()).max(1);
            self.scroll = pos.clamp(0, travel) * self.max_scroll() / travel;
            InvalidateRect(self.hw, null(), 0);
            return;
        }
        if self.drag >= maker::KNOB {
            return self.knob_drag(x);
        }
        let (left, width) = canvas::track(self.tab, self.drag);
        let value = (((x as f32 / self.scale - left as f32) / width as f32) * 100.)
            .round()
            .clamp(0., 100.) as usize;
        match self.drag {
            110..=113 => self.p.eq_mut()[(self.drag - 110) as usize] = value,
            114 => self.p.mic = value,
            115 => self.p.sound = value,
            116 => self.p.monitor_volume = value,
            PAD_VOLUME.. => {
                let Some(v) = self
                    .p
                    .pad_volumes
                    .get_mut((self.drag - PAD_VOLUME) as usize)
                else {
                    return;
                };
                *v = value;
            }
            _ => return,
        }
        self.sync();
    }
    unsafe fn paint(&mut self, dc: HDC) {
        let mem = CreateCompatibleDC(dc);
        let (width, height) = (self.px(1040), self.px(650));
        let bmp = CreateCompatibleBitmap(dc, width, height);
        let old = SelectObject(mem, bmp);
        let mut c = canvas::Canvas {
            dc: mem,
            scale: self.scale,
            hits: vec![],
            tab: self.tab,
            hover: self.maker.hover,
        };
        c.paint(self);
        self.hits = c.hits;
        BitBlt(dc, 0, 0, width, height, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
    fn engine(&mut self) -> Result<&mut Audio, Box<dyn std::error::Error>> {
        if self.audio.is_none() {
            let (output, monitor) = self.route();
            self.audio = Some(Audio::open(&output, monitor.as_deref())?);
        }
        Ok(self.audio.as_mut().unwrap())
    }
    fn clip_output(&self, default: Option<String>) -> Option<String> {
        if !self.has_cable() {
            return None; // The main stream already plays locally.
        }
        let selected = self.p.monitor.as_ref()?;
        let named = (!selected.is_empty() && !crate::devices::is_virtual(selected))
            .then(|| selected.clone());
        if self.p.clips_follow_default || named.is_none() {
            default.filter(|n| !crate::devices::is_virtual(n))
                .or(named)
                .or_else(|| crate::devices::real(&self.outputs, None))
        } else {
            named
        }
    }
    /// Without a slot it is a preview, which only the user hears.
    fn play_clip(
        &mut self,
        path: &std::path::Path,
        slot: Option<usize>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cable = self.has_cable();
        let local = self.clip_output(audio::default_name(false));
        if cable && slot.is_none() && local.is_none() {
            return Err(self.p.language.t("Select a local output first.", "Pilih keluaran lokal dahulu.").into());
        }
        let decoded = self.clips.get(path);
        let overlap = self.p.overlap;
        self.engine()?;
        let mut audio = self.audio.take().unwrap();
        let clip = Play {
            slot,
            path,
            decoded,
            overlap,
            local: local.as_deref(),
        };
        let played = audio.play(clip, |slot| self.levels(slot));
        self.audio = Some(audio);
        played
    }
    unsafe fn command(
        &mut self,
        id: i32,
        picked: Option<PathBuf>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.shortcut_cancel();
        let mut msg = String::new();
        match id {
            720 if self.tab == 61 => {
                self.request_pack();
                return Ok(());
            }
            700..=706 => {
                self.update_command(id);
                return Ok(());
            }
            331 | 340..=352 => return self.shortcut_command(id),
            EFFECT_BIND.. if id < EFFECT_BIND + dsp::NAMES.len() as i32 => {
                return self.shortcut_command(id)
            }
            335 => return self.talk_toggle(),
            _ if share::owns(id) => return self.share_command(id),
            _ if maker::owns(id) => return self.maker_command(id, picked),
            600..=607 if self.tab == 64 => {
                let side = (id - 600) as usize / 4;
                let index = self.device_page[side] * 4 + (id as usize - 600) % 4;
                let (options, current) = self.options(side);
                if index == current {
                    if side == 1 && self.p.clips_follow_default
                        && self.p.monitor.as_ref().is_some_and(|name| !name.is_empty())
                    {
                        self.p.clips_follow_default = false;
                        self.sync();
                        self.save()?;
                    }
                    return Ok(());
                }
                let Some(value) = options.get(index) else {
                    return Ok(());
                };
                if side == 0 {
                    self.p.input = value.clone().unwrap_or_default()
                } else {
                    self.p.clips_follow_default = value.as_deref() == Some("");
                    self.p.monitor = value.clone()
                }
                // A live microphone continues on the new device.
                self.wake = self.live() || self.waiting();
                self.retry = None;
                self.audio = None;
            }
            608..=611 if self.tab == 64 => {
                let side = (id - 608) as usize / 2;
                let last = (self.options(side).0.len() - 1) / 4;
                let page = &mut self.device_page[side];
                *page = if id % 2 == 0 {
                    page.saturating_sub(1)
                } else {
                    (*page + 1).min(last)
                };
            }
            615 if self.tab == 62 => {
                let exe = std::env::current_exe()?;
                startup::set(&exe, !self.startup)?;
                self.startup = startup::enabled(&exe)?;
            }
            616 if self.tab == 64 => self.p.clips_follow_default ^= true,
            614 if self.tab == 62 => self.p.background ^= true,
            612 | 613 if self.tab == 62 => {
                self.p.language = if id == 612 {
                    Language::English
                } else {
                    Language::Indonesian
                };
                self.library.opened = false;
                #[cfg(target_os = "macos")]
                crate::mac::set_menu(self.p.language == Language::Indonesian);
            }
            17 | 622..=627 | 630..=639 if self.tab == 61 => self.board_command(id)?,
            502 | 503 | 504 => {
                if id == 504 {
                    self.p.hear = false;
                } else {
                    if !self.has_cable() {
                        return Err(self
                            .p
                            .language
                            .t(
                                "Your voice is already routed to the output",
                                "Suara Anda sudah terdengar lewat Output",
                            )
                            .into());
                    }
                    if self.p.monitor.is_none() {
                        let usual = audio::default_name(false);
                        let ears = crate::devices::real(&self.outputs, usual.as_deref()).ok_or(
                            self.p
                                .language
                                .t("Headphones not found", "Headphone tidak ditemukan"),
                        )?;
                        self.p.monitor = Some(ears);
                        self.p.hear = true;
                        // The new device needs a fresh engine, so a live microphone restarts.
                        self.wake = self.live() || self.waiting();
                        self.retry = None;
                        self.audio = None;
                        self.devices();
                    } else {
                        self.p.hear = id == 503 || !self.p.hear;
                    }
                }
            }
            60..=67 | 71 => self.show_tab(id),
            332 => self.p.alert ^= true,
            333 => self.p.ambience ^= true,
            334 => self.muted ^= true,
            336 => self.p.overlap ^= true,
            80 => {
                self.alpha = !self.alpha;
                self.effect_page = 0;
            }
            81 => {
                self.only = !self.only;
                self.effect_page = 0;
            }
            82 => self.effect_page = self.effect_page.saturating_sub(1),
            88 => {
                let last = (dsp::NAMES.len() - 2 + self.p.voices.len()) / canvas::CARDS;
                self.effect_page = (self.effect_page + 1).min(last);
            }
            83 => match self.p.custom {
                Some(id) => {
                    let voice = self.p.voices.iter_mut().find(|v| v.id == id);
                    voice.unwrap().star ^= true;
                }
                None => self.p.stars[self.p.mode] ^= true,
            },
            84 => {
                if self.p.adapted.take().is_none() {
                    self.p.tone[self.p.mode] = dsp::defaults(self.p.mode);
                    self.p.mic = 100;
                }
            }
            85 => self.p.enabled ^= true,
            400..=499 if ((id - 400) as usize) < dsp::NAMES.len() => {
                self.p.adapted = None;
                self.p.custom = None;
                self.p.mode = (id - 400) as usize;
                msg = localized!(
                    self.p.language,
                    "Selected effect   •   {}",
                    "Efek dipilih   •   {}",
                    dsp::NAMES[self.p.mode]
                );
            }
            26 => {
                if self.live() {
                    self.audio.as_mut().unwrap().stop_mic();
                    self.retry = None;
                } else if self.retry.take().is_some() {
                    msg = self
                        .p
                        .language
                        .t("Microphone turned off", "Mikrofon dimatikan")
                        .into();
                } else {
                    let name = self.p.input.clone();
                    let real = |n: &str, input| match n {
                        "" => audio::default_name(input).unwrap_or_default(),
                        n => n.to_string(),
                    };
                    if crate::devices::loops(&real(&name, true), &real(&self.route().0, false)) {
                        return Err(self
                            .p
                            .language
                            .t(
                                "VoiceRust cannot use its own microphone. Select another input.",
                                "Input adalah mikrofon VoiceRust sendiri. Pilih mikrofon lain.",
                            )
                            .into());
                    }
                    let source = real(&name, true);
                    let c = self.controls.clone();
                    self.engine()?.start(&name, c)?;
                    if crate::devices::is_virtual(&source) {
                        msg = self
                            .p
                            .language
                            .t(
                                "Virtual microphone selected. Change the input in Settings.",
                                "Input masih mikrofon virtual. Ganti di Pengaturan.",
                            )
                            .into()
                    }
                }
            }
            640 if self.tab == 61 && self.p.add_slot() => {
                self.scroll = self.max_scroll();
            }
            PAD_BASE..=65535 => {
                let Some((i, op)) = pad_action(id) else {
                    return Ok(());
                };
                if i >= self.p.pads.len() {
                    return Ok(());
                }
                if op == BIND {
                    return self.shortcut_command(id);
                }
                if op == CLEAR || picked.is_some() {
                    if let Some(a) = self.audio.as_mut() {
                        a.stop_slot(i);
                    }
                    if picked.is_none() {
                        self.p.pad_volumes[i] = 100;
                    }
                    self.p.pads[i] = picked;
                    self.shortcuts_apply();
                    msg = self
                        .p
                        .language
                        .t("Soundboard updated", "Soundboard diperbarui")
                        .into()
                } else if op == PLAY {
                    if let Some(p) = self.p.pads[i].clone() {
                        self.play_clip(&p, Some(i))?;
                        self.last_clip = Some(i);
                    }
                }
            }
            36 if self.tab == 61 => {
                if let Some(audio) = self.audio.as_ref().filter(|a| a.playing()) {
                    audio.toggle_pause();
                } else if let Some(i) = self.playable_clip() {
                    return self.command(pad_id(i, PLAY), None);
                } else {
                    msg = self
                        .p
                        .language
                        .t(
                            "Choose an empty slot to add a clip.",
                            "Pilih slot kosong untuk menambah klip.",
                        )
                        .into()
                }
            }
            35 => {
                if let Some(a) = self.audio.as_mut() {
                    a.stop()
                }
            }
            132..=147 => return self.library_command(id, picked),
            73 => {
                self.devices();
                msg = self
                    .p
                    .language
                    .t("Device list refreshed", "Daftar perangkat diperbarui")
                    .into()
            }
            _ => return Ok(()),
        }
        self.sync();
        // An empty message clears the previous one.
        self.label(100, &msg);
        self.save()?;
        Ok(())
    }
    /// Stops what depends on a missing device and starts waiting for it.
    unsafe fn lose(&mut self, fault: Fault) {
        let Some(audio) = self.audio.as_mut() else {
            return;
        };
        let route = audio.route();
        match fault {
            Fault::Mic => audio.stop_mic(),
            Fault::Main => self.audio = None,
            Fault::Monitor => audio.drop_monitor(),
        }
        let l = self.p.language;
        let msg = match (fault, &route) {
            (_, None) => l.t(
                "Output disconnected. Check your device.",
                "Koneksi keluaran terputus. Periksa perangkat.",
            ),
            (Fault::Mic, _) => l.t(
                "Microphone disconnected. It turns on again when the device returns.",
                "Mikrofon terputus. Menyala lagi saat perangkat kembali.",
            ),
            (Fault::Main, _) => l.t(
                "Output disconnected. The microphone turns on again when the device returns.",
                "Keluaran terputus. Mikrofon menyala lagi saat perangkat kembali.",
            ),
            (Fault::Monitor, _) => l.t(
                "Headphones disconnected. Your microphone is still on.",
                "Headphone terputus. Mikrofon tetap aktif.",
            ),
        };
        if let Some(route) = route {
            let now = std::time::Instant::now();
            // An earlier loss knows all devices, this one may miss the monitor.
            let route = self.retry.take().map_or(route, |r| r.route);
            self.retry = Some(Retry::new(route, now, self.returned));
        }
        self.sync();
        self.label(100, msg);
    }
    unsafe fn recover(&mut self) {
        let now = std::time::Instant::now();
        let live = self.live();
        let Some(retry) = self.retry.as_mut() else {
            return;
        };
        let list = || (audio::devices(true), audio::devices(false));
        let Some((inputs, outputs)) = retry.poll(now, list) else {
            return;
        };
        let Step::Start { monitor } = retry.route.step(&inputs, &outputs, live) else {
            return;
        };
        let route = retry.route.clone();
        let tries = retry.tries();
        let clip = self.audio.as_ref().filter(|a| a.playing());
        // A clip is not cut off. It may also play on another output meanwhile,
        // which must not receive the voice.
        if clip.is_some_and(|a| live || a.main() != route.main) {
            return;
        }
        let ctrl = self.controls.clone();
        let started = if clip.is_some() {
            self.audio.as_mut().unwrap().start(&route.input, ctrl)
        } else {
            let wish = route.monitor.as_deref().filter(|_| monitor);
            Audio::open(&route.main, wish).and_then(|mut a| {
                self.audio = None;
                a.start(&route.input, ctrl)?;
                self.audio = Some(a);
                Ok(())
            })
        };
        // Some devices are listed before they are ready. The next attempt follows.
        if started.is_err() {
            self.sync();
            return;
        }
        self.returned = Some((now, tries));
        // Settings may have listed the devices while this one was missing.
        self.inputs = inputs;
        self.outputs = outputs;
        self.listed();
        let complete = route.monitor.is_none() || self.audio.as_ref().is_some_and(Audio::monitored);
        if complete {
            self.retry = None;
        } else if let Some(a) = self.audio.as_mut() {
            a.note = None;
        }
        self.sync();
        self.label(
            100,
            if live {
                self.p
                    .language
                    .t("Headphones connected again", "Headphone tersambung lagi")
            } else {
                self.p
                    .language
                    .t("Microphone connected again", "Mikrofon tersambung lagi")
            },
        );
    }
    unsafe fn timer(&mut self) {
        self.update_poll();
        self.poll_pack();
        self.library_poll();
        self.maker_poll();
        self.share_poll();
        self.clips.keep(&self.p.pads);
        let wake = std::mem::take(&mut self.wake);
        // Debug builds can be tested without opening the real microphone.
        #[cfg(debug_assertions)]
        let wake = wake && std::env::var_os("VOICERUST_TEST_QUIET").is_none();
        if wake && !self.live() {
            // Never by itself into loudspeakers, which would howl.
            if self.has_cable() {
                if let Err(e) = self.command(26, None) {
                    let message = e.to_string();
                    let e = self.p.language.message(&message);
                    self.label(
                        100,
                        &localized!(
                            self.p.language,
                            "Microphone unavailable   •   {e}",
                            "Mic belum menyala   •   {e}"
                        ),
                    );
                }
            }
        }
        // The switch waited for the permission dialog.
        #[cfg(target_os = "macos")]
        if crate::mac::mic::granted() && !self.live() {
            if let Err(e) = self.command(26, None) {
                self.label(100, &self.p.language.error(&e.to_string()));
            }
        }
        if let Some(done) = self.naming.as_ref().and_then(|n| n.try_recv().ok()) {
            self.naming = None;
            self.devices();
            let msg = match done {
                Ok(crate::devices::LINE) => self
                    .p
                    .language
                    .t(
                        "Windows playback labels updated.",
                        "Nama keluaran Windows diperbarui.",
                    )
                    .into(),
                Ok(name) => localized!(
                    self.p.language,
                    "Ready. Select {name} in Discord or your game.",
                    "Siap. Pilih mikrofon {name} di Discord atau gim."
                ),
                Err(e) => self.p.language.error(&e.to_string()),
            };
            self.label(100, &msg);
        }
        if let Some(note) = self.audio.as_mut().and_then(|a| a.note.take()) {
            if let Some(reason) = note.strip_prefix("Pemantauan tidak aktif   •   ") {
                let lang = self.p.language;
                self.label(
                    100,
                    &format!(
                        "{}   •   {}",
                        lang.t("Monitoring disabled", "Pemantauan tidak aktif"),
                        lang.message(reason)
                    ),
                );
            } else {
                self.label(100, &note)
            }
        }
        let failed = self.controls.failed.swap(false, Relaxed) && self.live();
        let fault = self.audio.as_mut().and_then(Audio::check);
        // Without an output there is nothing left to keep running.
        if let Some(fault) = fault.filter(|f| *f == Fault::Main || !failed) {
            self.lose(fault);
        } else if failed {
            self.lose(Fault::Mic);
        }
        self.recover();
        if let Some(a) = self.audio.as_mut() {
            let ended = a.sweep();
            let (idle, live) = (!a.playing(), a.live());
            if ended {
                self.sync();
                if idle {
                    self.label(100, "");
                }
            }
            if idle && !live {
                self.audio = None;
            }
        }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    let x = lp as i16 as i32;
    let y = (lp >> 16) as i16 as i32;
    let hit = || {
        APP.with(|a| {
            a.try_borrow()
                .ok()
                .and_then(|b| {
                    b.as_ref().and_then(|s| {
                        s.hits
                            .iter()
                            .rev()
                            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                            .map(|(_, id)| *id)
                    })
                })
                .unwrap_or(0)
        })
    };
    match m {
        WM_CLOSE => {
            let background = APP.with(|a| {
                a.try_borrow()
                    .ok()
                    .is_some_and(|b| b.as_ref().is_some_and(|s| s.p.background))
            });
            if wp != tray::EXIT && background {
                tray::hide(h);
            } else {
                DestroyWindow(h);
            }
            0
        }
        tray::EVENT if wp == 1 => {
            tray::event(h, lp as u32);
            0
        }
        tray::OPEN => {
            tray::open(h);
            0
        }
        _ if tray::taskbar_created(m) => {
            if IsWindowVisible(h) == 0 {
                tray::hide(h)
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut p = zeroed();
            let dc = BeginPaint(h, &mut p);
            APP.with(|a| {
                if let Ok(mut b) = a.try_borrow_mut() {
                    if let Some(s) = b.as_mut() {
                        let r = canvas::meter_rect(s);
                        if s.tab == 60 && !s.updates.visible
                            && p.rcPaint.left >= r.left
                            && p.rcPaint.right <= r.right
                            && p.rcPaint.top >= r.top
                            && p.rcPaint.bottom <= r.bottom
                        {
                            canvas::draw_meter(dc, s);
                        } else {
                            s.paint(dc)
                        }
                    }
                }
            });
            EndPaint(h, &p);
            0
        }
        WM_CTLCOLOREDIT => {
            SetBkColor(wp as _, 0);
            SetTextColor(wp as _, WHITE);
            GetStockObject(BLACK_BRUSH) as _
        }
        WM_RBUTTONDOWN => {
            let effect = hit() - 400;
            if (0..dsp::NAMES.len() as i32).contains(&effect) {
                SendMessageW(h, WM_COMMAND, (EFFECT_BIND + effect) as usize, 0);
            }
            let voice = hit() - maker::PICK;
            if (0..crate::voice::MAX_VOICES as i32).contains(&voice) {
                SendMessageW(h, WM_COMMAND, (maker::BIND_VOICE + voice) as usize, 0);
            }
            if hit() >= maker::KNOB {
                let id = hit();
                APP.with(|a| {
                    if let Some(s) = a.borrow_mut().as_mut() {
                        s.knob_reset(id)
                    }
                });
            }
            0
        }
        WM_LBUTTONDOWN => {
            let id = hit();
            SetFocus(h);
            if id != 17 && !(630..=639).contains(&id) {
                APP.with(|a| {
                    if let Some(s) = a.borrow_mut().as_mut() {
                        s.close_menu()
                    }
                });
            }
            match id {
                87 => {
                    SetFocus(GetDlgItem(h, 15));
                }
                86 => {
                    SetFocus(GetDlgItem(h, 14));
                }
                90 => {
                    ShowWindow(h, SW_MINIMIZE);
                }
                91 => {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                0 => {
                    if y < 34 * GetDpiForSystem() as i32 / 96 {
                        SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as _, 0);
                    }
                }
                110..=117 | PAD_VOLUME.. => {
                    SetCapture(h);
                    APP.with(|a| {
                        if let Some(s) = a.borrow_mut().as_mut() {
                            s.drag = id;
                            if id == 117 {
                                let top = s.thumb_top();
                                let offset = (y as f32 / s.scale).round() as i32 - TRACK_TOP - top;
                                s.grab = if (0..s.thumb()).contains(&offset) {
                                    offset
                                } else {
                                    s.thumb() / 2
                                };
                            }
                            s.adjust(x, y);
                        }
                    });
                }
                _ => {
                    PostMessageW(h, WM_COMMAND, id as usize, 0);
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            APP.with(|a| {
                if let Ok(mut b) = a.try_borrow_mut() {
                    if let Some(s) = b.as_mut().filter(|s| !s.updates.visible) {
                        let delta = (wp >> 16) as i16 as i32;
                        if s.tab == maker::TAB && s.knob_wheel(delta) || s.tab != 61 {
                            return;
                        }
                        if s.board_cursor.is_some() {
                            // Trackpads send many small steps.
                            s.wheel += delta;
                            let rows = s.wheel / 120;
                            s.wheel -= rows * 120;
                            s.move_menu(-rows);
                        } else {
                            s.scroll = (s.scroll - delta * ROW / 240).clamp(0, s.max_scroll());
                        }
                        InvalidateRect(h, null(), 0);
                    }
                }
            });
            0
        }
        WM_MOUSEMOVE => {
            let id = hit();
            if id != 0 {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            }
            APP.with(|a| {
                if let Ok(mut app) = a.try_borrow_mut() {
                    if let Some(s) = app.as_mut() {
                        // Only the editor for voices looks different below the mouse.
                        if s.maker.hover != id && s.drag == 0 {
                            s.maker.hover = id;
                            s.wheel = 0;
                            if s.tab == maker::TAB {
                                InvalidateRect(h, null(), 0);
                            }
                        }
                    }
                }
            });
            if (630..=637).contains(&id) {
                APP.with(|a| {
                    if let Ok(mut app) = a.try_borrow_mut() {
                        if let Some(s) = app.as_mut() {
                            if let Some(cursor) = s.board_cursor {
                                let row = (id - 630) as usize;
                                if row != cursor % settings::PAGE {
                                    s.move_menu(row as i32 - (cursor % settings::PAGE) as i32);
                                }
                            }
                        }
                    }
                });
            }
            if wp & 1 != 0 {
                APP.with(|a| {
                    if let Ok(mut b) = a.try_borrow_mut() {
                        if let Some(s) = b.as_mut() {
                            s.adjust(x, y)
                        }
                    }
                });
            }
            0
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            APP.with(|a| {
                if let Ok(mut b) = a.try_borrow_mut() {
                    if let Some(s) = b.as_mut() {
                        if matches!(std::mem::take(&mut s.drag), 110..=116 | PAD_VOLUME..) {
                            if let Err(e) = s.save() {
                                s.label(100, &e.to_string())
                            }
                        }
                    }
                }
            });
            if m == WM_LBUTTONUP {
                ReleaseCapture();
            }
            0
        }
        WM_HOTKEY => {
            APP.with(|a| {
                if let Ok(mut b) = a.try_borrow_mut() {
                    if let Some(s) = b.as_mut() {
                        s.shortcut_pressed(wp)
                    }
                }
            });
            0
        }
        WM_ACTIVATEAPP if wp == 0 => {
            APP.with(|a| {
                if let Ok(mut b) = a.try_borrow_mut() {
                    if let Some(s) = b.as_mut() {
                        s.close_menu();
                        s.shortcut_cancel()
                    }
                }
            });
            0
        }
        WM_DESTROY => {
            tray::remove(h);
            PostQuitMessage(0);
            0
        }
        WM_TIMER => {
            APP.with(|a| {
                if let Ok(mut b) = a.try_borrow_mut() {
                    if let Some(s) = b.as_mut() {
                        if wp == 3 {
                            let peak = s.controls.peak.swap(0, Relaxed);
                            if s.tab == 60 && !s.updates.visible && s.live() && IsIconic(h) == 0 {
                                let height = ((peak as f32 / 65535.).sqrt() * 76.).round() as u8;
                                if height > 0 || s.peaks != [0; 32] {
                                    s.peaks.rotate_left(1);
                                    s.peaks[31] = height;
                                    let rect = canvas::meter_rect(s);
                                    InvalidateRect(h, &rect, 0);
                                }
                            } else {
                                s.peaks.fill(0);
                            }
                        } else if wp == 2 {
                            s.release_keys()
                        } else if wp == 4 {
                            s.talk_poll()
                        } else {
                            s.timer()
                        }
                    }
                }
            });
            0
        }
        WM_COMMAND => {
            let id = (wp & 65535) as i32;
            if id == 15 {
                if wp >> 16 == EN_CHANGE as usize {
                    APP.with(|a| {
                        if let Ok(mut b) = a.try_borrow_mut() {
                            if let Some(s) = b.as_mut() {
                                s.library_search()
                            }
                        }
                    });
                }
                return 0;
            }
            if id == 14 {
                APP.with(|a| {
                    if let Ok(mut b) = a.try_borrow_mut() {
                        if let Some(s) = b.as_mut() {
                            s.effect_page = 0;
                        }
                    }
                });
                InvalidateRect(h, null(), 0);
                return 0;
            }
            if matches!(id, 16 | maker::FIELD | share::FIELD) {
                return 0;
            }
            let pick = pad_action(id).is_some_and(|(i, op)| {
                APP.with(|a| {
                    a.try_borrow().ok().is_some_and(|b| {
                        b.as_ref().is_some_and(|s| {
                            s.p.pads
                                .get(i)
                                .is_some_and(|slot| op == EDIT || (op == PLAY && slot.is_none()))
                        })
                    })
                })
            });
            let file = if id == maker::IMPORT {
                let Some(f) = maker::open_dialog(h) else { return 0 };
                Some(f)
            } else if id == maker::EXPORT {
                let name = APP.with(|a| a.borrow().as_ref().unwrap().voice_file_name());
                let Some(f) = maker::save_dialog(h, &name) else { return 0 };
                Some(f)
            } else if id == 132 {
                let Some(f) = library::folder_picker(
                    h,
                    APP.with(|a| a.borrow().as_ref().unwrap().p.language),
                ) else {
                    return 0;
                };
                Some(f)
            } else if pick {
                let Some(f) = picker(h) else { return 0 };
                Some(f)
            } else {
                None
            };
            APP.with(|a| {
                if let Ok(mut b) = a.try_borrow_mut() {
                    if let Some(s) = b.as_mut() {
                        if let Err(e) = s.command(id, file) {
                            s.label(100, &s.p.language.error(&e.to_string()));
                        }
                    }
                }
            });
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}
pub unsafe fn run() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
    let scale = (GetDpiForSystem() as f32 / 96.)
        .min((GetSystemMetrics(SM_CXSCREEN) - 24) as f32 / 1040.)
        .min((GetSystemMetrics(SM_CYSCREEN) - 90) as f32 / 650.)
        .max(0.65);
    let name = w("VoiceRust");
    if tray::reopen_existing(&name) {
        return;
    }
    let mut wc: WNDCLASSW = zeroed();
    wc.hInstance = GetModuleHandleW(null());
    wc.lpszClassName = name.as_ptr();
    wc.lpfnWndProc = Some(proc);
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.hbrBackground = CreateSolidBrush(BG);
    RegisterClassW(&wc);
    let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let mut r = RECT {
        left: 0,
        top: 0,
        right: (1040. * scale).round() as i32,
        bottom: (650. * scale).round() as i32,
    };
    AdjustWindowRect(&mut r, style, 0);
    let hw = CreateWindowExW(
        0,
        name.as_ptr(),
        name.as_ptr(),
        style,
        (GetSystemMetrics(SM_CXSCREEN) - r.right) / 2,
        (GetSystemMetrics(SM_CYSCREEN) - r.bottom) / 2,
        r.right - r.left,
        r.bottom - r.top,
        null_mut(),
        null_mut(),
        wc.hInstance,
        null(),
    );
    if hw.is_null() {
        return;
    }
    // Each size has its own drawing, so ask for the exact ones.
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        let side = GetSystemMetrics(metric);
        let icon = LoadImageW(wc.hInstance, 1 as _, IMAGE_ICON, side, side, 0);
        SendMessageW(hw, WM_SETICON, kind as usize, icon as isize);
    }
    let font = |size: f32, weight| {
        CreateFontW(
            (-size * scale) as i32,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w("Segoe UI").as_ptr(),
        )
    };
    let mut a = App {
        hw,
        p: load(),
        font: font(15., 400),
        tab: 60,
        scale,
        ..Default::default()
    };
    a.init();
    APP.with(|b| *b.borrow_mut() = Some(a));
    ShowWindow(hw, SW_SHOW);
    let mut msg = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == WM_KEYDOWN && msg.wParam == 27
            && APP.with(|a| a.borrow().as_ref().is_some_and(|s| s.updates.visible))
        {
            SendMessageW(hw, WM_COMMAND, 701, 0);
            continue;
        }
        if msg.message == WM_KEYDOWN && msg.wParam == 27
            && APP.with(|a| a.borrow().as_ref().is_some_and(|s| s.share.dialog.is_some()))
        {
            SendMessageW(hw, WM_COMMAND, share::CLOSE as usize, 0);
            continue;
        }
        // While a shortcut is being recorded, no key may reach the dialog handling.
        if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN)
            && APP.with(|a| {
                a.try_borrow_mut()
                    .ok()
                    .and_then(|mut b| b.as_mut().map(|s| s.shortcut_key(msg.wParam as u32)))
                    .unwrap_or(false)
            })
        {
            continue;
        }
        if msg.message == WM_KEYDOWN
            && msg.hwnd == hw
            && APP.with(|a| {
                let mut b = a.borrow_mut();
                let Some(s) = b
                    .as_mut()
                    .filter(|s| s.tab == 61 && !s.updates.visible && !s.confirming_delete && s.editing.is_none())
                else {
                    return false;
                };
                if msg.wParam == 115 {
                    PostMessageW(hw, WM_COMMAND, 17, 0);
                    return true;
                }
                let Some(cursor) = s.board_cursor else {
                    return false;
                };
                match msg.wParam {
                    27 | 9 => s.close_menu(),
                    38 => s.move_menu(-1),
                    40 => s.move_menu(1),
                    13 | 32 => {
                        PostMessageW(hw, WM_COMMAND, 630 + cursor % settings::PAGE, 0);
                    }
                    _ => return false,
                }
                true
            })
        {
            continue;
        }
        if msg.message == WM_KEYDOWN
            && msg.hwnd == GetDlgItem(hw, 16)
            && matches!(msg.wParam, 13 | 27)
        {
            SendMessageW(hw, WM_COMMAND, if msg.wParam == 13 { 624 } else { 625 }, 0);
            continue;
        }
        if msg.message == WM_KEYDOWN
            && msg.hwnd == GetDlgItem(hw, maker::FIELD)
            && matches!(msg.wParam, 13 | 27)
        {
            let id = if msg.wParam == 13 { maker::RENAME_OK } else { maker::CANCEL };
            SendMessageW(hw, WM_COMMAND, id as usize, 0);
            continue;
        }
        if IsDialogMessageW(hw, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.with(|b| {
        b.borrow_mut().take();
    });
}
#[test]
fn push_to_talk_is_opt_in_and_keeps_its_key() {
    let key = |vk| Some(crate::hotkey::Key { mods: 0, vk });
    let mut p = normalize(serde_json::from_str(r#"{"revision":2}"#).unwrap());
    assert!(!p.ptt && p.talk_key().is_none());
    p.talk = key(0x74);
    assert_eq!(p.talk_key(), None);
    p.ptt = true;
    let mut p = normalize(serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap());
    assert_eq!(p.talk_key(), key(0x74));
    p.talk = key(0);
    assert_eq!(normalize(p).talk_key(), None);
}
#[test]
fn effect_keys_are_saved_by_position() {
    let key = |vk| Some(crate::hotkey::Key { mods: 0, vk });
    let mut p = normalize(serde_json::from_str(r#"{"revision":2}"#).unwrap());
    assert_eq!(p.effect_keys, vec![None; dsp::NAMES.len()]);
    p.effect_keys[dsp::CLEAN] = key(0x75);
    p.effect_keys[1] = key(0x41);
    let mut saved = serde_json::to_value(&p).unwrap();
    let p = normalize(serde_json::from_value(saved.clone()).unwrap());
    assert_eq!(p.effect_keys[dsp::CLEAN], key(0x75));
    assert_eq!(p.effect_keys[1], None, "typing must never be captured");
    saved["effect_keys"] = serde_json::json!([{ "mods": 0, "vk": 0x76 }]);
    let p = normalize(serde_json::from_value(saved).unwrap());
    assert_eq!((p.effect_keys[0], p.effect_keys.len()), (key(0x76), dsp::NAMES.len()));
}
#[test]
fn a_retired_effect_becomes_natural() {
    let mut p = Pref::default();
    p.mode = dsp::RETIRED;
    p.stars.resize(dsp::NAMES.len(), true);
    p.effect_keys[dsp::RETIRED] = Some(crate::hotkey::Key { mods: 0, vk: 0x75 });
    p.effect_keys[dsp::CLEAN] = Some(crate::hotkey::Key { mods: 0, vk: 0x76 });
    let p = normalize(serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap());
    assert_eq!((p.mode, p.effect_keys[dsp::RETIRED]), (0, None));
    assert!(!p.stars[dsp::RETIRED] && p.stars[dsp::CLEAN]);
    assert_eq!(p.effect_keys[dsp::CLEAN].unwrap().vk, 0x76, "other effects keep their place");
}
#[test]
fn migration_v03() {
    let p=normalize(serde_json::from_str(r#"{"stars":[false,true,false,false,false,false],"tone":[[22,40,60,100],[50,50,50,100],[50,50,50,100],[50,50,50,100],[50,50,50,100],[50,50,50,100]],"mic":20}"#).unwrap());
    assert_eq!(p.mic, 20);
    assert_eq!(p.tone[0][0], 22);
    assert_eq!(p.tone[dsp::DISTORTION], [100, 100, 55, 100]);
    assert!(!p.stars[0]);
    assert_eq!(p.stars.len(), dsp::NAMES.len());
}
#[test]
fn four_slots_grow_without_losing_clips() {
    let p =
        normalize(serde_json::from_str(r#"{"pads":["C:\\a.wav",null,null,"C:\\d.mp3"]}"#).unwrap());
    assert_eq!(p.pads.len(), DEFAULT_SLOTS);
    assert_eq!(p.pads[0], Some("C:\\a.wav".into()));
    assert_eq!(p.pads[3], Some("C:\\d.mp3".into()));
    assert_eq!(p.pads.iter().flatten().count(), 2);
    assert_eq!(p.library, None);
    assert_eq!(p.keys, vec![None; shortcuts::OWNERS]);
    assert!(p.shortcuts);
    assert_eq!((p.monitor, p.monitor_volume, p.hear), (None, 100, false));
    assert!(!p.cable_ready);
}
#[test]
fn quiet_default_is_raised_once() {
    let load = |s| normalize(serde_json::from_str(s).unwrap()).mic;
    assert_eq!(load(r#"{"mic":50}"#), 100);
    assert_eq!(load(r#"{"mic":30}"#), 30);
    assert_eq!(load(r#"{"mic":50,"revision":1}"#), 50);
}
#[test]
fn unsafe_saved_keys_are_dropped() {
    let p = normalize(
        serde_json::from_str(r#"{"keys":[{"mods":0,"vk":65},{"mods":3,"vk":49}]}"#).unwrap(),
    );
    assert_eq!(p.keys[0], None);
    assert_eq!(p.mic, 100);
    assert_eq!(
        p.keys[1].unwrap().name(),
        if MAC { "Ctrl+Option+1" } else { "Ctrl+Alt+1" }
    );
}

#[test]
fn old_stop_binding_survives_system_keybinds() {
    let mut old = Pref::default();
    old.keys.resize(25, None);
    old.keys[24] = Some(crate::hotkey::Key { mods: 0, vk: 0x72 });
    let p = normalize(old);
    assert_eq!(p.keys[shortcuts::STOP].unwrap().name(), "F3");
    let mut owners = shortcuts::SYSTEM.map(|(i, _)| i);
    owners.sort();
    assert!(owners.into_iter().eq(shortcuts::STOP..shortcuts::OWNERS));
}

#[test]
fn scroll_and_settings_hit_targets() {
    let mut app = App {
        tab: 61,
        scale: 1.25,
        ..Default::default()
    };
    app.p.pads = vec![Some("test.wav".into()); 24];
    app.p.normalize_slots();
    let max = app.max_scroll();
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        for offset in [0, 70, max] {
            app.scroll = offset;
            app.paint(dc);
            let visible = |id| app.hits.iter().any(|(r, n)| *n == id && r.top < r.bottom);
            assert!(visible(35) && visible(36) && visible(331));
            assert_eq!(visible(640), offset == max);
            assert!(!app
                .hits
                .iter()
                .any(|(r, id)| *id == 35 && r.top >= app.px(597)));
            assert!(!visible(330));
            assert!(!app
                .hits
                .iter()
                .any(|(r, id)| *id == 71 && r.left >= app.px(846)));
            assert_eq!(visible(pad_id(0, PLAY)), offset != max);
            assert_eq!(visible(pad_id(23, BIND)), offset == max);
            for (r, id) in &app.hits {
                if pad_action(*id).is_some() && r.top < r.bottom {
                    assert!(r.top >= app.px(TRACK_TOP));
                    assert!(r.bottom <= app.px(TRACK_TOP + VIEW));
                }
            }
        }
        app.tab = 63;
        app.paint(dc);
        DeleteDC(dc);
        for id in 340..=352 {
            assert!(app
                .hits
                .iter()
                .any(|(r, n)| *n == id && r.bottom < app.px(606)));
        }
    }
}

#[test]
fn studio_hit_targets_follow_dpi_and_filters() {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        for scale in [0.75, 1.0, 1.25, 2.0] {
            let mut app = App {
                tab: 60,
                scale,
                p: normalize(Pref::default()),
                ..Default::default()
            };
            app.paint(dc);
            let at = |x, y| {
                app.hits
                    .iter()
                    .rev()
                    .find(|(r, _)| {
                        (r.left..r.right).contains(&app.px(x))
                            && (r.top..r.bottom).contains(&app.px(y))
                    })
                    .map(|(_, id)| *id)
            };
            for (x, y, id) in [
                (108, 355, 400),
                (308, 355, 400 + dsp::CLEAN as i32),
                (372, 96, 83),
                (446, 149, 110),
                (732, 149, 111),
                (696, 209, 112),
                (982, 209, 113),
                (790, 623, 114),
                (964, 623, 114),
                (918, 20, 64),
                (620, 280, 86),
                (952, 280, 80),
                (998, 280, 81),
                (870, 90, 84),
                (90, 623, 26),
                (314, 623, 85),
                (510, 623, 502),
            ] {
                assert_eq!(at(x, y), Some(id));
            }
            assert_eq!(
                app.hits
                    .iter()
                    .filter(|(_, id)| (400..500).contains(id))
                    .count(),
                dsp::NAMES.len() - 1
            );
            app.only = true;
            app.paint(dc);
            for (i, fav) in app.p.stars.iter().enumerate() {
                assert_eq!(app.hits.iter().any(|(_, id)| *id == 400 + i as i32), *fav);
            }
        }
        DeleteDC(dc);
    }
}

#[test]
fn clip_gain_combines_with_profile_and_does_not_affect_preview() {
    let mut app = App::default();
    app.p.sound = 60;
    app.p.monitor_volume = 50;
    app.p.pad_volumes[0] = 25;
    assert_eq!(app.levels(Some(0)), (7.5, 100));
    assert_eq!(app.levels(Some(1)), (30., 100));
    assert_eq!(app.levels(None), (30., 100));
    app.outputs
        .push("CABLE Input (VB-Audio Virtual Cable)".into());
    assert_eq!(app.levels(Some(0)), (15., 50));
    assert_eq!(app.levels(None), (60., 50));
}

#[test]
fn background_defaults_on_for_existing_users_and_remembers_opt_out() {
    let mut p: Pref = serde_json::from_str(r#"{"revision":2}"#).unwrap();
    assert!(p.background && Pref::default().background);
    p.background = false;
    assert!(
        !normalize(serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap()).background
    );
}

#[test]
fn general_and_audio_have_separate_settings() {
    let mut app = App {
        scale: 1.5,
        ..Default::default()
    };
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        for tab in [64, 62, 63, 65, 66] {
            app.tab = tab;
            app.paint(dc);
            let present = |id| app.hits.iter().any(|(_, n)| *n == id);
            let mut tabs: Vec<_> = app.hits.iter()
                .filter(|(rect, id)| rect.top > 60 && (62..=64).contains(id))
                .map(|(rect, id)| (rect.left, *id))
                .collect();
            tabs.sort_unstable();
            assert_eq!(tabs.iter().map(|t| t.1).collect::<Vec<_>>(), [64, 62, 63]);
            for id in [612, 613, 614, 615, 700, 65, 66] {
                assert_eq!(present(id), tab == 62);
            }
            for id in [73, 114, 115, 116, 600, 604] {
                assert_eq!(present(id), tab == 64);
            }
            assert_eq!(present(340), tab == 63);
        }
        DeleteDC(dc);
    }
}

#[cfg(windows)]
#[test]
#[ignore = "Plays a local preview at low volume using the installed soundboard"]
fn local_output_preview() {
    let mut app = App { p: load(), outputs: audio::devices(false), ..App::default() };
    assert!(app.has_cable() && app.p.clips_follow_default);
    let default = audio::default_name(false).unwrap();
    assert!(!crate::devices::is_virtual(&default));
    let file = PathBuf::from(std::env::var_os("VOICERUST_PREVIEW_FILE").unwrap());
    println!("Local preview on {default}, monitor {:?}", app.p.monitor);
    app.p.sound = 15;
    app.play_clip(&file, None).unwrap();
    assert!(app.audio.as_ref().unwrap().playing());
    std::thread::sleep(std::time::Duration::from_millis(1300));
}

#[test]
fn clip_output_follows_system_without_rerouting_mic() {
    let mut app = App::default();
    app.outputs = vec!["CABLE Input".into(), "Headphones".into(), "Speakers".into()];
    app.p.monitor = Some("Headphones".into());
    let speaker = Some("Speakers".to_owned());
    assert_eq!(app.clip_output(speaker.clone()), speaker);
    assert_eq!(app.route().1, app.p.monitor);
    assert_eq!(app.clip_output(Some("CABLE Input".into())), app.p.monitor);
    app.p.clips_follow_default = false;
    assert_eq!(app.clip_output(speaker.clone()), app.p.monitor);
    app.p.monitor = None;
    assert_eq!(app.clip_output(speaker.clone()), None);
    app.p.monitor = Some(String::new());
    assert_eq!(app.clip_output(speaker.clone()), speaker);
    app.outputs.remove(0);
    assert_eq!(app.clip_output(speaker), None);
}
