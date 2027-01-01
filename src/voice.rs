//! Voices made by the user: what they store and what every control means.
//! `rack` turns them into sound.
use crate::hotkey::Key;
use serde::{Deserialize, Deserializer, Serialize};
/// Effects in one voice.
pub const MAX_BLOCKS: usize = 15;
/// Controls of one effect.
pub const MAX_PARAMS: usize = 18;
pub const MAX_VOICES: usize = 40;
pub const NAME_LENGTH: usize = 24;
/// Larger files cannot be a voice.
pub const FILE_LIMIT: u64 = 64 * 1024;
pub const FILE_TYPE: &str = "vrvoice";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    Percent,
    Db,
    Hertz,
    Ms,
    Seconds,
    Semitones,
    Cents,
    Ratio,
    Plain,
    /// One of several named choices. The value is its position.
    Pick(&'static [(&'static str, &'static str)]),
}
#[derive(Debug)]
pub struct Param {
    pub en: &'static str,
    pub id: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: Unit,
    /// The smallest change that is offered.
    pub step: f32,
    /// Equal distances multiply the value, as ears expect for pitch and time.
    log: bool,
}
impl Param {
    pub fn place(&self, value: f32) -> f32 {
        let v = value.clamp(self.min, self.max);
        if self.log {
            (v / self.min).ln() / (self.max / self.min).ln()
        } else {
            (v - self.min) / (self.max - self.min)
        }
    }
    /// The value at a place between 0 and 1.
    pub fn at(&self, place: f32) -> f32 {
        let place = place.clamp(0., 1.);
        self.fit(if self.log {
            self.min * (self.max / self.min).powf(place)
        } else {
            self.min + (self.max - self.min) * place
        })
    }
    /// The next value in one direction, for fine changes.
    pub fn nudge(&self, value: f32, steps: i32) -> f32 {
        let step = if self.log {
            (value * 0.01).max(self.step)
        } else {
            self.step
        };
        self.fit(value + step * steps as f32)
    }
    pub fn fit(&self, value: f32) -> f32 {
        if !value.is_finite() {
            return self.default;
        }
        // Dividing by a whole number gives the same number that a file would.
        let fitted = if self.step < 1. {
            let parts = (1. / self.step).round();
            (value * parts).round() / parts
        } else {
            (value / self.step).round() * self.step
        };
        fitted.clamp(self.min, self.max)
    }
    pub fn show(&self, v: f32) -> String {
        let signed = self.min < 0. && self.max > 0.;
        let plus = if signed && v > 0. { "+" } else { "" };
        match self.unit {
            Unit::Percent => format!("{plus}{v:.0}%"),
            Unit::Db => format!("{plus}{v:.1} dB"),
            Unit::Hertz if v >= 1000. => format!("{:.2} kHz", v / 1000.),
            Unit::Hertz if v < 20. => format!("{v:.2} Hz"),
            Unit::Hertz => format!("{v:.0} Hz"),
            Unit::Ms if v < 10. => format!("{v:.1} ms"),
            Unit::Ms => format!("{v:.0} ms"),
            Unit::Seconds => format!("{v:.1} s"),
            Unit::Semitones => format!("{plus}{v:.1} st"),
            Unit::Cents => format!("{plus}{v:.0} ct"),
            Unit::Ratio => format!("{v:.1} : 1"),
            Unit::Plain if self.step < 1. => format!("{v:.1}"),
            Unit::Plain => format!("{v:.0}"),
            Unit::Pick(names) => names[(v as usize).min(names.len() - 1)].0.into(),
        }
    }
}
const fn param(
    en: &'static str,
    id: &'static str,
    unit: Unit,
    [min, max, default]: [f32; 3],
    step: f32,
    log: bool,
) -> Param {
    Param {
        en,
        id,
        min,
        max,
        default,
        unit,
        step,
        log,
    }
}
const fn percent(en: &'static str, id: &'static str, default: f32) -> Param {
    param(en, id, Unit::Percent, [0., 100., default], 1., false)
}
const fn db(en: &'static str, id: &'static str, range: [f32; 3]) -> Param {
    param(en, id, Unit::Db, range, 0.5, false)
}
const fn hz(en: &'static str, id: &'static str, range: [f32; 3]) -> Param {
    param(en, id, Unit::Hertz, range, 1., true)
}
/// Slow movements, far below audible frequencies.
const fn pace(en: &'static str, id: &'static str, range: [f32; 3]) -> Param {
    param(en, id, Unit::Hertz, range, 0.01, true)
}
const fn ms(en: &'static str, id: &'static str, range: [f32; 3]) -> Param {
    param(en, id, Unit::Ms, range, 0.1, true)
}
const fn pick(
    en: &'static str,
    id: &'static str,
    names: &'static [(&'static str, &'static str)],
    default: f32,
) -> Param {
    param(
        en,
        id,
        Unit::Pick(names),
        [0., (names.len() - 1) as f32, default],
        1.,
        false,
    )
}
const MIX: Param = percent("Mix", "Campuran", 100.);
const HALF: Param = percent("Mix", "Campuran", 50.);
const WAVES: &[(&str, &str)] = &[
    ("Sine", "Sinus"),
    ("Triangle", "Segitiga"),
    ("Square", "Kotak"),
    ("Saw", "Gergaji"),
    ("Random", "Acak"),
];
const KEYS: &[(&str, &str)] = &[
    ("C", "C"),
    ("C#", "C#"),
    ("D", "D"),
    ("D#", "D#"),
    ("E", "E"),
    ("F", "F"),
    ("F#", "F#"),
    ("G", "G"),
    ("G#", "G#"),
    ("A", "A"),
    ("A#", "A#"),
    ("B", "B"),
];
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Denoise,
    Gate,
    DeEsser,
    Compressor,
    Equalizer,
    Filter,
    Pitch,
    Harmony,
    Distortion,
    Crusher,
    Ring,
    Vocoder,
    Chorus,
    Flanger,
    Phaser,
    Tremolo,
    Vibrato,
    Noise,
    Delay,
    Reverb,
}
pub struct Spec {
    pub name: (&'static str, &'static str),
    pub about: (&'static str, &'static str),
    /// Saved by position, so new ones go at the end.
    pub params: &'static [Param],
}
impl Kind {
    pub const ALL: [Kind; 20] = [
        Kind::Denoise,
        Kind::Gate,
        Kind::DeEsser,
        Kind::Compressor,
        Kind::Equalizer,
        Kind::Filter,
        Kind::Pitch,
        Kind::Harmony,
        Kind::Distortion,
        Kind::Crusher,
        Kind::Ring,
        Kind::Vocoder,
        Kind::Chorus,
        Kind::Flanger,
        Kind::Phaser,
        Kind::Tremolo,
        Kind::Vibrato,
        Kind::Noise,
        Kind::Delay,
        Kind::Reverb,
    ];
    pub fn spec(self) -> &'static Spec {
        match self {
            Kind::Denoise => &Spec {
                name: ("Noise reduction", "Reduksi derau"),
                about: (
                    "Removes fans, hum and hiss. Place it first.",
                    "Menghapus suara kipas, dengung, dan desis. Letakkan paling awal.",
                ),
                params: &const {
                    [
                        percent("Amount", "Kekuatan", 100.),
                        percent("Silence pauses", "Senyapkan jeda", 40.),
                    ]
                },
            },
            Kind::Gate => &Spec {
                name: ("Noise gate", "Gerbang derau"),
                about: (
                    "Closes the microphone while you are quiet.",
                    "Menutup mikrofon selama Anda diam.",
                ),
                params: &const {
                    [
                        db("Threshold", "Ambang", [-80., 0., -45.]),
                        ms("Attack", "Buka", [0.1, 50., 2.]),
                        ms("Hold", "Tahan", [1., 500., 80.]),
                        ms("Release", "Tutup", [5., 1000., 120.]),
                        db("Reduction", "Pengurangan", [0., 80., 60.]),
                    ]
                },
            },
            Kind::DeEsser => &Spec {
                name: ("De-esser", "Penjinak desis"),
                about: (
                    "Softens sharp S sounds.",
                    "Melembutkan bunyi S yang tajam.",
                ),
                params: &const {
                    [
                        hz("Frequency", "Frekuensi", [2500., 12000., 5500.]),
                        db("Threshold", "Ambang", [-60., 0., -34.]),
                        db("Reduction", "Pengurangan", [0., 24., 9.]),
                    ]
                },
            },
            Kind::Compressor => &Spec {
                name: ("Compressor", "Kompresor"),
                about: (
                    "Evens out quiet and loud words.",
                    "Meratakan kata yang pelan dan keras.",
                ),
                params: &const {
                    [
                        db("Threshold", "Ambang", [-60., 0., -24.]),
                        param("Ratio", "Rasio", Unit::Ratio, [1., 20., 3.], 0.1, true),
                        db("Knee", "Lengkung", [0., 24., 6.]),
                        ms("Attack", "Serang", [0.1, 100., 6.]),
                        ms("Release", "Lepas", [10., 1000., 120.]),
                        db("Makeup gain", "Penguatan", [0., 24., 5.]),
                        MIX,
                    ]
                },
            },
            Kind::Equalizer => &Spec {
                name: ("Equalizer", "Ekualiser"),
                about: (
                    "Six bands with low and high cut.",
                    "Enam pita dengan pemotong rendah dan tinggi.",
                ),
                params: &const {
                    const fn q(en: &'static str, id: &'static str) -> Param {
                        param(en, id, Unit::Plain, [0.3, 12., 1.], 0.1, true)
                    }
                    const fn gain(en: &'static str, id: &'static str) -> Param {
                        db(en, id, [-18., 18., 0.])
                    }
                    [
                        hz("Low cut", "Potong rendah", [20., 2000., 20.]),
                        hz("Low shelf", "Rak rendah", [40., 800., 140.]),
                        gain("Low gain", "Gain rendah"),
                        hz("Band 1", "Pita 1", [60., 2000., 300.]),
                        gain("Gain 1", "Gain 1"),
                        q("Width 1 (Q)", "Lebar 1 (Q)"),
                        hz("Band 2", "Pita 2", [150., 6000., 900.]),
                        gain("Gain 2", "Gain 2"),
                        q("Width 2 (Q)", "Lebar 2 (Q)"),
                        hz("Band 3", "Pita 3", [400., 12000., 2500.]),
                        gain("Gain 3", "Gain 3"),
                        q("Width 3 (Q)", "Lebar 3 (Q)"),
                        hz("Band 4", "Pita 4", [1000., 16000., 5500.]),
                        gain("Gain 4", "Gain 4"),
                        q("Width 4 (Q)", "Lebar 4 (Q)"),
                        hz("High shelf", "Rak tinggi", [1500., 16000., 8000.]),
                        gain("High gain", "Gain tinggi"),
                        hz("High cut", "Potong tinggi", [800., 20000., 20000.]),
                    ]
                },
            },
            Kind::Filter => &Spec {
                name: ("Filter", "Filter"),
                about: (
                    "A resonant filter that can move by itself or with your voice.",
                    "Filter beresonansi yang bergerak sendiri atau mengikuti suara.",
                ),
                params: &const {
                    [
                        pick(
                            "Type",
                            "Jenis",
                            &[
                                ("Low pass", "Lolos rendah"),
                                ("High pass", "Lolos tinggi"),
                                ("Band pass", "Lolos pita"),
                                ("Notch", "Takik"),
                            ],
                            0.,
                        ),
                        hz("Cutoff", "Batas", [40., 16000., 1400.]),
                        percent("Resonance", "Resonansi", 25.),
                        pick("Slope", "Kecuraman", &[("12 dB", "12 dB"), ("24 dB", "24 dB")], 0.),
                        pace("LFO rate", "Laju LFO", [0.05, 20., 1.]),
                        param(
                            "LFO depth",
                            "Kedalaman LFO",
                            Unit::Semitones,
                            [0., 48., 0.],
                            0.5,
                            false,
                        ),
                        param(
                            "Follow voice",
                            "Ikuti suara",
                            Unit::Semitones,
                            [-48., 48., 0.],
                            0.5,
                            false,
                        ),
                        db("Drive", "Dorongan", [0., 24., 0.]),
                        MIX,
                    ]
                },
            },
            Kind::Pitch => &Spec {
                name: ("Pitch & formant", "Nada & forman"),
                about: (
                    "Changes the note and the size of the speaker separately.",
                    "Mengubah tinggi nada dan ukuran pembicara secara terpisah.",
                ),
                params: &const {
                    [
                        param("Pitch", "Nada", Unit::Semitones, [-24., 24., 0.], 0.1, false),
                        param("Fine", "Halus", Unit::Cents, [-100., 100., 0.], 1., false),
                        param("Formant", "Forman", Unit::Semitones, [-12., 12., 0.], 0.1, false),
                        param("Intonation", "Intonasi", Unit::Percent, [0., 200., 100.], 1., false),
                        hz("Centre note", "Nada tengah", [60., 500., 140.]),
                        pick(
                            "Auto-tune",
                            "Auto-tune",
                            &[
                                ("Off", "Mati"),
                                ("Chromatic", "Kromatik"),
                                ("Major", "Mayor"),
                                ("Minor", "Minor"),
                                ("Pentatonic", "Pentatonik"),
                            ],
                            0.,
                        ),
                        pick("Key", "Kunci", KEYS, 0.),
                        ms("Tune speed", "Laju tune", [1., 400., 20.]),
                        pace("Vibrato rate", "Laju vibrato", [0.1, 14., 5.5]),
                        param("Vibrato depth", "Kedalaman vibrato", Unit::Cents, [0., 300., 0.], 1., false),
                        percent("Roughness", "Serak", 0.),
                        MIX,
                    ]
                },
            },
            Kind::Harmony => &Spec {
                name: ("Harmony", "Harmoni"),
                about: (
                    "Adds up to three more speakers that talk along with you.",
                    "Menambah hingga tiga pembicara yang ikut berbicara.",
                ),
                params: &const {
                    const fn note(en: &'static str, id: &'static str, default: f32) -> Param {
                        param(en, id, Unit::Semitones, [-24., 24., default], 0.5, false)
                    }
                    const fn size(en: &'static str, id: &'static str) -> Param {
                        param(en, id, Unit::Semitones, [-12., 12., 0.], 0.1, false)
                    }
                    [
                        note("Pitch 1", "Nada 1", -12.),
                        size("Formant 1", "Forman 1"),
                        percent("Level 1", "Volume 1", 70.),
                        note("Pitch 2", "Nada 2", 7.),
                        size("Formant 2", "Forman 2"),
                        percent("Level 2", "Volume 2", 0.),
                        note("Pitch 3", "Nada 3", 12.),
                        size("Formant 3", "Forman 3"),
                        percent("Level 3", "Volume 3", 0.),
                        param("Drift", "Geseran", Unit::Cents, [0., 60., 8.], 1., false),
                        percent("Your voice", "Suara Anda", 80.),
                    ]
                },
            },
            Kind::Distortion => &Spec {
                name: ("Distortion", "Distorsi"),
                about: (
                    "From warm overdrive to broken speakers.",
                    "Dari overdrive hangat hingga speaker rusak.",
                ),
                params: &const {
                    [
                        pick(
                            "Type",
                            "Jenis",
                            &[
                                ("Soft", "Lembut"),
                                ("Tube", "Tabung"),
                                ("Hard", "Keras"),
                                ("Fold", "Lipat"),
                                ("Fuzz", "Fuzz"),
                            ],
                            0.,
                        ),
                        db("Drive", "Dorongan", [0., 48., 18.]),
                        param("Bias", "Bias", Unit::Percent, [-100., 100., 0.], 1., false),
                        hz("Low cut", "Potong rendah", [20., 2000., 90.]),
                        hz("High cut", "Potong tinggi", [500., 20000., 7000.]),
                        db("Output", "Keluaran", [-24., 12., -6.]),
                        MIX,
                    ]
                },
            },
            Kind::Crusher => &Spec {
                name: ("Bit crusher", "Bit crusher"),
                about: (
                    "Old games, toys and bad connections.",
                    "Gim lawas, mainan, dan koneksi buruk.",
                ),
                params: &const {
                    [
                        param("Bits", "Bit", Unit::Plain, [1., 16., 8.], 0.1, false),
                        hz("Sample rate", "Laju sampel", [400., 48000., 8000.]),
                        percent("Jitter", "Getaran", 0.),
                        percent("Dropouts", "Putus-putus", 0.),
                        MIX,
                    ]
                },
            },
            Kind::Ring => &Spec {
                name: ("Ring modulator", "Modulator cincin"),
                about: (
                    "Metallic robots and aliens.",
                    "Robot dan alien bernada logam.",
                ),
                params: &const {
                    [
                        hz("Frequency", "Frekuensi", [1., 4000., 60.]),
                        pick("Wave", "Gelombang", WAVES.split_at(4).0, 0.),
                        pace("LFO rate", "Laju LFO", [0.05, 20., 2.]),
                        percent("LFO depth", "Kedalaman LFO", 0.),
                        MIX,
                    ]
                },
            },
            Kind::Vocoder => &Spec {
                name: ("Vocoder", "Vocoder"),
                about: (
                    "Lets a synthesizer speak your words.",
                    "Membuat synthesizer mengucapkan kata-kata Anda.",
                ),
                params: &const {
                    [
                        pick(
                            "Carrier",
                            "Pembawa",
                            &[
                                ("Saw", "Gergaji"),
                                ("Pulse", "Pulsa"),
                                ("Power chord", "Akor kuint"),
                                ("Minor chord", "Akor minor"),
                                ("Noise", "Derau"),
                            ],
                            0.,
                        ),
                        hz("Note", "Nada", [40., 800., 110.]),
                        param("Detune", "Selisih nada", Unit::Cents, [0., 60., 10.], 1., false),
                        percent("Breath", "Napas", 12.),
                        param("Bands", "Jumlah pita", Unit::Plain, [4., 32., 18.], 1., false),
                        param("Formant", "Forman", Unit::Semitones, [-12., 12., 0.], 0.1, false),
                        ms("Attack", "Serang", [1., 60., 4.]),
                        ms("Release", "Lepas", [5., 500., 25.]),
                        MIX,
                    ]
                },
            },
            Kind::Chorus => &Spec {
                name: ("Chorus", "Chorus"),
                about: (
                    "Several slightly different copies of you.",
                    "Beberapa salinan suara Anda yang sedikit berbeda.",
                ),
                params: &const {
                    [
                        param("Voices", "Jumlah suara", Unit::Plain, [1., 6., 3.], 1., false),
                        pace("Rate", "Laju", [0.05, 10., 0.8]),
                        ms("Depth", "Kedalaman", [0.1, 12., 3.]),
                        ms("Delay", "Jeda", [3., 40., 14.]),
                        percent("Feedback", "Umpan balik", 0.),
                        HALF,
                    ]
                },
            },
            Kind::Flanger => &Spec {
                name: ("Flanger", "Flanger"),
                about: (
                    "A moving, hollow jet sound.",
                    "Suara jet berongga yang bergerak.",
                ),
                params: &const {
                    [
                        pace("Rate", "Laju", [0.02, 10., 0.3]),
                        percent("Depth", "Kedalaman", 80.),
                        ms("Delay", "Jeda", [0.2, 12., 3.]),
                        param("Feedback", "Umpan balik", Unit::Percent, [-95., 95., 60.], 1., false),
                        HALF,
                    ]
                },
            },
            Kind::Phaser => &Spec {
                name: ("Phaser", "Phaser"),
                about: (
                    "Soft notches that sweep through the voice.",
                    "Takik lembut yang menyapu suara.",
                ),
                params: &const {
                    [
                        pace("Rate", "Laju", [0.02, 10., 0.5]),
                        percent("Depth", "Kedalaman", 70.),
                        hz("Centre", "Tengah", [100., 6000., 900.]),
                        param("Stages", "Tahap", Unit::Plain, [2., 12., 6.], 2., false),
                        param("Feedback", "Umpan balik", Unit::Percent, [-90., 90., 40.], 1., false),
                        HALF,
                    ]
                },
            },
            Kind::Tremolo => &Spec {
                name: ("Tremolo", "Tremolo"),
                about: (
                    "Makes the volume pulse.",
                    "Membuat volume berdenyut.",
                ),
                params: &const {
                    [
                        pace("Rate", "Laju", [0.1, 60., 6.]),
                        percent("Depth", "Kedalaman", 60.),
                        pick("Wave", "Gelombang", WAVES, 0.),
                    ]
                },
            },
            Kind::Vibrato => &Spec {
                name: ("Vibrato", "Vibrato"),
                about: (
                    "Bends the pitch up and down.",
                    "Menekuk nada naik dan turun.",
                ),
                params: &const {
                    [
                        pace("Rate", "Laju", [0.1, 15., 5.]),
                        param("Depth", "Kedalaman", Unit::Cents, [0., 300., 40.], 1., false),
                        pick("Wave", "Gelombang", &[("Sine", "Sinus"), ("Random", "Acak")], 0.),
                        MIX,
                    ]
                },
            },
            Kind::Noise => &Spec {
                name: ("Breath & noise", "Napas & derau"),
                about: (
                    "Adds air, static or crackle.",
                    "Menambah napas, statis, atau gemeresik.",
                ),
                params: &const {
                    [
                        db("Level", "Volume", [-60., 0., -18.]),
                        percent("Follow voice", "Ikuti suara", 100.),
                        pick(
                            "Colour",
                            "Warna",
                            &[("White", "Putih"), ("Pink", "Merah muda"), ("Brown", "Cokelat")],
                            0.,
                        ),
                        hz("Low cut", "Potong rendah", [20., 8000., 800.]),
                        hz("High cut", "Potong tinggi", [500., 20000., 9000.]),
                        percent("Crackle", "Gemeresik", 0.),
                    ]
                },
            },
            Kind::Delay => &Spec {
                name: ("Echo", "Gema ulang"),
                about: (
                    "Repeats your words.",
                    "Mengulang kata-kata Anda.",
                ),
                params: &const {
                    [
                        ms("Time", "Waktu", [10., 1500., 260.]),
                        percent("Feedback", "Pengulangan", 35.),
                        hz("Low cut", "Potong rendah", [20., 2000., 120.]),
                        hz("High cut", "Potong tinggi", [500., 20000., 5000.]),
                        percent("Wobble", "Goyangan", 0.),
                        percent("Duck while talking", "Redam saat bicara", 0.),
                        percent("Mix", "Campuran", 30.),
                    ]
                },
            },
            Kind::Reverb => &Spec {
                name: ("Reverb", "Gema ruang"),
                about: (
                    "Places you in a room, a hall or a cave.",
                    "Menempatkan Anda di kamar, aula, atau gua.",
                ),
                params: &const {
                    [
                        ms("Pre-delay", "Jeda awal", [0.5, 200., 10.]),
                        param("Size", "Ukuran", Unit::Percent, [20., 200., 100.], 1., false),
                        param("Decay", "Lama gema", Unit::Seconds, [0.1, 15., 1.8], 0.1, true),
                        hz("Damping", "Peredaman", [500., 16000., 5000.]),
                        hz("Low cut", "Potong rendah", [20., 1000., 120.]),
                        percent("Movement", "Gerakan", 20.),
                        percent("Mix", "Campuran", 30.),
                    ]
                },
            },
        }
    }
    pub fn params(self) -> &'static [Param] {
        self.spec().params
    }
    fn defaults(self) -> Vec<f32> {
        self.params().iter().map(|p| p.default).collect()
    }
}
fn yes() -> bool {
    true
}
/// One effect of a voice.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Block {
    pub kind: Kind,
    #[serde(default = "yes")]
    pub on: bool,
    #[serde(default)]
    pub values: Vec<f32>,
}
impl Block {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            on: true,
            values: kind.defaults(),
        }
    }
    /// Sets some controls by position and keeps the others at their default.
    fn with(kind: Kind, on: bool, changes: &[(usize, f32)]) -> Self {
        let mut block = Self::new(kind);
        block.on = on;
        for &(i, v) in changes {
            block.values[i] = kind.params()[i].fit(v);
        }
        block
    }
    fn normalize(&mut self) {
        let params = self.kind.params();
        self.values.truncate(params.len());
        for (i, p) in params.iter().enumerate() {
            match self.values.get_mut(i) {
                Some(v) => *v = p.fit(*v),
                None => self.values.push(p.default),
            }
        }
    }
}

