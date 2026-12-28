//! The reverbs: how each of them sets up the core in `reverb.rs`.
//!
//! What tells spaces apart is mostly how they begin. In a room the walls answer
//! at once and can be heard one by one, in a hall they answer late, and a plate
//! has none and is dense from the start (D. Griesinger, "Practical Processors and
//! Programs for Digital Reverberation", AES 7th International Conference, 1989).
//!
//! The tone sets where high notes die away twice as fast as low ones. In good concert
//! halls 4 kHz still lasts about 0.7 times as long as the middle does (L. Beranek,
//! "Concert Halls and Opera Houses", 2nd ed., 2004), so half is reached well above
//! that. The defaults stay near this: the tails are clear, and yet darker than the
//! guitar in front of them.

use super::reverb::{MAX_PRE_DELAY_MS, NO_REFLECTIONS, Reverb, Voice};
use super::{log, percent};
use crate::{Descriptor, Kind, ParamSpec, Taper};

const fn pre_delay(max: f32, default: f32) -> ParamSpec {
    ParamSpec {
        id: "pre_delay",
        name: "Pre-Delay",
        unit: "ms",
        min: 0.0,
        max,
        default,
        taper: Taper::Linear,
    }
}

const fn low_cut(hz: f32) -> ParamSpec {
    log("low_cut", "Low Cut", "Hz", [20.0, hz, 800.0])
}

const fn tone(hz: f32) -> ParamSpec {
    log("tone", "Tone", "Hz", [1000.0, hz, 16_000.0])
}

static REVERB_VOICE: Voice = Voice {
    params: &[
        log("decay", "Decay", "s", [0.3, 2.8, 30.0]),
        percent("size", "Size", 100.0, 60.0),
        pre_delay(MAX_PRE_DELAY_MS, 20.0),
        tone(6000.0),
        percent("modulation", "Modulation", 100.0, 35.0),
        // Of the reverb alone: 0 is mono, and above 100 the sides are raised.
        percent("width", "Width", 150.0, 100.0),
        percent("mix", "Mix", 100.0, 32.0),
    ],
    line_ms: [
        38.9, 44.3, 51.1, 58.7, 66.1, 74.9, 82.7, 91.3, 100.9, 110.3, 121.1, 132.7, 144.1, 157.3,
        171.1, 187.3,
    ],
    stage_ms: [13.0, 29.0, 53.0],
    onset: 0.5,
    modulation_ms: 0.6,
    early: NO_REFLECTIONS,
    gain: 1.0,
};

pub(super) const REVERB: Descriptor = Descriptor {
    id: "reverb",
    name: "Reverb",
    kind: Kind::Reverb,
    about: "A room around the guitar, from a small chamber to a cathedral.",
    inspired_by: None,
    params: REVERB_VOICE.params,
    create: |rate| Box::new(Reverb::new(&REVERB_VOICE, rate)),
};

static ROOM_VOICE: Voice = Voice {
    params: &[
        log("decay", "Decay", "s", [0.2, 1.1, 2.5]),
        percent("size", "Size", 100.0, 50.0),
        pre_delay(100.0, 4.0),
        percent("early", "Early", 100.0, 60.0),
        low_cut(110.0),
        tone(7500.0),
        percent("mix", "Mix", 100.0, 42.0),
    ],
    // Some are longer than such a room is wide, for the sake of modes: a loop has as
    // many per hertz as its delays add up to in seconds. A room stops ringing once
    // about three of them overlap everywhere (M. R. Schroeder and H. Kuttruff, "On
    // Frequency Response Curves in Rooms", JASA 34(1), 1962), which takes 1.36 times
    // the decay time. At the default size and decay these reach that.
    line_ms: [
        23.3, 33.1, 45.7, 55.1, 67.3, 77.9, 88.7, 100.3, 110.9, 122.1, 133.7, 144.1, 156.7, 166.9,
        178.3, 189.7,
    ],
    stage_ms: [7.0, 13.0, 23.0],
    onset: 0.38,
    modulation_ms: 0.6,
    early: [
        [
            (4.3, 0.50),
            (9.7, 0.35),
            (13.9, -0.40),
            (19.1, 0.29),
            (24.7, 0.30),
            (31.9, -0.24),
            (38.3, 0.22),
            (47.9, 0.18),
            (58.1, -0.14),
        ],
        [
            (5.1, 0.50),
            (8.3, 0.35),
            (15.7, -0.40),
            (18.1, 0.29),
            (27.1, 0.30),
            (30.1, -0.24),
            (41.9, 0.22),
            (45.7, 0.18),
            (61.3, -0.14),
        ],
    ],
    gain: 1.05,
};

pub(super) const ROOM: Descriptor = Descriptor {
    id: "room",
    name: "Room",
    kind: Kind::Reverb,
    about: "A live room with walls you can hear. Early sets how close they are; keep it short \
            to give a dry guitar some air without washing it out.",
    inspired_by: None,
    params: ROOM_VOICE.params,
    create: |rate| Box::new(Reverb::new(&ROOM_VOICE, rate)),
};

