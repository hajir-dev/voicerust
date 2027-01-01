//! Curated non-music clips from third parties. Only the catalog ships.
use super::*;
use rodio::Source;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
    sync::{atomic::AtomicUsize, mpsc},
};

pub(super) const CATEGORIES: usize = 10;
pub(super) const PER_CATEGORY: usize = 10;
const PEAK: i32 = 8100;

pub(super) struct Download {
    rx: mpsc::Receiver<Result<Vec<PathBuf>, String>>,
    count: Arc<AtomicUsize>,
}
impl Download {
    pub fn progress(&self) -> usize {
        self.count.load(Relaxed)
    }
}

#[derive(Deserialize)]
struct Sound {
    category: String,
    #[cfg(test)]
    slug: String,
    name: String,
    sha256: String,
}
fn catalog() -> Vec<Sound> {
    serde_json::from_str(include_str!("../../assets/clips.json")).expect("bundled catalog")
}
pub(super) fn folder() -> PathBuf {
    pack_folder(path().parent().unwrap_or(Path::new("")))
}
// Earlier versions used another parent folder. Saved profiles still point there,
// so keep using an existing pack instead of moving or downloading it again.
fn pack_folder(base: &Path) -> PathBuf {
    let new = base.join("Clips").join("Popular 100");
    if new.is_dir() {
        return new;
    }
    fs::read_dir(base)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("Popular 100"))
        .find(|p| p.is_dir())
        .unwrap_or(new)
}
impl Sound {
    fn dest(&self, dir: &Path) -> PathBuf {
        dir.join(&self.category).join(format!("{}.wav", self.name))
    }
    fn render(&self, bytes: Vec<u8>) -> Option<Vec<u8>> {
        if format!("{:x}", Sha256::digest(&bytes)) != self.sha256 {
            return None;
        }
        render(bytes, 15)
    }
}
/// Decodes a clip and writes it again as WAV, without silence around it and at a level
/// that is never painful. None when it cannot be played or is longer than `seconds`.
pub(super) fn render(bytes: Vec<u8>, seconds: usize) -> Option<Vec<u8>> {
    let decoder = rodio::Decoder::new(Cursor::new(bytes)).ok()?;
    let channels = decoder.channels();
    let rate = decoder.sample_rate();
    if !(1..=2).contains(&channels) || !(8000..=96000).contains(&rate) {
        return None;
    }
    let second = rate as usize * channels as usize;
    let samples: Vec<i16> = decoder.take(second * seconds + 1).collect();
    if samples.is_empty() || samples.len() > second * seconds {
        return None;
    }
    // Trim silence on whole frames with a little room for the attack and decay.
    let frame = channels as usize;
    let gate = (samples.iter().map(|s| s.unsigned_abs()).max()? / 100).max(1);
    let first = samples.iter().position(|s| s.unsigned_abs() >= gate)? / frame;
    let end = samples.iter().rposition(|s| s.unsigned_abs() >= gate)? / frame + 1;
    let start = first.saturating_sub(rate as usize / 50);
    let stop = (end + rate as usize / 12).min(samples.len() / frame);
    let samples = &samples[start * frame..stop * frame];
    // Limit both the strongest sample and the loudest 100 ms window.
    // Apply one gain to the entire clip to preserve its original dynamics.
    let peak = samples.iter().map(|s| s.unsigned_abs()).max()? as f64;
    let rms = samples
        .chunks(second / 10)
        .map(|chunk| {
            let power = chunk.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
            (power / chunk.len() as f64).sqrt()
        })
        .fold(0., f64::max);
    if rms < 1. {
        return None;
    }
    let gain = (PEAK as f64 / peak).min(1800. / rms).min(4.);
    let size = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + size as usize);
    wav.extend(b"RIFF");
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * channels as u32 * 2).to_le_bytes());
    wav.extend((channels * 2).to_le_bytes());
    wav.extend(b"\x10\0data");
    wav.extend(size.to_le_bytes());
    for &s in samples {
        wav.extend(((s as f64 * gain).round() as i16).to_le_bytes());
    }
    Some(wav)
}