pub struct Macro {
    pub name: (&'static str, &'static str),
    /// What the two ends mean.
    pub ends: (&'static str, &'static str),
    pub min: i32,
}
/// The two kinds of sliders in the simple editor.
static BOTH: Param = param("", "", Unit::Percent, [-100., 100., 0.], 1., false);
static ONE: Param = percent("", "", 0.);
impl Macro {
    pub fn param(&self) -> &'static Param {
        if self.min < 0 {
            &BOTH
        } else {
            &ONE
        }
    }
}
pub const MACROS: [Macro; 10] = [
    Macro {
        name: ("Pitch", "Nada"),
        ends: ("low – high", "rendah – tinggi"),
        min: -100,
    },
    Macro {
        name: ("Body size", "Ukuran tubuh"),
        ends: ("large – small", "besar – kecil"),
        min: -100,
    },
    Macro {
        name: ("Tone", "Warna suara"),
        ends: ("dark – bright", "gelap – terang"),
        min: -100,
    },
    Macro {
        name: ("Robot", "Robot"),
        ends: ("human – machine", "manusia – mesin"),
        min: 0,
    },
    Macro {
        name: ("Growl", "Geraman"),
        ends: ("smooth – rough", "halus – kasar"),
        min: 0,
    },
    Macro {
        name: ("Radio", "Radio"),
        ends: ("clear – walkie-talkie", "jernih – walkie-talkie"),
        min: 0,
    },
    Macro {
        name: ("Wobble", "Getaran"),
        ends: ("steady – shaky", "stabil – bergetar"),
        min: 0,
    },
    Macro {
        name: ("Breath", "Napas"),
        ends: ("full – whisper", "penuh – berbisik"),
        min: 0,
    },
    Macro {
        name: ("Echo", "Gema ulang"),
        ends: ("none – canyon", "tanpa – ngarai"),
        min: 0,
    },
    Macro {
        name: ("Room", "Ruangan"),
        ends: ("close – cathedral", "dekat – katedral"),
        min: 0,
    },
];
/// Starting points: name, picture and the macros in order.
pub const PRESETS: [((&str, &str), usize, [i32; 10]); 10] = [
    (("Neutral", "Netral"), 0, [0; 10]),
    (("Deeper", "Lebih berat"), 4, [-30, -35, -10, 0, 0, 0, 0, 0, 0, 0]),
    (("Higher", "Lebih tinggi"), 5, [40, 40, 15, 0, 0, 0, 0, 0, 0, 0]),
    (("Giant", "Raksasa"), 7, [-60, -85, -20, 0, 20, 0, 0, 0, 0, 25]),
    (("Tiny", "Mungil"), 8, [80, 90, 20, 0, 0, 0, 10, 0, 0, 0]),
    (("Android", "Android"), 13, [0, 0, 20, 85, 0, 0, 0, 0, 0, 10]),
    (("Pilot", "Pilot"), 2, [0, 0, 0, 0, 15, 80, 0, 0, 0, 0]),
    (("Ghost", "Hantu"), 12, [15, 25, 10, 0, 0, 0, 30, 75, 25, 80]),
    (("Alien", "Alien"), 11, [30, -50, 10, 35, 0, 0, 75, 0, 15, 15]),
    (("Demon", "Iblis"), 6, [-65, -60, -10, 0, 75, 0, 10, 10, 10, 35]),
];
/// Everything the simple editor offers.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Simple {
    pub macros: [i32; MACROS.len()],
    /// Removes the noise of the microphone first.
    pub clean: bool,
}
impl Default for Simple {
    fn default() -> Self {
        Self {
            macros: PRESETS[0].2,
            clean: false,
        }
    }
}
impl Simple {
    /// Always the same effects in the same order. Those without a job are off, so
    /// moving a slider never has to rebuild anything.
    fn all(&self) -> Vec<Block> {
        let m = self.macros.map(|v| v as f32 / 100.);
        let [pitch, size, tone, robot, growl, radio, wobble, breath, echo, room] = m;
        let notes = pitch * 12.;
        vec![
            Block::with(Kind::Denoise, self.clean, &[]),
            Block::with(
                Kind::Pitch,
                [pitch, size, robot, growl, wobble].iter().any(|v| *v != 0.),
                &[
                    (0, notes),
                    (2, size * 8.),
                    (3, 100. * (1. - robot)),
                    (9, wobble * 110.),
                    (10, growl * 45.),
                ],
            ),
            Block::with(
                Kind::Vocoder,
                robot > 0.,
                &[
                    (1, 110. * 2f32.powf(notes / 12.)),
                    (5, size * 8.),
                    (8, robot * 85.),
                ],
            ),
            Block::with(
                Kind::Distortion,
                growl > 0.,
                &[
                    (0, 1.),
                    (1, 6. + growl * 26.),
                    (4, 5500.),
                    (5, -4. - growl * 7.),
                    (6, growl * 75.),
                ],
            ),
            Block::with(
                Kind::Noise,
                breath > 0.,
                &[(0, -26. + breath * 24.), (3, 1200.)],
            ),
            Block::with(
                Kind::Equalizer,
                tone != 0. || radio > 0. || breath > 0.,
                &[
                    (0, 20. * 22f32.powf(radio)),
                    // A whisper has little left of the deep vocal tone.
                    (2, -tone * 9. - breath * 14.),
                    (4, -breath * 9.),
                    (9, 1800.),
                    (10, radio * 7.),
                    (16, tone * 10.),
                    (17, 20000. * 0.14f32.powf(radio)),
                ],
            ),
            Block::with(
                Kind::Crusher,
                radio > 0.5,
                &[(0, 9.), (1, 11000.), (4, (radio - 0.5) * 120.)],
            ),
            Block::with(Kind::Tremolo, wobble > 0., &[(0, 7.), (1, wobble * 50.)]),
            Block::with(
                Kind::Delay,
                echo > 0.,
                &[(0, 140. + echo * 260.), (1, 10. + echo * 55.), (6, echo * 45.)],
            ),
            Block::with(
                Kind::Reverb,
                room > 0.,
                &[
                    (1, 50. + room * 120.),
                    (2, 0.4 + room * room * 5.),
                    (6, room * 50.),
                ],
            ),
        ]
    }
}
/// Skips entries that this version does not know instead of losing all of them.
pub fn lenient<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(all
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect())
}
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Voice {
    /// Also recognises voice files, which must have a name and `simple`.
    pub name: String,
    pub simple: Simple,
    /// Stays the same while the voice is renamed or moved.
    #[serde(default)]
    pub id: u32,
    /// Position in the pictures of the built-in effects.
    #[serde(default)]
    pub icon: usize,
    #[serde(default)]
    pub star: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    /// Which of the two editors makes the sound.
    #[serde(default)]
    pub advanced: bool,
    /// The effects of the advanced editor. Empty until it was opened.
    #[serde(default, deserialize_with = "lenient")]
    pub chain: Vec<Block>,
    /// The chain no longer follows the simple editor.
    #[serde(default)]
    pub edited: bool,
    /// In decibels.
    #[serde(default)]
    pub gain: f32,
}
pub const GAIN: Param = db("Voice volume", "Volume suara", [-24., 24., 0.]);
impl Voice {
    pub fn new(name: String, id: u32) -> Self {
        Self {
            name,
            simple: Simple::default(),
            id,
            icon: 0,
            star: false,
            key: None,
            advanced: false,
            chain: vec![],
            edited: false,
            gain: 0.,
        }
    }
    /// The effects that make the sound, including those that are off.
    pub fn blocks(&self) -> Vec<Block> {
        if self.advanced {
            self.chain.clone()
        } else {
            self.simple.all()
        }
    }
    /// Opens the advanced editor. Its own changes are never overwritten.
    pub fn go_advanced(&mut self) {
        if !self.edited {
            self.copy_simple();
        }
        self.advanced = true;
    }
    pub fn copy_simple(&mut self) {
        self.chain = self.simple.all();
        self.chain.retain(|b| b.on);
        self.edited = false;
    }
    pub fn normalize(&mut self, icons: usize) {
        self.name = self
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(NAME_LENGTH)
            .collect::<String>()
            .trim()
            .into();
        if self.name.is_empty() {
            self.name = "Voice".into();
        }
        self.icon = self.icon.min(icons - 1);
        self.key = self.key.filter(|k| k.check().is_ok());
        self.gain = GAIN.fit(self.gain);
        for (v, m) in self.simple.macros.iter_mut().zip(&MACROS) {
            *v = (*v).clamp(m.min, 100);
        }
        self.chain.truncate(MAX_BLOCKS);
        self.chain.iter_mut().for_each(Block::normalize);
    }
    pub fn read(bytes: &[u8], icons: usize) -> Option<Self> {
        let mut voice: Self = serde_json::from_slice(bytes).ok()?;
        voice.key = None;
        voice.star = false;
        voice.normalize(icons);
        Some(voice)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_are_well_formed() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            assert!(!spec.params.is_empty() && spec.params.len() <= MAX_PARAMS);
            for p in spec.params {
                assert!(p.min < p.max && (p.min..=p.max).contains(&p.default), "{}", p.en);
                assert!(!p.log || p.min > 0., "{}", p.en);
                assert_eq!(p.fit(p.default), p.default, "{}", p.en);
                for v in [p.min, p.default, p.max] {
                    let back = p.at(p.place(v));
                    assert!((back - v).abs() <= p.step.max(v.abs() * 0.01), "{} {v} {back}", p.en);
                    assert!(!p.show(v).is_empty());
                }
                assert!(p.nudge(p.min, 1) > p.min && p.nudge(p.max, -1) < p.max, "{}", p.en);
                assert_eq!(p.fit(f32::NAN), p.default);
            }
        }
    }
    #[test]
    fn simple_opens_as_an_editable_chain() {
        let mut v = Voice::new("A".into(), 1);
        v.go_advanced();
        assert!(v.advanced && v.chain.is_empty());
        v.advanced = false;
        v.simple.macros[0] = -50;
        v.simple.macros[9] = 60;
        let heard: Vec<_> = v.blocks().into_iter().filter(|b| b.on).collect();
        v.go_advanced();
        assert_eq!(v.chain, heard);
        assert_eq!(v.chain[0].values[0], -6.);
        v.chain[0].values[0] = 3.;
        v.edited = true;
        v.advanced = false;
        v.go_advanced();
        assert_eq!(v.chain[0].values[0], 3., "own changes were lost");
        v.copy_simple();
        assert_eq!(v.chain[0].values[0], -6.);
    }
    #[test]
    fn every_preset_fits() {
        for (_, icon, macros) in PRESETS {
            let simple = Simple { macros, clean: true };
            let mut v = Voice::new("A".into(), 1);
            v.simple = simple.clone();
            v.icon = icon;
            v.go_advanced();
            let before = v.clone();
            v.normalize(15);
            assert_eq!(v, before);
            assert!(simple.all().len() <= MAX_BLOCKS);
        }
    }
    #[test]
    fn files_survive_and_damage_is_repaired() {
        let mut v = Voice::new("Kapten".into(), 7);
        v.chain = vec![Block::new(Kind::Pitch), Block::new(Kind::Reverb)];
        v.advanced = true;
        let file = serde_json::to_vec(&v).unwrap();
        assert_eq!(Voice::read(&file, 15).unwrap(), v);
        let odd = br#"{"name":"  \u0007Long name that goes on and on and on","simple":{"macros":[900,0,0,-5,0,0,0,0,0,0]},
            "icon":99,"gain":400,"chain":[{"kind":"future","values":[1]},{"kind":"gate","values":[-500]}]}"#;
        let v = Voice::read(odd, 15).unwrap();
        assert!(v.name.chars().count() <= NAME_LENGTH && !v.name.starts_with(' '));
        assert_eq!((v.icon, v.gain), (14, 24.));
        assert_eq!((v.simple.macros[0], v.simple.macros[3]), (100, 0));
        assert_eq!(v.chain.len(), 1, "an unknown effect is left out");
        assert_eq!(v.chain[0].values, [-80., 2., 80., 120., 60.]);
        for bad in [&b"{}"[..], b"[]", b"", br#"{"name":"x"}"#] {
            assert!(Voice::read(bad, 15).is_none());
        }
    }
}
