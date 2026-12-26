//! What a capture says about where it came from.

use std::path::Path;

use serde::Deserialize;

use crate::{Error, read_file};

/// What was captured, as far as the file tells. Anything may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct About {
    /// What its author called it.
    #[serde(deserialize_with = "text")]
    pub name: String,
    /// Who made the gear.
    #[serde(rename = "gear_make", deserialize_with = "text")]
    pub make: String,
    /// Which model it is.
    #[serde(rename = "gear_model", deserialize_with = "text")]
    pub model: String,
    /// What sort of gear it is, such as `amp` or `pedal`.
    #[serde(rename = "gear_type", deserialize_with = "text")]
    pub kind: String,
    /// How it was set, such as `clean` or `hi_gain`.
    #[serde(rename = "tone_type", deserialize_with = "text")]
    pub tone: String,
    /// Who captured it.
    #[serde(rename = "modeled_by", deserialize_with = "text")]
    pub author: String,
}

/// Reads what a `.nam` file says about itself. Reads the whole file, so call it
/// on a worker thread.
pub fn about_nam(path: &Path) -> Result<About, Error> {
    #[derive(Deserialize)]
    struct Capture {
        #[serde(default)]
        metadata: Option<About>,
    }
    let capture: Capture = serde_json::from_slice(&read_file(path)?)
        .map_err(|_| Error::Invalid("the capture is not valid JSON"))?;
    Ok(capture.metadata.unwrap_or_default())
}

/// Text, or nothing if it is something else or stands for nothing.
fn text<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    let text = value.as_str().unwrap_or_default().trim();
    // Written by TONE3000 where it knows nothing.
    Ok(if text == "T3K-Null" { "" } else { text }.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(json: &str) -> Result<About, Error> {
        let folder = std::env::temp_dir().join(format!(
            "tonebench-about-{}-{:p}",
            std::process::id(),
            json.as_ptr()
        ));
        std::fs::write(&folder, json).unwrap();
        let about = about_nam(&folder);
        std::fs::remove_file(folder).unwrap();
        about
    }

    #[test]
    fn metadata_may_be_complete_partial_odd_or_missing() {
        let full = about(
            r#"{"weights": [1.0], "metadata": {"name": " Lead ", "gear_make": "A",
                "gear_model": "T3K-Null", "gear_type": "amp", "tone_type": "clean",
                "modeled_by": 7, "gain": 0.5}}"#,
        );
        let expected = About {
            name: "Lead".into(),
            make: "A".into(),
            model: String::new(),
            kind: "amp".into(),
            tone: "clean".into(),
            author: String::new(),
        };
        assert_eq!(full.unwrap(), expected);
        let odd = about(r#"{"metadata": {"name": null, "gear_make": 5}}"#);
        assert_eq!(odd.unwrap(), About::default());
        assert_eq!(about(r#"{"metadata": null}"#).unwrap(), About::default());
        assert_eq!(about("{}").unwrap(), About::default());
        assert!(about("no").is_err());
    }
}
