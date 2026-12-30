//! Recognises virtual audio cables by their device names.
pub const STEREO: &str = "CABLE Input";
pub const MULTI: &str = "CABLE In 16ch";
pub const LINE: &str = "Line VoiceRust";
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const LINE_MULTI: &str = "Line VoiceRust 16ch";
pub const DRIVER: &str = "VB-Audio Virtual Cable";
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const CABLE_MIC: &str = "CABLE Output";
/// The usual cable on macOS. Both of its ends have the same name.
pub const BLACKHOLE: &str = "BlackHole 2ch";
#[derive(Debug, PartialEq)]
pub struct Setup {
    pub input: String,
    pub output: String,
    pub monitor: Option<String>,
}
/// The playback side of VB-CABLE or BlackHole. Other programs record from the
/// other end, for example "CABLE Output".
pub fn cable(outputs: &[String]) -> Option<&String> {
    outputs
        .iter()
        .find(|n| matches_endpoint(n, LINE))
        .or_else(|| outputs.iter().find(|n| matches_endpoint(n, STEREO)))
        .or_else(|| outputs.iter().find(|n| n.starts_with("CABLE Input")))
        .or_else(|| outputs.iter().find(|n| *n == BLACKHOLE))
        .or_else(|| outputs.iter().find(|n| n.starts_with("BlackHole ")))
        .or_else(|| outputs.iter().find(|n| *n == "VB-Cable"))
}
fn matches_endpoint(name: &str, label: &str) -> bool {
    name.eq_ignore_ascii_case(label)
        || name
            .strip_suffix(")")
            .and_then(|n| n.rsplit_once(" ("))
            .is_some_and(|(l, d)| l.eq_ignore_ascii_case(label) && d.eq_ignore_ascii_case(DRIVER))
}
/// Either name can be cached while Windows publishes the new playback label.
pub fn same_stereo_line(old: &str, current: &str) -> bool {
    (matches_endpoint(old, STEREO) && matches_endpoint(current, LINE))
        || (matches_endpoint(old, LINE) && matches_endpoint(current, STEREO))
}
pub fn needs_line_names(outputs: &[String]) -> bool {
    outputs
        .iter()
        .any(|n| matches_endpoint(n, STEREO) || matches_endpoint(n, MULTI))
}
pub fn is_virtual(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "virtual",
        "vb-audio",
        "voicemeeter",
        "cable in",
        "cable output",
        "line voicerust",
        "blackhole",
        "vb-cable",
        "soundflower",
        "zoomaudiodevice",
        "microsoft teams audio",
    ]
    .iter()
    .any(|k| n.contains(k))
}
/// True when both names are ends of the same cable, which would feed back.
pub fn loops(input: &str, output: &str) -> bool {
    // macOS names have no driver in brackets and are the same at both ends.
    let driver = |n: &str| n[n.find('(').unwrap_or(0)..].to_lowercase();
    is_virtual(input) && is_virtual(output) && driver(input) == driver(output)
}
/// The wished device if it is a real one, otherwise headphones, otherwise any real one.
pub fn real(list: &[String], wish: Option<&str>) -> Option<String> {
    let list: Vec<_> = list.iter().filter(|n| !is_virtual(n)).collect();
    let head = |n: &&&String| {
        let n = n.to_lowercase();
        ["headphone", "headset", "airpods"]
            .iter()
            .any(|k| n.contains(k))
    };
    list.iter()
        .find(|n| Some(n.as_str()) == wish)
        .or_else(|| list.iter().find(head))
        .or(list.first())
        .map(|n| n.to_string())
}
/// Settings for VB-CABLE. Real devices are stored by name, because installing a
/// cable can turn it into the Windows default.
pub fn plan(
    inputs: &[String],
    outputs: &[String],
    input: Option<&str>,
    output: Option<&str>,
) -> Option<Setup> {
    Some(Setup {
        output: cable(outputs)?.clone(),
        input: real(inputs, input)?,
        monitor: real(outputs, output),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    const IN: [&str; 3] = [
        "CABLE Output (VB-Audio Virtual Cable)",
        "Microphone (Other Virtual Audio Device (WDM))",
        "Microphone (USB AUDIO DEVICE)",
    ];
    const OUT: [&str; 5] = [
        "CABLE In 16ch (VB-Audio Virtual Cable)",
        "CABLE Input (VB-Audio Virtual Cable)",
        "Line (Other Virtual Audio Device (WDM))",
        "Speakers (2- Realtek(R) Audio)",
        "Headphones (USB AUDIO DEVICE)",
    ];
    fn list(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn finds_the_stereo_cable() {
        assert_eq!(cable(&list(&OUT)).unwrap(), OUT[1]);
        assert_eq!(cable(&list(&OUT[2..])), None);
    }
    #[test]
    fn plan_avoids_a_cable_that_became_the_default() {
        let got = plan(&list(&IN), &list(&OUT), Some(IN[0]), Some(OUT[1])).unwrap();
        assert_eq!(got.output, OUT[1]);
        assert_eq!(got.input, IN[2]);
        assert_eq!(got.monitor.as_deref(), Some(OUT[4]));
        assert!(!loops(&got.input, &got.output));
    }
    #[test]
    fn plan_keeps_real_defaults() {
        let got = plan(&list(&IN), &list(&OUT), Some(IN[2]), Some(OUT[3])).unwrap();
        assert_eq!(got.input, IN[2]);
        assert_eq!(got.monitor.as_deref(), Some(OUT[3]));
        assert_eq!(plan(&list(&IN), &list(&OUT[2..]), None, None), None);
        assert_eq!(plan(&list(&IN[..2]), &list(&OUT), None, None), None);
    }
    #[test]
    fn a_renamed_microphone_is_still_the_cable() {
        let renamed = "VoiceRust (VB-Audio Virtual Cable)";
        assert!(is_virtual(renamed) && loops(renamed, OUT[1]));
        let got = plan(&list(&[renamed, IN[2]]), &list(&OUT), Some(renamed), None).unwrap();
        assert_eq!(got.input, IN[2]);
    }
    #[test]
    fn blackhole_is_the_cable_on_a_mac() {
        let mics = list(&["AirPods Pro", "BlackHole 2ch", "MacBook Air Microphone"]);
        let outs = list(&["LG Display", "BlackHole 16ch", "BlackHole 2ch", "AirPods Pro"]);
        assert_eq!(cable(&outs).unwrap(), BLACKHOLE);
        assert_eq!(cable(&outs[..2]).unwrap(), "BlackHole 16ch");
        let got = plan(&mics, &outs, Some(BLACKHOLE), Some(BLACKHOLE)).unwrap();
        assert_eq!(got.input, "AirPods Pro");
        assert_eq!(got.monitor.as_deref(), Some("AirPods Pro"));
        assert!(loops(BLACKHOLE, BLACKHOLE));
        assert!(!loops("AirPods Pro", "AirPods Pro"));
        assert!(!loops("ZoomAudioDevice", BLACKHOLE));
        assert!(!needs_line_names(&outs));
    }
    #[test]
    fn only_ends_of_one_cable_feed_back() {
        assert!(loops(IN[0], OUT[1]));
        assert!(loops(IN[1], OUT[2]));
        assert!(!loops(IN[1], OUT[1]));
        assert!(!loops(IN[2], OUT[4]));
    }
}

#[test]
fn recognizes_renamed_playback_without_using_multichannel() {
    let multi = format!("{LINE_MULTI} ({DRIVER})");
    let stereo = format!("{LINE} ({DRIVER})");
    assert!(cable(std::slice::from_ref(&multi)).is_none());
    assert!(same_stereo_line(&format!("{STEREO} ({DRIVER})"), &stereo));
    assert!(!same_stereo_line(&format!("{STEREO} ({DRIVER})"), &multi));
    let outputs = vec![multi, stereo.clone(), "Headphones".into()];
    assert_eq!(cable(&outputs), Some(&stereo));
    assert!(!needs_line_names(&outputs));
    assert!(needs_line_names(&[
        format!("{MULTI} ({DRIVER})"),
        stereo.clone()
    ]));
    assert!(loops("VoiceRust (VB-Audio Virtual Cable)", &stereo));
    assert_eq!(real(&outputs, None).as_deref(), Some("Headphones"));
}
