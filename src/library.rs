//! Finds playable clips in a folder chosen by the user. Files are only read.
use std::{
    io,
    path::{Path, PathBuf},
};
const LIMIT: usize = 5000;
const DEPTH: usize = 8;
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub path: PathBuf,
    pub name: String,
    pub folder: String,
    pub format: String,
}
#[derive(Debug, Default)]
pub struct Scan {
    pub clips: Vec<Clip>,
    pub full: bool,
}
fn format(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_uppercase();
    matches!(ext.as_str(), "WAV" | "MP3" | "OGG" | "FLAC").then_some(ext)
}
/// Unreadable subfolders are skipped. Links are not followed, so loops cannot occur.
pub fn scan(root: &Path) -> io::Result<Scan> {
    let mut found = Scan::default();
    let mut todo = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = todo.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Err(e) if depth == 0 => return Err(e),
            Err(_) => continue,
            Ok(entries) => entries,
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                if depth < DEPTH {
                    todo.push((path, depth + 1));
                }
            } else if let (true, Some(format)) = (kind.is_file(), format(&path)) {
                if found.clips.len() == LIMIT {
                    found.full = true;
                    todo.clear();
                    break;
                }
                let name = path.file_stem().unwrap_or_default();
                found.clips.push(Clip {
                    name: name.to_string_lossy().into(),
                    folder: dir
                        .strip_prefix(root)
                        .unwrap_or(&dir)
                        .to_string_lossy()
                        .into(),
                    format,
                    path,
                });
            }
        }
    }
    found
        .clips
        .sort_by_cached_key(|c| (c.name.to_lowercase(), c.path.clone()));
    Ok(found)
}
/// Every word has to appear in the clip or folder name.
pub fn search(clips: &[Clip], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    (0..clips.len())
        .filter(|&i| {
            let text = format!("{} {}", clips[i].name, clips[i].folder).to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scans_nested_audio_only() {
        let root = std::env::temp_dir().join(format!("voicerust-library-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Lucu/Pendek")).unwrap();
        for f in ["b.MP3", "A.wav", "catatan.txt", "Lucu/Pendek/pintu.ogg", "Lucu/c.flac"] {
            std::fs::write(root.join(f), b"x").unwrap();
        }
        let got = scan(&root).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        let names: Vec<_> = got.clips.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["A", "b", "c", "pintu"]);
        assert_eq!(got.clips[1].format, "MP3");
        assert_eq!(got.clips[0].folder, "");
        assert!(!got.full);
        assert_eq!(search(&got.clips, "LUCU pin"), [3]);
        assert_eq!(search(&got.clips, " "), [0, 1, 2, 3]);
        assert!(search(&got.clips, "zzz").is_empty());
        assert!(scan(&root).is_err());
    }
}
