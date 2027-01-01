//! Sharing with other people: voices and soundboards go to a small server, which
//! shows them in the library of everyone. Nothing is sent before the user asks.
use super::*;
use crate::voice::{self, Voice};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::Path,
    sync::mpsc::{channel, Receiver, TryRecvError},
    time::{Duration, Instant},
};
const PURPOSE: &str = "VoiceRust cdn.finty.space /voicerust/share/v1/";
pub(super) const PER: usize = 8;
/// The field for the name that others see.
pub(super) const FIELD: i32 = 19;

pub(super) const SHARE_VOICE: i32 = 1300;
pub(super) const SHARE_BOARD: i32 = 1301;
pub(super) const AGREE: i32 = 1302;
pub(super) const SEND: i32 = 1303;
pub(super) const CLOSE: i32 = 1304;
pub(super) const VIEW_PICK: i32 = 1310;
pub(super) const ITEM: i32 = 1320;
pub(super) const BACK: i32 = 1330;
pub(super) const NEXT: i32 = 1331;
pub(super) const ORDER: i32 = 1332;
pub(super) const GET: i32 = 1333;
pub(super) const TRY: i32 = 1334;
pub(super) const REPORT: i32 = 1335;
pub(super) const REMOVE: i32 = 1336;
pub(super) const RELOAD: i32 = 1337;
pub(super) const TERMS: i32 = 1338;
pub(super) const NO: i32 = 1339;
pub(super) const REASON: i32 = 1340;
pub(super) const REASONS: [(&str, &str); 3] = [
    ("Abusive", "Kasar"),
    ("Copyright", "Hak cipta"),
    ("Broken", "Rusak"),
];
const LAST: i32 = REASON + REASONS.len() as i32 - 1;