fn cached(file: &Path) -> bool {
    if !fs::symlink_metadata(file).is_ok_and(|m| m.is_file() && (46..=6_000_044).contains(&m.len()))
    {
        return false;
    }
    let Ok(b) = fs::read(file) else { return false };
    b.len() >= 46
        && b.starts_with(b"RIFF")
        && b[8..16] == *b"WAVEfmt "
        && b[36..40] == *b"data"
        && b[40..44] == ((b.len() - 44) as u32).to_le_bytes()
        && b[44..]
            .chunks_exact(2)
            .all(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() <= PEAK as u16)
}
// The server serves one immutable bundle. Validate every item, including
// already-cached clips, before writing any file or changing profiles.
fn unpack(mut data: &[u8]) -> Option<std::collections::HashMap<String, Vec<u8>>> {
    let mut parts = std::collections::HashMap::new();
    for clip in catalog() {
        let size = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
        if !(1..=500_000).contains(&size) {
            return None;
        }
        let item = data.get(4..4 + size)?;
        if hex::encode(Sha256::digest(item)) != clip.sha256 {
            return None;
        }
        parts.insert(clip.sha256, item.to_vec());
        data = &data[4 + size..];
    }
    data.is_empty().then_some(parts)
}

fn fetch_pack(dir: &Path, count: &AtomicUsize) -> Result<Vec<PathBuf>, String> {
    if let Ok(files) = collect(dir, count, |_| None) {
        return Ok(files);
    }
    count.store(0, Relaxed);
    let bytes = clip_api::download()?;
    let parts = unpack(&bytes).ok_or_else(|| "VoiceRust CDN".to_owned())?;
    collect(dir, count, |sound| parts.get(&sound.sha256).cloned())
}

fn collect(
    dir: &Path,
    count: &AtomicUsize,
    fetch: impl Fn(&Sound) -> Option<Vec<u8>>,
) -> Result<Vec<PathBuf>, String> {
    let mut files = vec![];
    for sound in catalog() {
        let dest = sound.dest(dir);
        if !cached(&dest) {
            if dest.exists() {
                return Err(sound.name);
            }
            let wav = fetch(&sound)
                .and_then(|b| sound.render(b))
                .ok_or_else(|| sound.name.clone())?;
            fs::create_dir_all(dest.parent().unwrap()).map_err(|_| sound.name.clone())?;
            let mut out = fs::File::create_new(&dest).map_err(|_| sound.name.clone())?;
            if out.write_all(&wav).and_then(|_| out.sync_all()).is_err() {
                drop(out);
                let _ = fs::remove_file(dest);
                return Err(sound.name);
            }
        }
        files.push(dest);
        count.store(files.len(), Relaxed);
    }
    Ok(files)
}
impl App {
    // A locally preloaded pack can be added offline. Respect subsequent removal.
    pub(super) unsafe fn import_cached_pack(&mut self) {
        if !self.p.imported_100 && folder().is_dir() {
            if let Ok(paths) = collect(&folder(), &AtomicUsize::default(), |_| None) {
                let empty =
                    self.p.pads.iter().all(Option::is_none) && self.p.other_boards.is_empty();
                let index = self.p.add_pack(paths);
                if empty {
                    self.p.switch_board(index);
                }
                if let Err(e) = self.save() {
                    self.label(100, &e.to_string());
                }
            }
        }
    }

    pub(super) unsafe fn request_pack(&mut self) {
        if self.pack.is_some() || self.editing.is_some() || self.confirming_delete {
            return;
        }
        if let Some(index) = self.p.popular_index() {
            if self.p.board_index != index {
                if let Some(audio) = &mut self.audio {
                    audio.stop();
                }
                self.open_pack(index);
                if let Err(e) = self.save() {
                    self.label(100, &e.to_string());
                }
            }
            return;
        }
        let (tx, rx) = mpsc::channel();
        let count = Arc::new(AtomicUsize::default());
        self.pack = Some(Download {
            rx,
            count: count.clone(),
        });
        self.label(100, "");
        std::thread::spawn(move || {
            let _ = tx.send(fetch_pack(&folder(), &count));
        });
    }

    unsafe fn open_pack(&mut self, index: usize) {
        self.p.switch_board(index);
        self.scroll = 0;
        self.last_clip = None;
        self.shortcuts_apply();
        self.sync();
    }

