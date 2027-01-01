use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read, Write},
    process::Command,
    sync::mpsc::{self, Receiver},
};

const CDN: &str = "https://cdn.finty.space/voicerust";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LIMIT: u64 = 128 * 1024 * 1024;

#[derive(Deserialize)]
struct Metadata {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}
#[derive(Deserialize, Clone)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

pub struct Release {
    pub version: String,
    pub notes: String,
    asset: Asset,
}
impl Release {
    pub fn mb(&self) -> f64 {
        self.asset.size as f64 / 1_000_000.
    }
}

fn version(s: &str) -> Option<[u32; 3]> {
    let mut fields = s.split('.');
    let mut result = [0; 3];
    for value in &mut result {
        let part = fields.next()?;
        *value = part.parse().ok()?;
        if part != value.to_string() {
            return None;
        }
    }
    fields.next().is_none().then_some(result)
}

fn parse(bytes: &[u8], current: &str) -> Option<Option<Release>> {
    let m: Metadata = serde_json::from_slice(bytes).ok()?;
    let tag = m.tag_name.strip_prefix('v')?;
    if m.draft || m.prerelease {
        return None;
    }
    if version(tag)? <= version(current)? {
        return Some(None);
    }
    let expected = if MAC {
        format!("VoiceRust-{tag}.dmg")
    } else {
        format!("VoiceRust-Setup-{tag}.exe")
    };
    let asset = m.assets.into_iter().find(|a| a.name == expected)?;
    let hash = asset.digest.as_ref()?.strip_prefix("sha256:")?;
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) || !(1..=LIMIT).contains(&asset.size)
    {
        return None;
    }
    Some(Some(Release {
        version: tag.to_owned(),
        notes: m.body.unwrap_or_default(),
        asset,
    }))
}

fn authentic(bytes: &[u8], signature: &[u8]) -> Option<()> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let mut key = [0u8; 32];
    hex::decode_to_slice(include_str!("../../deploy/updates/public.hex").trim(), &mut key).ok()?;
    let key = VerifyingKey::from_bytes(&key).ok()?;
    let sig = Signature::from_slice(&hex::decode(signature).ok()?).ok()?;
    key.verify_strict(bytes, &sig).ok()
}

fn latest() -> Option<Vec<u8>> {
    let bytes = net::get(&format!("{CDN}/updates/latest.json"), "Accept: application/json", 256_000, "15")?;
    let signature = net::get(&format!("{CDN}/updates/latest.sig"), "Accept: text/plain", 128, "15")?;
    authentic(&bytes, &signature)?;
    Some(bytes)
}

fn verified(asset: &Asset, bytes: &[u8]) -> bool {
    bytes.len() as u64 == asset.size
        && asset.digest.as_deref() == Some(&format!("sha256:{:x}", Sha256::digest(bytes)))
}

fn download(asset: &Asset) -> Option<Vec<u8>> {
    let data = net::get(&format!("{CDN}/downloads/{}", asset.name), "Accept: application/octet-stream", asset.size, "100")?;
    verified(asset, &data).then_some(data)
}

fn launch(asset: &Asset, bytes: &[u8]) -> io::Result<()> {
    // A new private staging directory avoids loading siblings from Downloads.
    let base = path().parent().unwrap().join("updates");
    std::fs::create_dir_all(&base)?;
    let dir = base.join(format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir(&dir)?;
    let file = dir.join(&asset.name);
    let mut out = std::fs::File::create_new(&file)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    drop(out);
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1);
    }
    let mut locked = opts.open(&file)?;
    let mut staged = Vec::new();
    (&mut locked).take(asset.size + 1).read_to_end(&mut staged)?;
    if !verified(asset, &staged) {
        return Err(io::Error::other("Invalid update"));
    }
    #[cfg(windows)]
    {
        let mut setup = Command::new(&file);
        let exe = std::env::current_exe()?;
        if let Some(parent) = exe.parent().filter(|p| p.join("uninstall.exe").is_file()) {
            let mut target = std::ffi::OsString::from("/D=");
            target.push(parent);
            setup.arg(target);
        }
        setup.current_dir(&dir).spawn()?;
    }
    #[cfg(target_os = "macos")]
    if !Command::new("/usr/bin/open").arg(&file).status()?.success() {
        return Err(io::Error::other("Cannot open DMG"));
    }
    Ok(())
}

