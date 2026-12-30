use super::*;
use crate::library::{self, Clip, Scan};
use std::{
    io,
    sync::mpsc::{channel, Receiver, TryRecvError},
};
#[cfg(windows)]
use windows_sys::Win32::{
    System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED},
    UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListEx, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS,
        BROWSEINFOW,
    },
};
pub(super) const PER: usize = 8;
#[derive(Default)]
pub(super) struct Library {
    pub clips: Vec<Clip>,
    pub shown: Vec<usize>,
    pub chosen: usize,
    pub start: usize,
    pub notice: String,
    query: String,
    pub(super) opened: bool,
    pending: Option<Receiver<io::Result<Scan>>>,
}
impl Library {
    pub fn clip(&self) -> Option<&Clip> {
        self.clips.get(*self.shown.get(self.chosen)?)
    }
    fn filter(&mut self) {
        self.shown = library::search(&self.clips, &self.query);
        self.start = 0;
        self.chosen = 0;
    }
}
#[cfg(target_os = "macos")]
pub(super) unsafe fn folder_picker(_: HWND, lang: Language) -> Option<PathBuf> {
    crate::mac::choose_folder(lang.t(
        "Choose a folder containing audio clips",
        "Pilih folder berisi klip suara",
    ))
}
#[cfg(windows)]
pub(super) unsafe fn folder_picker(h: HWND, lang: Language) -> Option<PathBuf> {
    // The dialog needs COM on this thread. A repeated call is harmless.
    CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    let title = w(lang.t(
        "Choose a folder containing audio clips",
        "Pilih folder berisi klip suara",
    ));
    let mut info: BROWSEINFOW = zeroed();
    info.hwndOwner = h;
    info.lpszTitle = title.as_ptr();
    info.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    let item = SHBrowseForFolderW(&info);
    if item.is_null() {
        return None;
    }
    let mut buf = [0u16; 32768];
    let ok = SHGetPathFromIDListEx(item, buf.as_mut_ptr(), buf.len() as u32, 0);
    CoTaskMemFree(item as _);
    if ok == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..buf.iter().position(|&u| u == 0)?]).into())
}
impl App {
    /// Clips imported by older versions stay available until a folder is chosen.
    pub(super) fn library_root(&self) -> Option<PathBuf> {
        self.p
            .library
            .clone()
            .or_else(|| Some(path().with_file_name("Sounds")).filter(|p| p.is_dir()))
    }
    pub(super) fn library_open(&mut self) {
        if !self.library.opened {
            self.library_scan();
        }
    }
    fn library_scan(&mut self) {
        let root = self.library_root();
        let l = &mut self.library;
        l.opened = true;
        l.clips.clear();
        l.filter();
        let Some(root) = root else {
            l.pending = None;
            l.notice = self
                .p
                .language
                .t(
                    "Choose a folder containing WAV, MP3, OGG or FLAC files",
                    "Pilih folder berisi WAV, MP3, OGG atau FLAC",
                )
                .into();
            return;
        };
        let (tx, rx) = channel();
        l.pending = Some(rx);
        l.notice = self
            .p
            .language
            .t("Reading folder…", "Membaca folder…")
            .into();
        std::thread::spawn(move || {
            let _ = tx.send(library::scan(&root));
        });
    }
    pub(super) unsafe fn library_poll(&mut self) {
        let l = &mut self.library;
        let result = match l.pending.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Err(_)) => Err(io::Error::other(
                self.p
                    .language
                    .t("Folder scan interrupted", "Pembacaan folder terhenti"),
            )),
            Some(Ok(r)) => r,
        };
        l.pending = None;
        match result {
            Ok(scan) => {
                l.clips = scan.clips;
                l.filter();
                l.notice = if l.clips.is_empty() {
                    self.p
                        .language
                        .t(
                            "No WAV, MP3, OGG or FLAC files in this folder",
                            "Tidak ada WAV, MP3, OGG atau FLAC di folder ini",
                        )
                        .into()
                } else if scan.full {
                    localized!(
                        self.p.language,
                        "Showing the first {} clips",
                        "{} klip pertama ditampilkan",
                        l.clips.len()
                    )
                } else {
                    localized!(self.p.language, "{} clips", "{} klip", l.clips.len())
                };
            }
            Err(e) => {
                l.notice = localized!(
                    self.p.language,
                    "Cannot read folder. {e}",
                    "Folder tidak dapat dibaca. {e}"
                )
            }
        }
        InvalidateRect(self.hw, null(), 0);
    }
    pub(super) unsafe fn library_search(&mut self) {
        let mut buf = [0u16; 100];
        let n = GetWindowTextW(self.item(15), buf.as_mut_ptr(), 100);
        self.library.query = String::from_utf16_lossy(&buf[..n as usize]);
        self.library.filter();
        InvalidateRect(self.hw, null(), 0);
    }
    pub(super) unsafe fn library_command(
        &mut self,
        id: i32,
        picked: Option<PathBuf>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if self.tab != 71 {
            return Ok(());
        }
        let l = &mut self.library;
        match id {
            132 => {
                if picked.is_some() {
                    self.p.library = picked;
                    self.save()?;
                    self.library_scan();
                }
            }
            138 => self.library_scan(),
            133 => {
                l.start = l.start.saturating_sub(PER);
                l.chosen = l.start;
            }
            134 => {
                if l.start + PER < l.shown.len() {
                    l.start += PER;
                    l.chosen = l.start;
                }
            }
            140..=147 => {
                let i = l.start + (id - 140) as usize;
                if i < l.shown.len() {
                    l.chosen = i;
                }
            }
            135 => {
                if let Some(c) = l.clip().cloned() {
                    let (vol, own) = self.levels(None);
                    self.play_clip(&c.path, true, vol, own)?;
                    self.active = Some(PREVIEW);
                    self.label(100, "");
                }
            }
            136 => {
                if let Some(c) = l.clip().cloned() {
                    let used = |p: &Option<PathBuf>| p.as_ref() == Some(&c.path);
                    if let Some(i) = self.p.pads.iter().position(used) {
                        self.label(
                            100,
                            &localized!(
                                self.p.language,
                                "Already in slot {}   •   {}",
                                "Sudah ada di slot {}   •   {}",
                                i + 1,
                                c.name
                            ),
                        );
                        return Ok(());
                    }
                    let i =
                        self.p
                            .pads
                            .iter()
                            .position(Option::is_none)
                            .ok_or(self.p.language.t(
                                "All slots are full. Add a slot in Soundboard.",
                                "Semua slot penuh. Tambah slot di Soundboard.",
                            ))?;
                    self.p.pads[i] = Some(c.path);
                    self.shortcuts_apply();
                    self.save()?;
                    self.label(100, "");
                }
            }
            _ => {}
        }
        InvalidateRect(self.hw, null(), 0);
        Ok(())
    }
}
