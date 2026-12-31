//! Tells amps and cabinets by what their captures are called.

use std::path::Path;

use tonebench_captures::About;
use tonebench_dsp::Kind;

use super::{Amp, Look, Paint, Stomp, cabs};

/// Names of makers and models, the more particular ones first. A name matches
/// whole words; its last word may go on if it is long enough to be meant, or with
/// a number, as in `jcm800`.
const AMPS: &[(Amp, &[&str])] = &[
    (
        Amp::Tweed,
        &[
            "tweed",
            "5e3",
            "5f1",
            "5f2",
            "5f4",
            "5f6",
            "5f6a",
            "5e8",
            "bassman 59",
            "59 bassman",
            "1959 bassman",
        ],
    ),
    (
        Amp::Ivory,
        &[
            "5153", "5150iii", "5150 iii", "5150 3", "evh", "lbx", "lbxii",
        ],
    ),
    (
        Amp::Block,
        &[
            "5150",
            "5152",
            "6505",
            "6534",
            "peavey",
            "invective",
            "jsx",
            "triple xxx",
        ],
    ),
    (
        Amp::Hardwood,
        &[
            "mark i",
            "mark ii",
            "mark iia",
            "mark iib",
            "mark iic",
            "mark iii",
            "mark iv",
            "mark v",
            "mark vii",
            "mark 1",
            "mark 2",
            "mark 3",
            "mark 4",
            "mark 5",
            "mark 7",
            "mkii",
            "mkiii",
            "mkiv",
            "mkv",
            "mk iic",
            "mk iii",
            "mk iv",
            "mk v",
            "iic",
            "jp2c",
            "jp 2c",
            "boogie mark",
        ],
    ),
    (
        Amp::Rectifier,
        &[
            "rectifier",
            "recto",
            "dual rec",
            "dualrec",
            "triple rec",
            "triplerec",
            "mesa",
            "boogie",
            "badlander",
            "roadking",
            "road king",
            "stiletto",
        ],
    ),
    (Amp::Jazz, &["jc", "jazz chorus", "roland"]),
    (
        Amp::Plexi,
        &[
            "british stack",
            "marshall",
            "jcm",
            "jmp",
            "jtm",
            "jvm",
            "dsl",
            "plexi",
            "super lead",
            "superlead",
            "silver jubilee",
            "jubilee",
            "2203",
            "2204",
            "2555",
            "1959",
            "1987",
            "friedman",
            "be100",
            "be 100",
            "dirty shirley",
            "ceriatone",
        ],
    ),
    (
        Amp::Chime,
        &[
            "chime combo",
            "vox",
            "ac30",
            "ac15",
            "ac10",
            "ac4",
            "ac 30",
            "ac 15",
            "ac 10",
            "matchless",
            "dc30",
            "bad cat",
            "badcat",
        ],
    ),
    (
        Amp::Orange,
        &[
            "seventies stack",
            "orange",
            "rockerverb",
            "thunderverb",
            "tiny terror",
            "dark terror",
            "or15",
            "or50",
            "or80",
            "or100",
            "or120",
        ],
    ),
    (
        Amp::Stage,
        &["hiwatt", "dr103", "dr504", "sound city", "reeves"],
    ),
    (
        Amp::Bass,
        &[
            "bass rig",
            "ampeg",
            "svt",
            "b15",
            "b 15",
            "portaflex",
            "v4b",
        ],
    ),
    (Amp::Lead, &["lead stack", "soldano", "slo", "decatone"]),
    (
        Amp::Boutique,
        &[
            "boutique clean",
            "dumble",
            "ods",
            "overdrive special",
            "steel string singer",
            "two rock",
            "tworock",
            "fuchs",
            "bludotone",
            "suhr",
            "carr",
            "morgan",
            "trainwreck",
        ],
    ),
    (
        Amp::Steel,
        &[
            "german stack",
            "engl",
            "powerball",
            "fireball",
            "diezel",
            "vh4",
            "herbert",
            "hagen",
            "bogner",
            "uberschall",
            "ecstasy",
            "shiva",
            "hughes kettner",
            "kettner",
            "triamp",
            "driftwood",
            "revv",
            "fortin",
        ],
    ),
    (
        Amp::Blackface,
        &[
            "fender",
            "blackface",
            "silverface",
            "twin reverb",
            "twin",
            "deluxe reverb",
            "american clean",
            "princeton",
            "vibrolux",
            "vibroverb",
            "bandmaster",
            "showman",
            "bassman",
            "hot rod deluxe",
            "blues junior",
            "champ",
        ],
    ),
];