// The same limits as the server.
const MAGIC: &[u8] = b"VRBOARD1";
const CLIPS: usize = 24;
const CLIP_BYTES: usize = 6 << 20;
const BOARD_BYTES: usize = 20 << 20;
const SECONDS: usize = 30;
const AUTHOR_LENGTH: usize = 24;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum View {
    #[default]
    Clips,
    Voices,
    Boards,
    Mine,
}
pub(super) const VIEWS: [View; 4] = [View::Clips, View::Voices, View::Boards, View::Mine];
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Item {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub author: String,
    pub details: Vec<String>,
    voice: Option<serde_json::Value>,
    pub size: u64,
    pub uses: u32,
    pub state: String,
    /// What `voice` contains, once it was checked.
    #[serde(skip)]
    pub sound: Option<Voice>,
}
#[derive(Default, Deserialize)]
struct Page {
    #[serde(deserialize_with = "voice::lenient")]
    items: Vec<Item>,
    total: usize,
}
#[derive(Default, PartialEq)]
pub(super) enum Phase {
    #[default]
    Ready,
    Loading,
    Failed,
}
pub(super) enum Dialog {
    Voice(u32),
    Board,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Ask {
    Remove,
    Report,
}
type Job = Box<dyn FnOnce() -> Done + Send>;
enum Done {
    Shared(Result<bool, String>),
    Board(Result<Board, String>),
    Removed(Result<(), String>),
    Reported(Result<(), String>),
}
/// A soundboard that was downloaded and written to disk.
struct Board {
    name: String,
    volume: usize,
    clips: Vec<(PathBuf, usize)>,
}
#[derive(Default)]
pub(super) struct Share {
    pub view: View,
    pub items: Vec<Item>,
    pub total: usize,
    pub page: usize,
    pub chosen: usize,
    /// The most used come first instead of the newest.
    pub top: bool,
    pub phase: Phase,
    pub dialog: Option<Dialog>,
    pub agreed: bool,
    pub ask: Option<Ask>,
    /// A shared voice that is heard before it is added.
    pub trial: Option<Voice>,
    query: String,
    /// Waits for the end of typing.
    due: Option<Instant>,
    list: Option<Receiver<Option<Page>>>,
    job: Option<Receiver<Done>>,
}
impl Share {
    pub fn item(&self) -> Option<&Item> {
        self.items.get(self.chosen)
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn pages(&self) -> usize {
        self.total.div_ceil(PER).max(1)
    }
    fn load(&mut self) {
        self.due = None;
        self.ask = None;
        if self.view == View::Clips {
            return;
        }
        self.phase = Phase::Loading;
        let mut ask = serde_json::json!({
            "query": self.query,
            "page": self.page,
            "order": if self.top { "top" } else { "new" },
            "kind": if self.view == View::Voices { "voice" } else { "board" },
        });
        if self.view == View::Mine {
            // Who never shared anything has no key and needs no answer.
            match key(false) {
                Ok(Some(key)) => ask["key"] = public(&key).into(),
                _ => {
                    self.items.clear();
                    self.total = 0;
                    self.list = None;
                    self.phase = Phase::Ready;
                    return;
                }
            }
        }
        let (tx, rx) = channel();
        // An older answer that is still on its way is dropped with its channel.
        self.list = Some(rx);
        std::thread::spawn(move || {
            let page = request("list", ask.to_string().as_bytes(), 1 << 20, 20)
                .and_then(|b| serde_json::from_slice::<Page>(&b).ok());
            let _ = tx.send(page);
        });
    }
    fn work(&mut self, job: Job) {
        let (tx, rx) = channel();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    }
}
pub(super) fn owns(id: i32) -> bool {
    (SHARE_VOICE..=LAST).contains(&id)
}

// The conversation with the server.
fn base() -> String {
    // Tests and development builds may use a server on this computer.
    #[cfg(any(test, debug_assertions))]
    if let Ok(url) = std::env::var("VOICERUST_TEST_SHARE") {
        return url;
    }
    "https://cdn.finty.space/voicerust/share/v1".into()
}
fn request(action: &str, body: &[u8], limit: u64, seconds: u64) -> Option<Vec<u8>> {
    net::send(&format!("{}/{action}", base()), body, limit, seconds)
}
/// The key that proves who shared something. It belongs to this installation and
/// says nothing about the person.
fn key(create: bool) -> std::io::Result<Option<SigningKey>> {
    key_in(&path().with_file_name("share.key"), create)
}
fn key_in(file: &Path, create: bool) -> std::io::Result<Option<SigningKey>> {
    let damaged = || std::io::Error::other("share.key");
    match std::fs::read_to_string(file) {
        Ok(text) => {
            let mut seed = [0; 32];
            // Never replaced, because it is the only way to remove shared items.
            hex::decode_to_slice(text.trim(), &mut seed).map_err(|_| damaged())?;
            Ok(Some(SigningKey::from_bytes(&seed)))
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        Err(_) if !create => Ok(None),
        Err(_) => {
            let mut seed = [0; 32];
            getrandom::fill(&mut seed).map_err(|_| damaged())?;
            std::fs::create_dir_all(file.parent().unwrap())?;
            let mut out = std::fs::File::create_new(file)?;
            out.write_all(hex::encode(seed).as_bytes())?;
            out.sync_all()?;
            Ok(Some(SigningKey::from_bytes(&seed)))
        }
    }
}
fn public(key: &SigningKey) -> String {
    hex::encode(key.verifying_key().as_bytes())
}
fn signed(key: &SigningKey, action: &str, rest: &[u8]) -> Vec<u8> {
    let text = format!("{PURPOSE}{action} {}", hex::encode(Sha256::digest(rest)));
    let mut body = public(key).into_bytes();
    body.extend(hex::encode(key.sign(text.as_bytes()).to_bytes()).bytes());
    body.extend(rest);
    body
}
/// Sends a signed request. The error is a word from the server.
fn tell(action: &str, rest: &[u8], seconds: u64) -> Result<serde_json::Value, String> {
    let key = key(true).ok().flatten().ok_or("key")?;
    let answer = request(action, &signed(&key, action, rest), 4096, seconds).ok_or("offline")?;
    let answer: serde_json::Value = serde_json::from_slice(&answer).map_err(|_| "offline")?;
    match answer["error"].as_str() {
        Some(e) => Err(e.into()),
        None => Ok(answer),
    }
}
/// Returns whether the item still waits for approval.
fn upload(kind: &str, author: &str, data: &[u8]) -> Result<bool, String> {
    let mut body = serde_json::json!({ "kind": kind, "author": author }).to_string().into_bytes();
    body.push(b'\n');
    body.extend(data);
    tell("upload", &body, 240).map(|a| a["state"] == "waiting")
}

// The file of a soundboard: its description, then all clips in a row.
#[derive(Deserialize, Serialize)]
struct Head {
    name: String,
    volume: usize,
    clips: Vec<Clip>,
}
#[derive(Deserialize, Serialize)]
struct Clip {
    name: String,
    size: usize,
    sha256: String,
    format: String,
    volume: usize,
}
/// One line of readable text, as the server expects.
fn plain(text: &str, most: usize) -> String {
    let hides = |c: char| {
        c.is_control() || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let text: String = text.chars().filter(|c| !hides(*c)).collect();
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ").chars().take(most).collect::<String>().trim().into()
}
/// Cuts off tags, which can hold names, comments and pictures.
fn untagged(mut data: &[u8]) -> &[u8] {
    while data.len() > 10 && data.starts_with(b"ID3") {
        let size = data[6..10].iter().fold(0, |n, b| n << 7 | (*b as usize & 0x7f));
        let foot = if data[5] & 0x10 != 0 { 10 } else { 0 };
        data = data.get(10 + size + foot..).unwrap_or(&[]);
    }
    let start = data.iter().position(|b| *b != 0).unwrap_or(0);
    data = &data[start..];
    if data.len() > 128 && data[data.len() - 128..].starts_with(b"TAG") {
        data = &data[..data.len() - 128];
    }
    if data.len() > 32 && data[data.len() - 32..].starts_with(b"APETAGEX") {
        let foot = &data[data.len() - 32..];
        let size = u32::from_le_bytes(foot[12..16].try_into().unwrap()) as usize;
        let head = if foot[23] & 0x80 != 0 { 32 } else { 0 };
        data = &data[..data.len().saturating_sub(size.saturating_add(head))];
    }
    data
}
/// A clip without anything but its sound.
fn clean(file: &Path) -> Option<(Vec<u8>, &'static str)> {
    if std::fs::metadata(file).ok()?.len() > 64 << 20 {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    let mp3 = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3"));
    // Also shows that the clip can be played and is short enough.
    let wav = popular::render(bytes.clone(), SECONDS)?;
    if mp3 {
        let small = untagged(&bytes);
        let frame = small.len() > 4 && small[0] == 0xff && small[1] & 0xe0 == 0xe0;
        if frame && small.len() <= CLIP_BYTES && popular::render(small.to_vec(), SECONDS).is_some() {
            return Some((small.to_vec(), "mp3"));
        }
    }
    (wav.len() <= CLIP_BYTES).then_some((wav, "wav"))
}
/// The error names the clip that cannot be shared, or is a word like the others.
fn pack(name: &str, volume: usize, clips: &[(PathBuf, usize)]) -> Result<Vec<u8>, String> {
    if clips.is_empty() {
        return Err("empty".into());
    }
    if clips.len() > CLIPS {
        return Err("many".into());
    }
    let mut head = Head {
        name: plain(name, 31),
        volume,
        clips: vec![],
    };
    let mut all = vec![];
    for (n, (file, volume)) in clips.iter().enumerate() {
        let title = plain(&file.file_stem().unwrap_or_default().to_string_lossy(), 64);
        let title = if title.is_empty() { format!("Clip {}", n + 1) } else { title };
        let (data, format) = clean(file).ok_or_else(|| format!("clip:{title}"))?;
        head.clips.push(Clip {
            name: title,
            size: data.len(),
            sha256: hex::encode(Sha256::digest(&data)),
            format: format.into(),
            volume: *volume,
        });
        all.extend(data);
        if all.len() > BOARD_BYTES - (64 << 10) {
            return Err("large".into());
        }
    }
    let head = serde_json::to_vec(&head).map_err(|e| e.to_string())?;
    let mut out = MAGIC.to_vec();
    out.extend((head.len() as u32).to_le_bytes());
    out.extend(head);
    out.extend(all);
    Ok(out)
}
fn unpack(data: &[u8]) -> Option<(Head, Vec<&[u8]>)> {
    let rest = data.strip_prefix(MAGIC)?;
    let size = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
    let mut head: Head = serde_json::from_slice(rest.get(4..4usize.checked_add(size)?)?).ok()?;
    let mut rest = &rest[4 + size..];
    if head.clips.is_empty() || head.clips.len() > CLIPS {
        return None;
    }
    let mut parts = vec![];
    for clip in &head.clips {
        let part = rest.get(..clip.size)?;
        if hex::encode(Sha256::digest(part)) != clip.sha256 {
            return None;
        }
        parts.push(part);
        rest = &rest[clip.size..];
    }
    head.name = plain(&head.name, 28);
    (rest.is_empty() && !head.name.is_empty()).then_some((head, parts))
}
/// A file name that is safe on both systems, made from a name by a stranger.
fn file_name(name: &str, n: usize, used: &[PathBuf]) -> String {
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_()!,'&+".contains(c) { c } else { '_' })
        .take(60)
        .collect();
    let mut safe = safe.trim().to_string();
    let upper = safe.to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL", "COM", "LPT"].iter().any(|d| {
        upper.strip_prefix(d).is_some_and(|r| r.chars().count() <= 1)
    });
    let taken = |s: &str| {
        used.iter().any(|p| p.file_stem().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(s)))
    };
    if safe.is_empty() || device || taken(&safe) {
        safe = format!("{safe} ({})", n + 1).trim().into();
    }
    format!("{safe}.wav")
}
/// Writes the clips of a shared soundboard. Every clip is decoded and written again,
/// so only sound of a bearable level reaches the disk.
fn store(data: &[u8], dir: &Path) -> Option<Board> {
    let (head, parts) = unpack(data)?;
    let waves: Option<Vec<_>> =
        parts.into_iter().map(|p| popular::render(p.to_vec(), SECONDS)).collect();
    std::fs::create_dir_all(dir).ok()?;
    let mut files: Vec<PathBuf> = vec![];
    for (n, (clip, wav)) in head.clips.iter().zip(waves?).enumerate() {
        let file = dir.join(file_name(&plain(&clip.name, 64), n, &files));
        std::fs::write(&file, wav).ok()?;
        files.push(file);
    }
    let volumes = head.clips.iter().map(|c| c.volume.min(100));
    Some(Board {
        name: head.name,
        volume: head.volume.min(60),
        clips: files.into_iter().zip(volumes).collect(),
    })
}
fn download(id: &str) -> Result<Board, String> {
    let data = request("fetch", id.as_bytes(), BOARD_BYTES as u64, 240).ok_or("offline")?;
    let dir = path().parent().unwrap().join("Clips").join("Shared").join(id);
    store(&data, &dir).ok_or_else(|| "damaged".into())
}

impl App {
    /// The name of what the dialog is about.
    pub(super) fn share_name(&self) -> &str {
        match self.share.dialog {
            Some(Dialog::Voice(id)) => self.p.voice(Some(id)).map_or("", |v| &v.name),
            _ => self.p.board_title(),
        }
    }
    pub(super) fn share_error(&self, code: &str) -> String {
        let l = self.p.language;
        if let Some(name) = code.strip_prefix("clip:") {
            return localized!(
                l,
                "{name} cannot be shared. Clips need to be playable and up to 30 seconds long.",
                "{name} tidak bisa dibagikan. Klip harus bisa diputar dan maksimal 30 detik."
            );
        }
        let (en, id) = match code {
            "exists" => ("Someone already shared exactly this", "Isi yang sama persis sudah dibagikan"),
            "limit" => (
                "You can share 10 items a day and 50 in total",
                "Batasnya 10 kiriman per hari dan 50 kiriman total",
            ),
            "full" => ("The library is busy. Try again tomorrow.", "Pustaka sedang penuh. Coba lagi besok."),
            "banned" => ("This installation can no longer share", "Aplikasi ini tidak bisa berbagi lagi"),
            "gone" => ("This item is no longer available", "Kiriman ini sudah tidak tersedia"),
            "format" => ("The server did not accept this name or file", "Server menolak nama atau berkas ini"),
            "damaged" => ("The download is damaged", "Unduhan rusak"),
            "empty" => ("Add a clip to this profile first", "Tambah klip ke profil ini dahulu"),
            "many" => ("A shared profile can have 24 clips", "Profil yang dibagikan maksimal berisi 24 klip"),
            "large" => ("The clips are larger than 20 MB together", "Ukuran semua klip lebih dari 20 MB"),
            "key" => ("share.key cannot be read", "share.key tidak bisa dibaca"),
            _ => ("Sharing server unavailable. Check your connection.", "Server berbagi tidak tersedia. Periksa koneksi."),
        };
        l.t(en, id).into()
    }
    pub(super) fn share_settle(&mut self) {
        self.share.ask = None;
        self.share.trial = None;
    }
    unsafe fn share_close(&mut self) {
        self.share.dialog = None;
        self.share.agreed = false;
        ShowWindow(self.item(FIELD), SW_HIDE);
    }
    unsafe fn share_dialog(&mut self, dialog: Dialog) {
        self.share.dialog = Some(dialog);
        self.share.agreed = false;
        let field = self.item(FIELD);
        SetWindowTextW(field, w(&self.p.author).as_ptr());
        ShowWindow(field, SW_SHOW);
        if self.p.author.is_empty() {
            SetFocus(field);
        }
    }
    unsafe fn share_send(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let l = self.p.language;
        let mut buf = [0u16; 64];
        let n = GetWindowTextW(self.item(FIELD), buf.as_mut_ptr(), 64);
        let author = plain(&String::from_utf16_lossy(&buf[..n as usize]), AUTHOR_LENGTH);
        if author.is_empty() {
            SetFocus(self.item(FIELD));
            return Err(l.t("Enter a name that others will see", "Masukkan nama yang dilihat orang lain").into());
        }
        self.p.author = author.clone();
        let job: Job = match self.share.dialog {
            Some(Dialog::Voice(id)) => {
                let Some(mut voice) = self.p.voice(Some(id)).cloned() else {
                    return Ok(());
                };
                (voice.id, voice.key, voice.star) = (0, None, false);
                voice.name = plain(&voice.name, voice::NAME_LENGTH);
                let data = serde_json::to_vec(&voice)?;
                Box::new(move || Done::Shared(upload("voice", &author, &data)))
            }
            Some(Dialog::Board) => {
                let name = self.p.board_title().to_owned();
                let volume = self.p.sound;
                let pads = self.p.pads.iter().zip(&self.p.pad_volumes);
                let clips: Vec<_> =
                    pads.filter_map(|(p, v)| Some((p.clone()?, *v))).collect();
                Box::new(move || {
                    Done::Shared(pack(&name, volume, &clips).and_then(|d| upload("board", &author, &d)))
                })
            }
            None => return Ok(()),
        };
        self.share.work(job);
        self.save()?;
        Ok(())
    }
    pub(super) unsafe fn share_command(&mut self, id: i32) -> Result<(), Box<dyn std::error::Error>> {
        let l = self.p.language;
        let mut msg = String::new();
        match id {
            SHARE_VOICE if self.tab == maker::TAB => {
                if let Some(v) = self.opened() {
                    let id = v.id;
                    self.share_dialog(Dialog::Voice(id));
                }
            }
            SHARE_BOARD if self.tab == 61 && self.editing.is_none() && !self.confirming_delete => {
                if self.p.popular_boards.contains(&Some(self.p.board_index)) {
                    return Err(l
                        .t("Everyone can already get this profile", "Semua orang sudah bisa mengunduh profil ini")
                        .into());
                }
                if self.p.pads.iter().all(Option::is_none) {
                    return Err(self.share_error("empty").into());
                }
                self.share_dialog(Dialog::Board);
            }
            CLOSE => self.share_close(),
            AGREE => self.share.agreed ^= true,
            TERMS => {
                self.share_close();
                self.show_tab(66);
            }
            SEND if self.share.dialog.is_some() && self.share.agreed && !self.share.busy() => {
                self.share_send()?;
            }
            _ if self.tab != 71 || self.share.dialog.is_some() => return Ok(()),
            VIEW_PICK.. if id < VIEW_PICK + VIEWS.len() as i32 => {
                let view = VIEWS[(id - VIEW_PICK) as usize];
                if view != self.share.view {
                    self.share_settle();
                    self.share.view = view;
                    self.share.items.clear();
                    self.share.total = 0;
                    self.share.page = 0;
                    self.share.chosen = 0;
                    self.share.query.clear();
                    // Also tells the field's owner, which then shows all clips again.
                    SetWindowTextW(self.item(15), w("").as_ptr());
                    self.library_search();
                    self.share.load();
                }
            }
            RELOAD => self.share.load(),
            ORDER => {
                self.share.top ^= true;
                self.share.page = 0;
                self.share.load();
            }
            BACK | NEXT => {
                let last = self.share.pages() - 1;
                self.share.page = if id == NEXT {
                    (self.share.page + 1).min(last)
                } else {
                    self.share.page.saturating_sub(1)
                };
                self.share_settle();
                self.share.load();
            }
            ITEM.. if id < ITEM + PER as i32 => {
                self.share_settle();
                self.share.chosen = (id - ITEM) as usize;
            }
            NO => self.share.ask = None,
            _ if self.share.busy() => return Ok(()),
            _ => {
                let Some(item) = self.share.item().cloned() else {
                    return Ok(());
                };
                match id {
                    TRY => {
                        let on = self.share.trial.is_some();
                        self.share.trial = item.sound.filter(|_| !on).map(|mut v| {
                            // No stored voice can have this id.
                            v.id = u32::MAX;
                            v
                        });
                        if self.share.trial.is_some() {
                            msg = if self.live() {
                                l.t(
                                    "You are trying this voice. Others hear it too.",
                                    "Anda sedang mencoba suara ini. Orang lain juga mendengarnya.",
                                )
                            } else {
                                l.t(
                                    "Turn on Mic Input and Mic Monitor to hear it",
                                    "Nyalakan Mikrofon dan Monitor mic untuk mendengarnya",
                                )
                            }
                            .into();
                        }
                    }
                    GET => {
                        self.share.trial = None;
                        if let Some(voice) = item.sound {
                            msg = self.keep_voice(voice)?;
                            // Only counts how often it was added.
                            std::thread::spawn(move || {
                                request("fetch", item.id.as_bytes(), voice::FILE_LIMIT, 20)
                            });
                        } else if item.kind == "board" && item.id.bytes().all(|b| b.is_ascii_hexdigit()) {
                            msg = localized!(l, "Downloading {}…", "Mengunduh {}…", item.name);
                            self.share.work(Box::new(move || Done::Board(download(&item.id))));
                        }
                    }
                    REPORT => self.share.ask = Some(Ask::Report),
                    REMOVE if self.share.ask != Some(Ask::Remove) => self.share.ask = Some(Ask::Remove),
                    REMOVE => {
                        self.share.ask = None;
                        self.share.work(Box::new(move || {
                            Done::Removed(tell("remove", item.id.as_bytes(), 30).map(drop))
                        }));
                    }
                    REASON.. if self.share.ask == Some(Ask::Report) => {
                        self.share.ask = None;
                        let text = format!("{}\n{}", item.id, REASONS[(id - REASON) as usize].0);
                        self.share.work(Box::new(move || {
                            Done::Reported(tell("report", text.as_bytes(), 30).map(drop))
                        }));
                    }
                    _ => return Ok(()),
                }
            }
        }
        self.sync();
        self.label(100, &msg);
        self.save()?;
        Ok(())
    }
    /// The search field belongs to the view that is open.
    pub(super) unsafe fn share_search(&mut self) {
        let mut buf = [0u16; 100];
        let n = GetWindowTextW(self.item(15), buf.as_mut_ptr(), 100);
        let query = String::from_utf16_lossy(&buf[..n as usize]);
        if query != self.share.query {
            self.share.query = query;
            self.share.due = Some(Instant::now() + Duration::from_millis(350));
        }
    }
    pub(super) unsafe fn share_poll(&mut self) {
        if self.share.due.is_some_and(|t| Instant::now() >= t) {
            self.share.page = 0;
            self.share.load();
            InvalidateRect(self.hw, null(), 0);
        }
        match self.share.list.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(answer) => {
                self.share.list = None;
                self.share_listed(answer.ok().flatten());
                InvalidateRect(self.hw, null(), 0);
            }
        }
        let done = match self.share.job.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(done) => done.ok(),
        };
        self.share.job = None;
        let msg = match done {
            None => self.share_error(""),
            Some(done) => self.share_done(done),
        };
        self.sync();
        self.label(100, &msg);
        if let Err(e) = self.save() {
            self.label(100, &self.p.language.error(&e.to_string()));
        }
    }
    fn share_listed(&mut self, page: Option<Page>) {
        let s = &mut self.share;
        let Some(page) = page else {
            s.items.clear();
            s.total = 0;
            s.phase = Phase::Failed;
            return;
        };
        s.items = page.items;
        s.items.truncate(PER);
        for item in &mut s.items {
            item.name = plain(&item.name, 64);
            item.author = plain(&item.author, AUTHOR_LENGTH);
            item.details.truncate(CLIPS);
            for d in &mut item.details {
                *d = plain(d, 64);
            }
            if item.kind == "voice" {
                let raw = item.voice.take().map(|v| v.to_string()).unwrap_or_default();
                item.sound = Voice::read(raw.as_bytes(), dsp::NAMES.len());
            }
        }
        s.total = page.total;
        s.chosen = s.chosen.min(s.items.len().saturating_sub(1));
        s.phase = Phase::Ready;
    }
    unsafe fn share_done(&mut self, done: Done) -> String {
        let l = self.p.language;
        let fail = |a: &Self, e: String| l.error(&a.share_error(&e));
        match done {
            Done::Shared(Ok(waiting)) => {
                self.share_close();
                if waiting {
                    l.t(
                        "Sent. It appears for everyone after a review. See Library → My shares.",
                        "Terkirim. Kiriman tampil untuk semua orang setelah ditinjau. Lihat Pustaka → Kiriman saya.",
                    )
                } else {
                    l.t(
                        "Shared with everyone. See Library → My shares.",
                        "Sudah dibagikan ke semua orang. Lihat Pustaka → Kiriman saya.",
                    )
                }
                .into()
            }
            Done::Board(Ok(board)) => {
                let name = self.p.add_board(&board.name, board.volume, board.clips);
                localized!(
                    l,
                    "Added to Soundboard   •   {name}",
                    "Ditambahkan ke Soundboard   •   {name}"
                )
            }
            Done::Removed(Ok(())) => {
                self.share.load();
                l.t("No longer shared", "Tidak lagi dibagikan").into()
            }
            Done::Reported(Ok(())) => l
                .t("Thank you. The report was sent.", "Terima kasih. Laporan sudah dikirim.")
                .into(),
            Done::Shared(Err(e)) | Done::Board(Err(e)) | Done::Removed(Err(e)) | Done::Reported(Err(e)) => {
                fail(self, e)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn wave(seconds: f32, hz: f32) -> Vec<u8> {
        let n = (seconds * 16000.) as usize;
        let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data".to_vec();
        b.extend((n as u32 * 2).to_le_bytes());
        for i in 0..n {
            let v = (i as f32 * hz * std::f32::consts::TAU / 16000.).sin() * 9000.;
            b.extend((v as i16).to_le_bytes());
        }
        let size = b.len() as u32 - 8;
        b[4..8].copy_from_slice(&size.to_le_bytes());
        b
    }
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("voicerust-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[test]
    fn soundboards_survive_the_trip() {
        let dir = folder("share");
        let clips: Vec<_> = ["Halo dunia", "CON"]
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let file = dir.join(format!("x {n}.wav"));
                std::fs::write(&file, wave(0.5, 300. + 200. * i as f32)).unwrap();
                (file, 40 + i)
            })
            .collect();
        let data = pack("Lucu \u{202e}sekali", 90, &clips).unwrap();
        let secret = dir.to_string_lossy();
        assert!(!String::from_utf8_lossy(&data).contains(&*secret), "folders are private");
        let board = store(&data, &dir.join("new")).unwrap();
        assert_eq!((board.name.as_str(), board.volume), ("Lucu sekali", 60));
        assert_eq!(board.clips.iter().map(|c| c.1).collect::<Vec<_>>(), [40, 41]);
        assert!(board.clips[0].0.ends_with("x Halo dunia.wav"));
        assert!(board.clips.iter().all(|c| popular::render(std::fs::read(&c.0).unwrap(), 30).is_some()));
        // Every damaged file is refused before anything is written.
        for cut in [0, 7, 11, 40, data.len() - 1] {
            assert!(store(&data[..cut], &dir.join("bad")).is_none(), "{cut}");
        }
        let mut odd = data.clone();
        *odd.last_mut().unwrap() ^= 1;
        assert!(store(&odd, &dir.join("bad")).is_none());
        assert!(!dir.join("bad").exists());
        let long = dir.join("long.wav");
        std::fs::write(&long, wave(31., 300.)).unwrap();
        assert_eq!(pack("A", 50, &[(long, 100)]).unwrap_err(), "clip:long");
        assert_eq!(pack("A", 50, &[]).unwrap_err(), "empty");
        assert_eq!(pack("A", 50, &vec![clips[0].clone(); 25]).unwrap_err(), "many");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn file_names_cannot_leave_their_folder() {
        let used = [PathBuf::from("a/Halo.wav")];
        let name = |s: &str| file_name(s, 2, &used);
        assert_eq!(name("../../evil"), "______evil.wav");
        assert_eq!(name("C:\\x|y"), "C__x_y.wav");
        for s in ["", "nul", "COM1", "halo"] {
            assert!(name(s).ends_with("(3).wav"), "{s}: {}", name(s));
        }
        assert_eq!(name("Konser"), "Konser.wav");
    }
    #[test]
    fn tags_are_removed() {
        let sound = [0xffu8, 0xfb, 0x90, 0x44].repeat(60);
        let mut file = b"ID3\x04\0\0\0\0\x01\x05".to_vec();
        file.extend([b'x'; 133]);
        file.extend([0; 20]);
        file.extend(&sound);
        let mut ape = b"APETAGEX".to_vec();
        ape.extend(2000u32.to_le_bytes());
        ape.extend(42u32.to_le_bytes());
        ape.extend([0; 16]);
        file.extend([b'n'; 10]);
        file.extend(ape);
        let mut old = b"TAGSecret".to_vec();
        old.resize(128, 0);
        file.extend(old);
        assert_eq!(untagged(&file), sound);
        assert_eq!(untagged(&sound), sound);
        assert!(untagged(b"ID3\x04\0\0\x7f\x7f\x7f\x7fabc").is_empty());
    }
    #[test]
    fn the_key_is_made_once_and_never_replaced() {
        let dir = folder("key");
        let file = dir.join("new/share.key");
        assert!(key_in(&file, false).unwrap().is_none() && !file.exists());
        let first = key_in(&file, true).unwrap().unwrap();
        assert_eq!(key_in(&file, true).unwrap().unwrap().to_bytes(), first.to_bytes());
        assert_ne!(first.to_bytes(), [0; 32]);
        std::fs::write(&file, "damaged").unwrap();
        assert!(key_in(&file, true).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "damaged");
        std::fs::remove_dir_all(dir).unwrap();
    }
    fn page(items: &str) -> Page {
        serde_json::from_str(&format!(r#"{{"items":[{items}],"total":9}}"#)).unwrap()
    }
    #[test]
    fn answers_of_the_server_are_checked() {
        let mut a = App::default();
        a.share_listed(Some(page(
            r#"{"id":"a1","kind":"voice","name":"A\u202eB","author":"S","voice":{"name":"A","simple":{"macros":[999,0,0,0,0,0,0,0,0,0]}}},
            {"id":"a2","kind":"voice","name":"C","voice":{"odd":1}},7,
            {"id":"a3","kind":"board","name":"D","details":["x"],"uses":4}"#,
        )));
        let s = &a.share;
        assert_eq!((s.items.len(), s.pages(), s.items[0].name.as_str()), (3, 2, "AB"));
        assert_eq!(s.items[0].sound.as_ref().unwrap().simple.macros[0], 100);
        assert!(s.items[1].sound.is_none() && s.items[2].details == ["x"]);
        a.share_listed(None);
        assert!(a.share.items.is_empty() && a.share.phase == Phase::Failed);
    }
    #[test]
    fn library_and_dialog_offer_their_buttons() {
        let mut a = App {
            tab: 71,
            scale: 1.25,
            p: normalize(Pref::default()),
            ..Default::default()
        };
        unsafe fn ids(a: &mut App) -> Vec<i32> {
            let dc = CreateCompatibleDC(null_mut());
            a.paint(dc);
            DeleteDC(dc);
            for (r, id) in a.hits.iter().filter(|h| owns(h.1)) {
                assert!(r.left >= 0 && r.right <= a.px(1040) && r.bottom <= a.px(576), "{id}");
            }
            a.hits.iter().map(|h| h.1).collect()
        }
        unsafe {
            let own = ids(&mut a);
            assert!(own.contains(&132) && own.contains(&(VIEW_PICK + 1)) && !own.contains(&ORDER));
            a.share.view = View::Voices;
            a.share_listed(Some(page(
                r#"{"id":"a1","kind":"voice","name":"A","author":"S","voice":{"name":"A","simple":{}}},
                {"id":"a3","kind":"board","name":"D","details":["x","y"]}"#,
            )));
            let all = ids(&mut a);
            assert!([GET, TRY, REPORT, NEXT, ORDER, RELOAD, ITEM, ITEM + 1].iter().all(|i| all.contains(i)));
            assert!(!all.contains(&132) && !all.contains(&BACK) && !all.contains(&REMOVE));
            a.share.ask = Some(Ask::Report);
            let ask = ids(&mut a);
            assert!(ask.contains(&REASON) && ask.contains(&NO) && !ask.contains(&GET));
            a.share.ask = None;
            a.share.view = View::Mine;
            a.share.chosen = 1;
            let mine = ids(&mut a);
            assert!(mine.contains(&REMOVE) && !mine.contains(&REPORT) && !mine.contains(&TRY));
            a.share.dialog = Some(Dialog::Board);
            let dialog = ids(&mut a);
            assert!(dialog.contains(&AGREE) && dialog.contains(&CLOSE) && !dialog.contains(&SEND));
            assert!(!dialog.contains(&60) && !dialog.contains(&ITEM));
            a.share.agreed = true;
            assert!(ids(&mut a).contains(&SEND));
        }
    }
    #[test]
    fn shared_profiles_get_free_names() {
        let mut p = normalize(Pref::default());
        let clips = || vec![(PathBuf::from("a.wav"), 30)];
        assert_eq!(p.add_board("Lucu", 50, clips()), "Lucu");
        assert_eq!(p.add_board("lucu", 50, clips()), "lucu 2");
        assert_eq!(p.add_board("Default", 50, clips()), "Default 2");
        p.switch_board(1);
        assert_eq!((p.board_title(), p.sound, p.pad_volumes[0]), ("Lucu", 50, 30));
        assert!(p.pads.len() == DEFAULT_SLOTS && p.keys[0].is_none());
    }
    /// Needs `go run .` in deploy/share, see its README. Uses its own key.
    #[test]
    #[ignore = "Requires a local sharing server in VOICERUST_TEST_SHARE"]
    fn live_share() {
        assert!(base().starts_with("http://127.0.0.1:"));
        let dir = folder("live");
        let key = key_in(&dir.join("share.key"), true).unwrap().unwrap();
        let tell = |action: &str, rest: &[u8]| -> serde_json::Value {
            let answer = request(action, &signed(&key, action, rest), 4096, 30).expect(action);
            serde_json::from_slice(&answer).unwrap()
        };
        let list = |ask: serde_json::Value| -> Page {
            serde_json::from_slice(&request("list", ask.to_string().as_bytes(), 1 << 20, 20).unwrap()).unwrap()
        };
        let mark = hex::encode(&key.verifying_key().as_bytes()[..6]);
        let mut voice = Voice::new(format!("V {mark}"), 0);
        voice.simple.macros = voice::PRESETS[3].2;
        voice.go_advanced();
        let mut body = br#"{"kind":"voice","author":"Uji"}"#.to_vec();
        body.push(b'\n');
        body.extend(serde_json::to_vec(&voice).unwrap());
        assert_eq!(tell("upload", &body)["state"], "live");
        assert_eq!(tell("upload", &body)["error"], "exists");
        let mut a = App::default();
        a.share_listed(Some(list(serde_json::json!({ "kind": "voice", "query": mark }))));
        assert_eq!(a.share.items.len(), 1);
        assert_eq!(a.share.items[0].sound.as_ref().unwrap().chain, voice.chain);
        let clips: Vec<_> = (0..3)
            .map(|i| {
                let file = dir.join(format!("Klip {i}.wav"));
                std::fs::write(&file, wave(1., 300. + 97. * i as f32 + key.to_bytes()[0] as f32)).unwrap();
                (file, 80)
            })
            .collect();
        let mut body = br#"{"kind":"board","author":"Uji"}"#.to_vec();
        body.push(b'\n');
        body.extend(pack(&format!("B {mark}"), 50, &clips).unwrap());
        let id = tell("upload", &body)["id"].as_str().unwrap().to_owned();
        let data = request("fetch", id.as_bytes(), BOARD_BYTES as u64, 30).unwrap();
        let board = store(&data, &dir.join("got")).unwrap();
        assert_eq!(board.clips.len(), 3);
        let mine = list(serde_json::json!({ "key": public(&key) }));
        assert_eq!(mine.total, 2);
        for item in mine.items {
            assert_eq!(tell("remove", item.id.as_bytes())["ok"], true);
        }
        assert_eq!(list(serde_json::json!({ "key": public(&key) })).total, 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
