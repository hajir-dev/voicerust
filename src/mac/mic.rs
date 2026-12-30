//! Microphone permission. Without it macOS records silence and reports no error.
use block2::RcBlock;
use objc2::{class, msg_send, runtime::Bool};
use objc2_foundation::NSString;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    static AVMediaTypeAudio: &'static NSString;
}
static GRANTED: AtomicBool = AtomicBool::new(false);
pub const ASKING: &str = "Izinkan akses mikrofon pada dialog macOS";
pub const DENIED: &str =
    "Akses mikrofon ditolak. Izinkan di System Settings → Privacy & Security → Microphone.";
/// Asks once. The answer arrives later and shows up in `granted`.
pub fn check() -> Result<(), &'static str> {
    unsafe {
        let device = class!(AVCaptureDevice);
        let status: isize = msg_send![device, authorizationStatusForMediaType: AVMediaTypeAudio];
        match status {
            0 => {
                let done = RcBlock::new(|ok: Bool| GRANTED.store(ok.as_bool(), Relaxed));
                let _: () = msg_send![
                    device,
                    requestAccessForMediaType: AVMediaTypeAudio,
                    completionHandler: &*done
                ];
                Err(ASKING)
            }
            1 | 2 => Err(DENIED),
            _ => Ok(()),
        }
    }
}
/// True once after the user has allowed the microphone.
pub fn granted() -> bool {
    GRANTED.swap(false, Relaxed)
}