const PEDALS: &[(Paint, &[&str])] = &[
    (
        Paint::Green,
        &[
            "tube screamer",
            "tubescreamer",
            "screamer",
            "ts808",
            "ts 808",
            "ts9",
            "ts 9",
            "ts10",
            "808",
            "odr",
            "big muff russian",
            "green",
        ],
    ),
    (Paint::Gold, &["klon", "centaur", "ktr", "gold"]),
    (
        Paint::Yellow,
        &["sd1", "sd 1", "od250", "dod 250", "od 250", "od3", "yellow"],
    ),
    (Paint::Orange, &["ds1", "ds 1", "ds2", "orange"]),
    (
        Paint::Blue,
        &[
            "bd2",
            "bd 2",
            "blues driver",
            "bluesbreaker",
            "fuzz face",
            "blue",
        ],
    ),
    (Paint::Red, &["fulltone", "ocd", "red"]),
    (
        Paint::Black,
        &[
            "rat",
            "proco",
            "hm2",
            "hm 2",
            "metal zone",
            "mt2",
            "guv",
            "precision drive",
        ],
    ),
];

/// Words that give away the kind of a pedal. The first kind with a match counts, so
/// a fuzz that is called a distortion is a fuzz.
const STOMPS: &[(Stomp, &[&str])] = &[
    (
        Stomp::Fuzz,
        &[
            "fuzz",
            "muff",
            "tone bender",
            "tonebender",
            "octavia",
            "fz1",
        ],
    ),
    (
        Stomp::Compressor,
        &[
            "compressor",
            "comp",
            "limiter",
            "sustainer",
            "dyna comp",
            "dynacomp",
            "cs3",
            "cs 3",
            "la2a",
            "la 2a",
            "1176",
        ],
    ),
    (Stomp::Wah, &["wah", "crybaby", "cry baby"]),
    (
        Stomp::Distortion,
        &[
            "distortion",
            "rat",
            "proco",
            "ds1",
            "ds 1",
            "ds2",
            "ds 2",
            "hm2",
            "hm 2",
            "mt2",
            "mt 2",
            "metal",
            "guv",
        ],
    ),
    (
        Stomp::Overdrive,
        &[
            "overdrive",
            "screamer",
            "tubescreamer",
            "ts9",
            "ts 9",
            "ts808",
            "ts 808",
            "sd1",
            "sd 1",
            "bd2",
            "bd 2",
            "klon",
            "blues driver",
            "bluesbreaker",
            "ocd",
        ],
    ),
    (
        Stomp::Equalizer,
        &["eq", "equalizer", "equaliser", "ge7", "ge 7"],
    ),
    (Stomp::Boost, &["boost", "booster", "preamp", "rangemaster"]),
];

/// What the file says about itself, best first, and what it is called.
fn texts(path: &Path, about: &About) -> [Vec<String>; 4] {
    let [file, folder] = texts_of(path);
    let model = format!("{} {}", about.make, about.model);
    [words(&model), words(&about.name), file, folder]
}

/// The most likely kind of a captured pedal.
pub fn guess(path: &Path, about: &About) -> Stomp {
    if let Some(stomp) = first(STOMPS, &texts(path, about)) {
        return *stomp;
    }
    match about.tone.as_str() {
        "fuzz" => Stomp::Fuzz,
        "hi_gain" => Stomp::Distortion,
        "clean" => Stomp::Boost,
        _ => Stomp::Overdrive,
    }
}

/// Whether anything tells which amp, cabinet or pedal it is.
pub fn is_telling(path: &Path, about: &About, kind: Kind) -> bool {
    match Stomp::of(kind) {
        Some(_) => first(PEDALS, &texts(path, about)).is_some(),
        None => recognise(path, about, kind).is_some(),
    }
}

/// What the gear of a capture looks like, or nothing if there is no telling. What
/// the file says counts more than what it is called, which counts more than the
/// folder it is in. `kind` is the section of the gear drawer it belongs in.
pub fn recognise(path: &Path, about: &About, kind: Kind) -> Option<Look> {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
    {
        return cabs::recognise(path).map(Look::Cab);
    }
    let texts = texts(path, about);
    if let Some(stomp) = Stomp::of(kind) {
        let known = first(PEDALS, &texts).copied();
        return Some(Look::Pedal(stomp.painted(known)));
    }
    let known = first(AMPS, &texts).copied();
    if kind == Kind::AmpCab {
        // There is no usual one to show instead.
        Some(Look::Rig(known.unwrap_or(Amp::Plain)))
    } else {
        known.map(Look::Head)
    }
}

/// The words in the name of a file, and in that of its folder.
pub(super) fn texts_of(path: &Path) -> [Vec<String>; 2] {
    let folder = path.parent().and_then(Path::file_name);
    [path.file_stem(), folder].map(|part| words(&part.unwrap_or_default().to_string_lossy()))
}

fn first<'a, T>(names: &'a [(T, &[&str])], texts: &[Vec<String>]) -> Option<&'a T> {
    texts.iter().find_map(|text| {
        let known = names
            .iter()
            .find(|(_, names)| names.iter().any(|name| contains(text, name)));
        known.map(|(what, _)| what)
    })
}

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace('×', "x");
    let words = text.split(|c: char| !c.is_alphanumeric());
    words.filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

