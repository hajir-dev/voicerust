#![windows_subsystem = "windows"]
//! Removes only what setup created. /S works without a window and keeps settings.
#[path = "../../../src/ui/startup.rs"]
mod startup;
use std::{error::Error, path::Path, process::exit};
use voicerust_installer::{dialog::*, *};
fn uninstall(dir: &Path, settings: bool) -> Result<(), Box<dyn Error>> {
    let exe = dir.join(APP);
    close(&exe)?;
    // Restores the original virtual recording and playback labels. Without VB-CABLE this does nothing.
    let _ = std::process::Command::new(&exe)
        .args(["--name-mic", "CABLE Output"])
        .status();
    startup::set(&exe, false)?;
    remove(&exe)?;
    remove(&dir.join(LICENSES))?;
    for l in [start_link()?, desktop_link()?] {
        unlink(&l, &exe)?;
    }
    if settings {
        let file = settings_file()?;
        remove(&file)?;
        // Fails on purpose while imported clips are still in the folder.
        let _ = file.parent().map(std::fs::remove_dir);
    }
    unregister();
    // A running program can be moved but not deleted. The next setup sweeps it.
    let me = std::env::current_exe()?;
    let away = std::env::temp_dir().join(format!("voicerust-uninstall-{}.exe", std::process::id()));
    if std::fs::rename(&me, away).is_ok() {
        // The working folder would otherwise keep the directory in use.
        let _ = std::env::set_current_dir(std::env::temp_dir());
        let _ = std::fs::remove_dir(dir);
    }
    refresh();
    Ok(())
}
fn main() {
    let me = std::env::current_exe().unwrap_or_default();
    let dir = me.parent().unwrap_or(Path::new("")).to_path_buf();
    let silent = std::env::args().any(|a| a.eq_ignore_ascii_case("/S"));
    if !dir.join(APP).exists() {
        if silent {
            exit(1);
        }
        return message("VoiceRust tidak ditemukan", &["Tidak ada yang perlu dicopot di sini."]);
    }
    sweep();
    if silent {
        exit(uninstall(&dir, false).is_err() as i32);
    }
    let mut lines = vec![
        dir.display().to_string(),
        "Berkas suara dan VB-CABLE tidak dihapus.".into(),
    ];
    if is_running(&dir.join(APP)) {
        lines.push("VoiceRust yang sedang terbuka akan ditutup.".into());
    }
    let Some(checks) = show(Page {
        title: "Copot VoiceRust".into(),
        lines,
        checks: vec![("Hapus juga pengaturan, slot, dan tombol pintas".into(), false)],
        primary: "Copot".into(),
        secondary: "Batal".into(),
    }) else {
        return;
    };
    match uninstall(&dir, checks[0]) {
        Ok(()) => message("VoiceRust sudah dicopot", &[]),
        Err(e) => message("Pencopotan gagal", &[&e.to_string()]),
    }
}
