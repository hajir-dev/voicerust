#![windows_subsystem = "windows"]
//! Options: /S installs without a window, /NODESKTOP skips the desktop shortcut,
//! /D=folder chooses another folder, /CABLE adds VB-CABLE to a silent installation.
use std::{error::Error, path::Path, process::exit};
use voicerust_installer::{dialog::*, *};
static PROGRAM: &[u8] = include_bytes!(env!("VOICERUST_APP"));
static LICENSE_TEXTS: &[u8] = include_bytes!("../../../assets/THIRD-PARTY.txt");
static REMOVER: &[u8] = include_bytes!(env!("VOICERUST_UNINSTALL"));
fn install(dir: &Path, desktop: bool) -> Result<(), Box<dyn Error>> {
    let exe = dir.join(APP);
    close(&exe)?;
    std::fs::create_dir_all(dir)?;
    put(dir, UNINSTALL, REMOVER)?;
    put(dir, LICENSES, LICENSE_TEXTS)?;
    put(dir, APP, PROGRAM)?;
    register(dir, ((PROGRAM.len() + REMOVER.len() + LICENSE_TEXTS.len()) / 1024) as u32)?;
    link(&start_link()?, &exe)?;
    if desktop {
        link(&desktop_link()?, &exe)?;
    } else {
        unlink(&desktop_link()?, &exe)?;
    }
    refresh();
    Ok(())
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a.eq_ignore_ascii_case(name));
    let custom = args.iter().find_map(|a| a.strip_prefix("/D="));
    sweep();
    let dir = match custom.map(|d| Ok(d.into())).unwrap_or_else(default_dir) {
        Ok(d) => d,
        Err(e) => return message("Pemasangan gagal", &[&e.to_string()]),
    };
    if has("/S") {
        let mut failed = install(&dir, !has("/NODESKTOP")).is_err();
        if has("/CABLE") && cable::offered() {
            failed |= cable::install(&dir.join(APP)).is_err();
        }
        exit(failed as i32);
    }
    let exe = dir.join(APP);
    let update = exe.exists();
    let offered = cable::offered();
    let mut lines = vec![dir.display().to_string()];
    if !offered {
        lines.push("Hanya untuk akun Windows ini, tanpa hak admin.".into());
    }
    if is_running(&exe) {
        lines.push("VoiceRust yang sedang terbuka akan ditutup.".into());
    } else if update {
        lines.push("Pengaturan dan slot Anda tetap tersimpan.".into());
    }
    if offered {
        lines.push("Mikrofon virtual: VB-CABLE dari VB-Audio, donationware.".into());
        lines.push("www.vb-cable.com   •   Windows akan meminta izin admin.".into());
    }
    let desktop = !update || desktop_link().is_ok_and(|l| l.exists());
    let verb = if update { "Perbarui" } else { "Pasang" };
    let Some(checks) = show(Page {
        title: format!("{verb} VoiceRust {VERSION}"),
        lines,
        checks: if offered {
            vec![
                ("Pasang mikrofon virtual VoiceRust (VB-CABLE)".into(), true),
                ("Buat pintasan di desktop".into(), desktop),
            ]
        } else {
            vec![("Buat pintasan di desktop".into(), desktop)]
        },
        primary: verb.into(),
        secondary: "Batal".into(),
    }) else {
        return;
    };
    if let Err(e) = install(&dir, checks[checks.len() - 1]) {
        return message("Pemasangan gagal", &[&e.to_string()]);
    }
    let mut title = "VoiceRust siap dipakai";
    let mut lines = vec!["Buka kapan saja dari Start Menu.".to_string()];
    if offered && checks[0] {
        match cable::install(&exe) {
            Ok(()) => {
                title = "Mulai ulang komputer";
                lines = vec![
                    "VoiceRust dan mikrofon virtualnya sudah terpasang.".into(),
                    "Setelah itu, pilih mikrofon VoiceRust di Discord atau gim.".into(),
                ];
            }
            Err(e) => {
                title = "VoiceRust terpasang tanpa mikrofon";
                lines.push(e);
                lines.push("Jalankan installer ini lagi untuk mencobanya kembali.".into());
            }
        }
        lines.push("VB-CABLE donationware, all participations are welcome:".into());
        lines.push("www.vb-cable.com".into());
    }
    lines.push("Mikrofon bisa aktif otomatis dan di latar belakang.".into());
    lines.push("Privasi dan ketentuan ada di Settings.".into());
    let open = show(Page {
        title: title.into(),
        lines,
        primary: "Buka VoiceRust".into(),
        secondary: "Selesai".into(),
        ..Default::default()
    });
    if open.is_some() {
        if let Err(e) = std::process::Command::new(&exe).current_dir(&dir).spawn() {
            message("VoiceRust tidak bisa dibuka", &[&e.to_string()]);
        }
    }
}
