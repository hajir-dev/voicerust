//! Opens VoiceRust at login through a launch agent of the current user.
use std::{
    io,
    path::{Path, PathBuf},
};
fn file() -> PathBuf {
    #[cfg(not(test))]
    let dir = PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join("Library/LaunchAgents");
    #[cfg(test)]
    let dir = std::env::temp_dir().join(format!("voicerust-startup-{}", std::process::id()));
    dir.join("com.voicerust.app.plist")
}
fn agent(exe: &Path) -> String {
    let exe = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>com.voicerust.app</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
    )
}
pub fn enabled(exe: &Path) -> io::Result<bool> {
    match std::fs::read_to_string(file()) {
        Ok(s) => Ok(s == agent(exe)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
pub fn set(exe: &Path, on: bool) -> io::Result<()> {
    let file = file();
    if on {
        // macOS runs downloaded apps from a temporary place until they are moved.
        if exe.components().any(|c| c.as_os_str() == "AppTranslocation") {
            return Err(io::Error::other("Pindahkan VoiceRust ke folder Applications dahulu"));
        }
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, agent(exe))
    } else if enabled(exe)? {
        std::fs::remove_file(file)
    } else {
        // Another copy keeps its registration.
        Ok(())
    }
}

#[test]
fn startup_round_trip_for_paths_with_spaces() {
    let exe = Path::new("/Applications/My <Apps> & more/VoiceRust");
    assert!(!enabled(exe).unwrap());
    set(exe, true).unwrap();
    assert!(enabled(exe).unwrap());
    let lint = std::process::Command::new("plutil")
        .arg("-lint")
        .arg(file())
        .output()
        .unwrap();
    assert!(lint.status.success());
    set(Path::new("/other/VoiceRust"), false).unwrap();
    assert!(enabled(exe).unwrap());
    set(exe, false).unwrap();
    assert!(!enabled(exe).unwrap());
    assert!(set(Path::new("/private/AppTranslocation/x/VoiceRust"), true).is_err());
    std::fs::remove_dir(file().parent().unwrap()).unwrap();
}