#[derive(Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Current,
    Available,
    Downloading,
    Opening,
    Ready,
    Opened,
    CheckFailed,
    DownloadFailed,
    OpenFailed,
}
enum Event {
    Checked(Option<Option<Release>>),
    Downloaded(Option<Vec<u8>>),
    Launched(bool),
}
#[derive(Default)]
pub struct Updates {
    pub visible: bool,
    pub release: Option<Release>,
    pub page: usize,
    pub phase: Phase,
    data: Option<Vec<u8>>,
    pending: Option<Receiver<Event>>,
    announce: bool,
}
impl Updates {
    fn work(&mut self, task: impl FnOnce() -> Event + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(task());
        });
    }
    pub fn check(&mut self, announce: bool) {
        self.phase = Phase::Checking;
        self.page = 0;
        self.announce = announce;
        self.work(|| {
            Event::Checked(
                latest().and_then(|bytes| parse(&bytes, CURRENT)),
            )
        });
    }
    fn action(&mut self, install: bool) {
        // A second click queued on Download must never authorize installation.
        if self.pending.is_some() || !self.visible || install != self.data.is_some() {
            return;
        }
        if let Some(release) = &self.release {
            let asset = release.asset.clone();
            if let Some(data) = self.data.take() {
                self.phase = Phase::Opening;
                self.work(move || Event::Launched(launch(&asset, &data).is_ok()));
            } else {
                self.phase = Phase::Downloading;
                self.work(move || Event::Downloaded(download(&asset)));
            }
        } else {
            self.check(false);
        }
    }
    pub fn lines(&self, l: Language) -> Vec<String> {
        let body = self
            .release
            .as_ref()
            .map(|r| r.notes.as_str())
            .unwrap_or(include_str!("../../assets/changes.md"));
        let section = body.split("## Unduh").next().unwrap_or("");
        let section = if let Some((en, id)) = section.split_once("## Indonesia") {
            l.t(en, id)
        } else {
            section
        };
        let mut lines = vec![];
        for raw in section.lines() {
            let mut row = String::new();
            for word in raw.trim_start_matches('#').split_whitespace() {
                if !row.is_empty() && row.chars().count() + word.chars().count() > 88 {
                    lines.push(std::mem::take(&mut row));
                }
                if !row.is_empty() {
                    row.push(' ');
                }
                for ch in word.chars() {
                    if row.chars().count() >= 89 {
                        lines.push(std::mem::take(&mut row));
                    }
                    row.push(ch);
                }
            }
            if !row.is_empty() {
                lines.push(row);
            }
        }
        if lines.is_empty() {
            lines.push(l.t("No release notes.", "Tidak ada catatan rilis.").into());
        }
        lines
    }
}

