use std::{
    io::Read,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

fn curl() -> Option<Command> {
    #[cfg(windows)]
    let curl = std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\curl.exe");
    #[cfg(target_os = "macos")]
    let curl = "/usr/bin/curl";
    Some(Command::new(curl))
}

pub(super) fn post(url: &str, body: &str, limit: u64) -> Option<Vec<u8>> {
    let mut cmd = curl()?;
    cmd.args([
        "-q",
        "--proto",
        "=https",
        "-fsS",
        "--max-time",
        "90",
        "--header",
        "Content-Type: application/octet-stream",
        "--data-binary",
        "@-",
        url,
    ]);
    run(cmd, limit, Some(body))
}

pub(super) fn get(url: &str, accept: &str, limit: u64, timeout: &str) -> Option<Vec<u8>> {
    let mut cmd = curl()?;
    cmd.args([
        "-q",
        "--proto",
        "=https",
        "-fsS",
        "--max-time",
        timeout,
        "-H",
        accept,
    ])
    .arg(url);
    run(cmd, limit, None)
}

fn run(mut cmd: Command, limit: u64, body: Option<&str>) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .stdin(if body.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    if let Some(data) = body {
        use std::io::Write;
        if child.stdin.take()?.write_all(data.as_bytes()).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    }
    let mut stream = child.stdout.take()?.take(limit + 1);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if stream.read_to_end(&mut bytes).is_ok() && bytes.len() as u64 <= limit {
            let _ = tx.send(bytes);
        }
    });
    let result = rx.recv_timeout(Duration::from_secs(110)).ok();
    if result.is_none() {
        let _ = child.kill();
    }
    if child.wait().ok()?.success() {
        result
    } else {
        None
    }
}