pub(super) fn contains(text: &[String], name: &str) -> bool {
    let name: Vec<&str> = name.split(' ').collect();
    text.windows(name.len()).any(|found| {
        let last = name.len() - 1;
        let start = found[..last].iter().zip(&name).all(|(a, b)| a == b);
        start
            && found[last].strip_prefix(name[last]).is_some_and(|rest| {
                let goes_on = rest.chars().next();
                match goes_on {
                    None => true,
                    Some(next) if next.is_ascii_digit() => {
                        // `jcm800`, but not `51505` or `mark 12`.
                        !name[last].ends_with(|c: char| c.is_ascii_digit())
                    }
                    Some(_) => name[last].len() >= 5,
                }
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(file: &str, name: &str, kind: &str) -> Option<Look> {
        let about = About {
            name: name.into(),
            kind: kind.into(),
            ..About::default()
        };
        let kind = if kind == "pedal" {
            guess(Path::new(file), &about).kind()
        } else {
            Kind::Amp
        };
        recognise(Path::new(file), &about, kind)
    }

    #[test]
    fn captures_are_recognised_by_what_they_say() {
        // The captures that come with the application.
        for (file, name, expected) in [
            ("Boutique Edge.nam", "dumble", Look::Head(Amp::Boutique)),
            ("British Crunch.nam", "jcm", Look::Head(Amp::Plexi)),
            ("Chime Crunch.nam", "ac10", Look::Head(Amp::Chime)),
            ("Modern High Gain.nam", "5153", Look::Head(Amp::Ivory)),
            ("Solid-State Clean.nam", "jc", Look::Head(Amp::Jazz)),
            ("Tube Bass.nam", "ampeg", Look::Head(Amp::Bass)),
        ] {
            assert_eq!(look(file, name, "amp"), Some(expected), "{name}");
        }
    }

    #[test]
    fn file_names_and_folders_help_out() {
        for (file, expected) in [
            ("JCM800_2203 bright.nam", Some(Look::Head(Amp::Plexi))),
            ("Mesa DualRec Red Ch3.nam", Some(Look::Head(Amp::Rectifier))),
            (
                "Mesa Boogie Mark IV lead.nam",
                Some(Look::Head(Amp::Hardwood)),
            ),
            ("PVH 6505+ boosted.nam", Some(Look::Head(Amp::Block))),
            ("EVH 5150III 50w.nam", Some(Look::Head(Amp::Ivory))),
            ("5150 block letter.nam", Some(Look::Head(Amp::Block))),
            ("SLO-100 crunch.nam", Some(Look::Head(Amp::Lead))),
            ("Fender '59 Bassman.nam", Some(Look::Head(Amp::Tweed))),
            ("Twin Reverb 65.nam", Some(Look::Head(Amp::Blackface))),
            ("AC-30 top boost.nam", Some(Look::Head(Amp::Chime))),
            ("rigs/Orange/clean 2.nam", Some(Look::Head(Amp::Orange))),
            // Not every word that starts alike.
            ("Slow burn.nam", None),
            ("Mark's favourite.nam", None),
            ("my tone 3.nam", None),
        ] {
            assert_eq!(look(file, "", "amp"), expected, "{file}");
        }
    }

    #[test]
    fn the_maker_and_model_count_most() {
        let about = About {
            make: "Fender".into(),
            model: "Deluxe Reverb".into(),
            name: "better than my marshall".into(),
            kind: "amp_cab".into(),
            ..About::default()
        };
        let path = Path::new("Vox.nam");
        assert_eq!(
            recognise(path, &about, Kind::AmpCab),
            Some(Look::Rig(Amp::Blackface))
        );
        let unknown = recognise(Path::new("my rig.nam"), &About::default(), Kind::AmpCab);
        assert_eq!(unknown, Some(Look::Rig(Amp::Plain)));
    }

    #[test]
    fn captured_pedals_are_pedals() {
        for (file, name, stomp, paint) in [
            ("TS9 noon.nam", "", Stomp::Overdrive, Some(Paint::Green)),
            ("some box.nam", "", Stomp::Overdrive, None),
            ("RAT 2 high.nam", "", Stomp::Distortion, Some(Paint::Black)),
            ("Big Muff.nam", "", Stomp::Fuzz, None),
            ("x.nam", "Dyna Comp", Stomp::Compressor, None),
            ("Cry Baby heel.nam", "", Stomp::Wah, None),
            ("GE-7 scoop.nam", "", Stomp::Equalizer, None),
            ("Clean Boost.nam", "", Stomp::Boost, None),
            // What it is counts more than how it was set.
            (
                "Klon as a boost.nam",
                "",
                Stomp::Overdrive,
                Some(Paint::Gold),
            ),
        ] {
            let expected = Look::Pedal(stomp.painted(paint));
            assert_eq!(look(file, name, "pedal"), Some(expected), "{file}");
        }
        let about = About {
            tone: "hi_gain".into(),
            ..About::default()
        };
        assert_eq!(guess(Path::new("x.nam"), &about), Stomp::Distortion);
    }
}