impl App {
    unsafe fn update_visible(&mut self, visible: bool) {
        self.updates.visible = visible;
        self.updates.announce = false;
        for (id, show) in [
            (14, self.tab == 60),
            (15, self.tab == 71),
            (16, self.editing.is_some()),
            (maker::FIELD, self.maker.naming),
        ] {
            ShowWindow(self.item(id), if !visible && show { SW_SHOW } else { SW_HIDE });
        }
        InvalidateRect(self.hw, null(), 0);
    }
    pub(super) unsafe fn update_command(&mut self, id: i32) {
        match id {
            700 => {
                if matches!(self.updates.phase, Phase::Opened) {
                    self.updates.phase = Phase::Available;
                }
                self.update_visible(true);
            }
            701 => self.update_visible(false),
            702 | 706 => self.updates.action(id == 706),
            703 => self.updates.page = self.updates.page.saturating_sub(1),
            704 => {
                let last = (self.updates.lines(self.p.language).len() - 1) / 7;
                self.updates.page = (self.updates.page + 1).min(last);
            }
            _ => (),
        }
        InvalidateRect(self.hw, null(), 0);
    }
    pub(super) unsafe fn update_poll(&mut self) {
        if self.updates.announce && self.updates.release.is_some() && self.drag == 0
            && self.capture.is_none() && self.editing.is_none() && !self.confirming_delete
            && self.board_cursor.is_none() && self.share.dialog.is_none()
        {
            self.update_visible(true);
        }
        let u = &mut self.updates;
        let Some(rx) = &u.pending else { return };
        let event = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Event::Checked(None),
        };
        u.pending = None;
        u.phase = match event {
            Event::Checked(Some(Some(r))) => {
                u.release = Some(r);
                Phase::Available
            }
            Event::Checked(Some(None)) => Phase::Current,
            Event::Checked(None) => Phase::CheckFailed,
            Event::Downloaded(Some(data)) => {
                u.data = Some(data);
                Phase::Ready
            }
            Event::Downloaded(None) => Phase::DownloadFailed,
            Event::Launched(true) => Phase::Opened,
            Event::Launched(false) => Phase::OpenFailed,
        };
        InvalidateRect(self.hw, null(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let name = if MAC {
            "VoiceRust-0.24.10.dmg"
        } else {
            "VoiceRust-Setup-0.24.10.exe"
        };
        serde_json::to_vec(&serde_json::json!({
            "tag_name":"v0.24.10", "prerelease":false, "draft":false,
            "body":"- A new feature\n## Indonesia\n- Fitur baru\n## Unduh\nDownloads",
            "assets":[{ "id":42, "name":name, "size":3, "digest":format!("sha256:{:x}", Sha256::digest(b"abc")) }]
        })).unwrap()
    }

    #[test]
    fn stable_platform_asset_only() {
        let bytes = fixture();
        let r = parse(&bytes, "0.24.9").unwrap().unwrap();
        assert!(verified(&r.asset, b"abc"));
        assert!(!verified(&r.asset, b"abx"));
        assert!(!verified(&r.asset, b"ab"));
        assert!(parse(&bytes, "0.24.10").unwrap().is_none());
        assert!(parse(&bytes, "1.0.0").unwrap().is_none());
        for tag in ["1.0", "2.0.0-beta", "../1.0.0", "1.0.0.1", "0.00.1"] {
            assert!(version(tag).is_none());
        }
        let original = String::from_utf8(bytes).unwrap();
        for bad in [
            original.replace("VoiceRust", "Other"),
            original.replace("sha256:", ""),
            original.replace("false", "true"),
        ] {
            assert!(parse(bad.as_bytes(), "0.1.0").is_none());
        }
    }

    #[test]
    fn popup_filters_notes_and_preserves_mic_access() {
        let mut app = App {
            tab: 60,
            scale: 1.,
            ..App::default()
        };
        app.updates.release = parse(&fixture(), "0.1.0").unwrap();
        app.updates.phase = Phase::Available;
        app.updates.visible = true;
        assert_eq!(app.updates.lines(Language::Indonesian), ["- Fitur baru"]);
        assert_eq!(app.updates.lines(Language::English), ["- A new feature"]);
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            for scale in [0.75, 1., 1.5, 2.] {
                app.scale = scale;
                app.paint(dc);
                let has = |id| app.hits.iter().any(|(_, n)| *n == id);
                for id in [701, 702, 26, 85, 502] {
                    assert!(has(id));
                }
                for id in [60, 61, 64, 71, 400, 86, 700, 705] {
                    assert!(!has(id));
                }
            }
            DeleteDC(dc);
        }
    }

    #[test]
    fn installation_needs_a_separate_visible_action() {
        let mut u = Updates {
            release: parse(&fixture(), "0.1.0").unwrap(),
            visible: true,
            phase: Phase::Ready,
            data: Some(b"abc".to_vec()),
            ..Default::default()
        };
        u.action(false);
        assert!(u.pending.is_none());
        u.visible = false;
        u.action(true);
        assert!(u.pending.is_none());
        assert!(u.data.is_some());
    }

    #[test]
    #[ignore = "Requires the public VoiceRust CDN"]
    fn check_release_download_without_installing() {
        let bytes = latest().unwrap();
        let signature = net::get(&format!("{CDN}/updates/latest.sig"), "Accept: text/plain", 128, "15").unwrap();
        assert!(authentic(b"tampered", &signature).is_none());
        let release = parse(&bytes, "0.0.0").unwrap().unwrap();
        let data = download(&release.asset).expect("verified download");
        println!("Verified {} ({} bytes)", release.asset.name, data.len());
    }
}