    pub(super) unsafe fn poll_pack(&mut self) {
        let Some(rx) = &self.pack else { return };
        let result = match rx.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => {
                if self.tab == 61 {
                    InvalidateRect(self.hw, null(), 0);
                }
                return;
            }
            Err(_) => Err("VoiceRust CDN".to_owned()),
        };
        self.pack = None;
        let l = self.p.language;
        let paths = match result {
            Ok(paths) => paths,
            Err(name) if name.starts_with("Build ") => {
                self.label(100,&localized!(l,"Check your connection and use an official VoiceRust release. {name}","Periksa koneksi dan gunakan rilis resmi VoiceRust. {name}"));
                return;
            }
            Err(name) => {
                self.label(100,&localized!(l,"Could not download or verify {name}. Check the connection and local files.","Gagal mengunduh atau memverifikasi {name}. Periksa koneksi dan berkas lokal."));
                return;
            }
        };
        let target = self.p.add_pack(paths);
        if self.tab == 61
            && self.editing.is_none()
            && !self.confirming_delete
            && self.board_cursor.is_none()
            && !self.playing()
            && self.drag == 0
            && self.capture.is_none()
            && self.p.board_index != target
        {
            self.open_pack(target);
        }
        match self.save() {
            Ok(()) => self.label(
                100,
                l.t(
                    "Clips ready in the profile list.",
                    "Klip tersedia di daftar profil.",
                ),
            ),
            Err(e) => self.label(100, &e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn existing_pack_folder_is_kept() {
        let base = std::env::temp_dir().join(format!("voicerust-pack-{}", std::process::id()));
        let new = base.join("Clips").join("Popular 100");
        assert_eq!(pack_folder(&base), new);
        let old = base.join("Earlier").join("Popular 100");
        fs::create_dir_all(&old).unwrap();
        assert_eq!(pack_folder(&base), old);
        fs::create_dir_all(&new).unwrap();
        assert_eq!(pack_folder(&base), new);
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn reject_malformed_pack() {
        assert!(unpack(&[]).is_none());
        assert!(unpack(&u32::MAX.to_le_bytes()).is_none());
        assert!(unpack(&[1, 0, 0, 0, 42]).is_none());
    }
    #[test]
    #[ignore = "Requires an approved executable and the production CDN"]
    fn live_clip_api() {
        let contents = clip_api::download().unwrap();
        let parts = unpack(&contents).expect("all SHA-256 digests must match");
        assert_eq!(parts.len(), 100);
        for clip in catalog() {
            let wav = clip.render(parts[&clip.sha256].clone()).expect("render");
            assert!(wav.starts_with(b"RIFF"));
        }
        println!(
            "Verified 100 clips from cdn.finty.space ({} bytes)",
            contents.len()
        );
    }
    #[test]
    fn unique_categories_and_slots() {
        let clips = catalog();
        assert_eq!(clips.len(), CATEGORIES * PER_CATEGORY);
        let mut hashes = HashSet::new();
        let mut names = HashSet::new();
        let mut cats = HashSet::new();
        for group in clips.chunks_exact(PER_CATEGORY) {
            assert!(cats.insert(&group[0].category));
            for c in group {
                assert_eq!(c.category, group[0].category);
                assert!(hashes.insert(&c.sha256));
                assert!(names.insert(c.name.to_lowercase()));
                assert!(c
                    .slug
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-'));
                assert!(!c.slug.contains("earrape"));
                assert_eq!(c.sha256.len(), 64);
            }
        }
        let mut p = normalize(Pref::default());
        p.pads[0] = Some("original.wav".into());
        p.pad_volumes[0] = 21;
        p.board_name = "01 Meme".into();
        let paths: Vec<_> = clips.iter().map(|c| c.dest(&folder())).collect();
        let first = p.add_pack(paths.clone());
        assert_eq!(first, 1);
        p.switch_board(first);
        assert_eq!(p.board_name, "01 Meme (2)");
        assert_eq!(p.add_pack(paths), 1);
        assert_eq!(p.other_boards.len(), 10);
        for i in 1..=10 {
            p.switch_board(i);
            assert_eq!(p.pads.iter().flatten().count(), 10);
            assert_eq!(p.sound, 45);
        }
        p.switch_board(0);
        assert_eq!(p.pads[0], Some("original.wav".into()));
        assert_eq!(p.pad_volumes[0], 21);
        assert!(p.imported_100);
        let p: Pref = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(p.popular_index(), Some(1));
    }
    #[test]
    #[ignore = "Requires the local pack"]
    fn decode_local_pack() {
        let files = collect(&folder(), &AtomicUsize::default(), |_| None).unwrap();
        let mut unique = HashSet::new();
        for file in files {
            let data = fs::read(file).unwrap();
            assert!(unique.insert(Sha256::digest(&data[44..])));
            let dec = rodio::Decoder::new(Cursor::new(data)).unwrap();
            assert!((1..=PEAK as u16).contains(&dec.map(i16::unsigned_abs).max().unwrap()));
        }
        assert_eq!(unique.len(), 100);
    }
}
