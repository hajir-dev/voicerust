//! Stands in for `micname`. macOS keeps the names of virtual devices, so this
//! only reports which microphone other programs have to select.
use std::sync::mpsc::{channel, Receiver};
pub fn start(_: bool) -> Receiver<Result<&'static str, String>> {
    let (tx, rx) = channel();
    let outputs = crate::audio::devices(false);
    let name = crate::devices::cable(&outputs).cloned();
    let _ = tx.send(
        name.map(|n| &*n.leak())
            .ok_or_else(|| "Perangkat BlackHole tidak ditemukan".into()),
    );
    rx
}
pub fn command_line() -> Option<i32> {
    None
}
