//! Parameter values as text.

use tonebench_dsp::ParamSpec;

/// Formats a value with its unit, as precisely as is useful.
#[must_use]
pub fn format(spec: &ParamSpec, value: f32) -> String {
    match spec.unit {
        "dB" => {
            // Adding zero turns -0.0 into 0.0.
            let rounded = (value * 10.0).round() / 10.0 + 0.0;
            if rounded == 0.0 {
                "0.0 dB".to_owned()
            } else {
                format!("{rounded:+.1} dB")
            }
        }
        "Hz" if value >= 999.5 => format!("{} kHz", significant(value / 1000.0)),
        "ms" if value >= 999.5 => format!("{} s", significant(value / 1000.0)),
        "deg" => format!("{}\u{b0}", significant(value)),
        "" => significant(value),
        unit => format!("{} {unit}", significant(value)),
    }
}

/// Three significant digits, or all digits of the whole part.
fn significant(value: f32) -> String {
    let decimals = match value.abs() {
        size if size < 9.995 => 2,
        size if size < 99.95 => 1,
        _ => 0,
    };
    let text = format!("{value:.decimals$}");
    if text.trim_matches(['-', '0', '.']).is_empty() {
        text.trim_start_matches('-').to_owned()
    } else {
        text
    }
}

/// Reads what a player types, such as `3.5k`, `-6 dB`, `1,2 s` or `440`. The
/// result is within the parameter's range.
#[must_use]
pub fn parse(spec: &ParamSpec, text: &str) -> Option<f32> {
    let text = text
        .trim()
        .replace(',', ".")
        .replace('\u{2212}', "-")
        .to_lowercase();
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || "+-. ".contains(c)))
        .unwrap_or(text.len());
    let (number, suffix) = text.split_at(split);
    let number: f32 = number.replace(' ', "").parse().ok()?;
    let unit = spec.unit.to_lowercase();
    let factor = match (suffix.trim(), unit.as_str()) {
        ("", _) => 1.0,
        (suffix, unit) if suffix == unit => 1.0,
        ("k" | "khz", "hz") => 1000.0,
        ("s" | "sec", "ms") => 1000.0,
        ("ms", "s") => 0.001,
        ("\u{b0}", "deg") => 1.0,
        _ => return None,
    };
    let value = number * factor;
    value.is_finite().then(|| spec.clamp(value))
}

#[cfg(test)]
mod tests {
    use tonebench_dsp::Taper;

    use super::*;

    fn spec(unit: &'static str, min: f32, max: f32) -> ParamSpec {
        ParamSpec {
            id: "x",
            name: "X",
            unit,
            min,
            max,
            default: min,
            taper: Taper::Linear,
        }
    }

    #[test]
    fn formats_with_sensible_precision() {
        let cases = [
            ("dB", 3.04, "+3.0 dB"),
            ("dB", -0.01, "0.0 dB"),
            ("dB", -12.5, "-12.5 dB"),
            ("Hz", 82.41, "82.4 Hz"),
            ("Hz", 750.2, "750 Hz"),
            ("Hz", 999.9, "1.00 kHz"),
            ("Hz", 12_340.0, "12.3 kHz"),
            ("ms", 4.256, "4.26 ms"),
            ("ms", 1250.0, "1.25 s"),
            ("%", 45.0, "45.0 %"),
            ("%", 100.0, "100 %"),
            ("deg", 90.0, "90.0\u{b0}"),
            ("", 0.8, "0.80"),
            ("", -0.001, "0.00"),
        ];
        for (unit, value, expected) in cases {
            assert_eq!(format(&spec(unit, -1e6, 1e6), value), expected);
        }
    }

    #[test]
    fn reads_what_players_type() {
        let hz = spec("Hz", 20.0, 20_000.0);
        assert_eq!(parse(&hz, " 3.5k "), Some(3500.0));
        assert_eq!(parse(&hz, "3,5 kHz"), Some(3500.0));
        assert_eq!(parse(&hz, "440"), Some(440.0));
        assert_eq!(parse(&hz, "99999 Hz"), Some(20_000.0));
        let db = spec("dB", -60.0, 24.0);
        assert_eq!(parse(&db, "+3 db"), Some(3.0));
        assert_eq!(parse(&db, "\u{2212}6"), Some(-6.0));
        assert_eq!(parse(&spec("ms", 0.0, 2000.0), "1.2 s"), Some(1200.0));
        for nonsense in ["", "loud", "3 kHz", "--3", "1.2.3", "nan", "inf"] {
            assert_eq!(parse(&db, nonsense), None, "{nonsense}");
        }
    }

    #[test]
    fn every_formatted_value_can_be_typed_back() {
        for spec in crate::app::effects::all().flat_map(|effect| effect.params) {
            for travel in [0.0, 0.21, 0.5, 0.83, 1.0] {
                let value = spec.from_travel(travel);
                let text = format(spec, value);
                let read = parse(spec, &text).unwrap_or(f32::NAN);
                let error = (spec.to_travel(read) - spec.to_travel(value)).abs();
                assert!(error < 0.01, "{}: {value} became {text}", spec.id);
            }
        }
    }
}