static HALL_VOICE: Voice = Voice {
    params: &[
        log("decay", "Decay", "s", [0.8, 3.4, 15.0]),
        percent("size", "Size", 100.0, 70.0),
        pre_delay(MAX_PRE_DELAY_MS, 30.0),
        low_cut(140.0),
        tone(6500.0),
        percent("modulation", "Modulation", 100.0, 35.0),
        percent("mix", "Mix", 100.0, 30.0),
    ],
    line_ms: [
        47.3, 54.1, 62.9, 71.3, 80.9, 91.7, 101.3, 112.1, 123.7, 135.1, 148.3, 162.7, 176.9, 192.7,
        209.9, 229.3,
    ],
    stage_ms: [23.0, 47.0, 83.0],
    onset: 0.42,
    modulation_ms: 0.8,
    early: [
        [
            (17.9, 0.26),
            (28.7, 0.20),
            (37.1, -0.22),
            (46.3, 0.18),
            (57.7, 0.18),
            (68.9, -0.15),
            (79.9, 0.13),
            (93.1, 0.11),
            (109.1, -0.09),
        ],
        [
            (20.3, 0.26),
            (26.3, 0.20),
            (40.9, -0.22),
            (44.1, 0.18),
            (61.1, 0.18),
            (66.7, -0.15),
            (84.3, 0.13),
            (90.7, 0.11),
            (113.9, -0.09),
        ],
    ],
    gain: 1.0,
};

pub(super) const HALL: Descriptor = Descriptor {
    id: "hall",
    name: "Hall",
    kind: Kind::Reverb,
    about: "A concert hall: the first echoes return late and a long, smooth tail follows. \
            Pre-Delay keeps the notes clear in front of it.",
    inspired_by: None,
    params: HALL_VOICE.params,
    create: |rate| Box::new(Reverb::new(&HALL_VOICE, rate)),
};

static PLATE_VOICE: Voice = Voice {
    params: &[
        log("decay", "Decay", "s", [0.4, 2.2, 8.0]),
        pre_delay(MAX_PRE_DELAY_MS, 8.0),
        low_cut(180.0),
        tone(8000.0),
        percent("modulation", "Modulation", 100.0, 15.0),
        percent("mix", "Mix", 100.0, 35.0),
    ],
    line_ms: [
        31.7, 36.1, 41.9, 47.9, 53.3, 60.1, 66.7, 74.1, 81.1, 89.3, 97.3, 106.7, 115.9, 126.1,
        137.3, 149.9,
    ],
    stage_ms: [5.0, 11.0, 19.0],
    onset: 0.75,
    modulation_ms: 0.5,
    early: NO_REFLECTIONS,
    gain: 1.0,
};

pub(super) const PLATE: Descriptor = Descriptor {
    id: "plate",
    name: "Plate",
    kind: Kind::Reverb,
    about: "A big steel sheet set ringing: bright, dense and there at once. Lovely on leads \
            and arpeggios.",
    inspired_by: None,
    params: PLATE_VOICE.params,
    create: |rate| Box::new(Reverb::new(&PLATE_VOICE, rate)),
};

static SHIMMER_VOICE: Voice = Voice {
    params: &[
        log("decay", "Decay", "s", [1.0, 5.5, 20.0]),
        percent("octave", "Octave", 100.0, 55.0),
        percent("fifth", "Fifth", 100.0, 0.0),
        low_cut(180.0),
        tone(5500.0),
        percent("modulation", "Modulation", 100.0, 45.0),
        percent("mix", "Mix", 100.0, 35.0),
    ],
    line_ms: HALL_VOICE.line_ms,
    stage_ms: [29.0, 59.0, 97.0],
    onset: 0.4,
    modulation_ms: 1.0,
    early: NO_REFLECTIONS,
    gain: 0.9,
};

pub(super) const SHIMMER: Descriptor = Descriptor {
    id: "shimmer",
    name: "Shimmer",
    kind: Kind::Reverb,
    about: "A hall whose tail climbs in octaves, like strings and organ behind the guitar. \
            Add the fifth for a fuller chord. Made for swells and slow songs.",
    inspired_by: None,
    params: SHIMMER_VOICE.params,
    create: |rate| Box::new(Reverb::new(&SHIMMER_VOICE, rate)),
};

static CLOUD_VOICE: Voice = Voice {
    params: &[
        log("decay", "Decay", "s", [2.0, 14.0, 60.0]),
        percent("size", "Bloom", 100.0, 65.0),
        low_cut(180.0),
        tone(5500.0),
        percent("modulation", "Modulation", 100.0, 55.0),
        percent("duck", "Duck", 100.0, 35.0),
        percent("mix", "Mix", 100.0, 40.0),
    ],
    line_ms: [
        67.3, 76.9, 88.7, 99.1, 112.3, 125.9, 139.1, 153.7, 169.3, 185.1, 201.7, 220.3, 239.9,
        260.9, 283.1, 307.9,
    ],
    stage_ms: [83.0, 157.0, 269.0],
    onset: 0.4,
    modulation_ms: 1.8,
    early: NO_REFLECTIONS,
    gain: 0.85,
};

pub(super) const CLOUD: Descriptor = Descriptor {
    id: "cloud",
    name: "Nimbus",
    kind: Kind::Reverb,
    about: "Notes melt into a slow, endless pad. Bloom sets how gently it swells, and Duck \
            holds it back while you play so it fills the gaps.",
    inspired_by: None,
    params: CLOUD_VOICE.params,
    create: |rate| Box::new(Reverb::new(&CLOUD_VOICE, rate)),
};
