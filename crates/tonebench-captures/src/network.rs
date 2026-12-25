//! Uniform access to every kind of capture, whichever code plays it.

use crate::{Error, check_rate, convnet::ConvNet};

enum Model {
    Nam(Box<nam_rs::Model>),
    ConvNet(ConvNet),
}

impl Model {
    fn process(&mut self, io: &mut [f32]) {
        match self {
            Self::Nam(model) => model.process_buffer(io),
            Self::ConvNet(net) => net.process(io),
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Nam(model) => model.reset(),
            Self::ConvNet(net) => net.reset(),
        }
    }

    fn select(&mut self, size: usize) {
        if let Self::Nam(model) = self
            && let Some(slimmable) = model.as_slimmable_mut()
        {
            slimmable.select_and_reset(size);
        }
    }
}

/// One of the sizes a capture can run at.
#[derive(Clone, Copy)]
struct Size {
    /// Output level in dB, if the file states it.
    loudness: Option<f32>,
    /// Output during silence, which networks do not keep at zero.
    rest: f32,
}

/// A loaded capture. Mono, running at [`Network::sample_rate`].
pub struct Network {
    model: Model,
    sizes: Vec<Size>,
    /// Size settings at which the next larger size takes over.
    breakpoints: Vec<f32>,
    size: usize,
    pub sample_rate: u32,
}

impl Network {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let (model, rate, loudness, breakpoints) = match nam_rs::NamModel::from_slice(bytes) {
            Ok(file) => {
                let model = nam_rs::Model::from_nam(&file)?;
                let loudness = match &file.config {
                    nam_rs::ModelConfig::Slimmable(config) => config
                        .submodels
                        .iter()
                        .map(|sub| sub.model.loudness().or(file.loudness()))
                        .collect(),
                    _ => vec![file.loudness()],
                };
                let breakpoints = model
                    .as_slimmable()
                    .map_or(Vec::new(), |s| s.size_breakpoints().to_vec());
                let rate = file.expected_sample_rate();
                (Model::Nam(Box::new(model)), rate, loudness, breakpoints)
            }
            Err(nam_rs::Error::UnsupportedArchitecture(name)) if name == "ConvNet" => {
                let net = ConvNet::parse(bytes)?;
                let rate = net.sample_rate.unwrap_or(nam_rs::DEFAULT_SAMPLE_RATE);
                let loudness = vec![net.loudness];
                (Model::ConvNet(net), rate, loudness, Vec::new())
            }
            Err(error) => return Err(error.into()),
        };
        let mut network = Self {
            model,
            size: loudness.len() - 1,
            sizes: Vec::new(),
            breakpoints,
            sample_rate: check_rate(rate)?,
        };
        for (index, loudness) in loudness.into_iter().enumerate() {
            network.model.select(index);
            let mut silence = [0.0; 64];
            network.model.process(&mut silence);
            if silence.iter().any(|x| !x.is_finite()) {
                return Err(Error::Invalid("the capture does not give finite output"));
            }
            network.sizes.push(Size {
                loudness: loudness.filter(|l| l.is_finite()),
                rest: silence[0],
            });
        }
        network.reset();
        Ok(network)
    }

    /// Index of the size for a setting from 0 (smallest) to 1 (full).
    pub fn size_for(&self, setting: f32) -> usize {
        self.breakpoints.partition_point(|b| *b <= setting)
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// Switches size; the new one starts settled in silence.
    pub fn select(&mut self, size: usize) {
        self.model.select(size);
        self.size = size;
    }

    pub fn loudness(&self) -> Option<f32> {
        self.sizes[self.size].loudness
    }

    pub fn reset(&mut self) {
        self.model.reset();
    }

    /// Runs the capture in place, with its idle offset removed.
    pub fn process(&mut self, io: &mut [f32]) {
        self.model.process(io);
        let rest = self.sizes[self.size].rest;
        io.iter_mut().for_each(|x| *x -= rest);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/tests/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    fn samples(name: &str) -> Vec<f32> {
        let bytes = fixture(name);
        let mut reader = hound::WavReader::new(&bytes[..]).unwrap();
        match reader.spec().sample_format {
            hound::SampleFormat::Float => reader.samples().map(Result::unwrap).collect(),
            hound::SampleFormat::Int => reader
                .samples::<i32>()
                .map(|x| x.unwrap() as f32 / 8_388_608.0)
                .collect(),
        }
    }

    #[test]
    fn matches_the_official_implementation() {
        for name in ["lstm", "wavenet", "slimmable_container", "convnet"] {
            let mut network = Network::parse(&fixture(&format!("{name}.nam"))).unwrap();
            let expected = samples(&format!("{name}.wav"));
            let rest = network.sizes[network.size].rest;
            // Twice, because a reset has to restore the initial state exactly.
            for block in [64, 37] {
                let mut out = samples("input.wav");
                out.chunks_mut(block).for_each(|io| network.process(io));
                let error = out
                    .iter()
                    .zip(&expected)
                    .fold(0.0_f32, |worst, (x, y)| worst.max((x + rest - y).abs()));
                assert!(error < 3e-6, "{name}: {error}");
                network.reset();
            }
        }
    }

    #[test]
    fn sizes_select_the_right_submodel() {
        let mut container = Network::parse(&fixture("slimmable_container.nam")).unwrap();
        // The container's smallest and middle sizes are the two other fixtures.
        for (setting, name) in [(0.0, "lstm"), (0.5, "wavenet")] {
            container.select(container.size_for(setting));
            let mut network = Network::parse(&fixture(&format!("{name}.nam"))).unwrap();
            assert_eq!(container.loudness(), network.loudness());
            let (mut a, mut b) = (samples("input.wav"), samples("input.wav"));
            container.process(&mut a);
            network.process(&mut b);
            assert_eq!(a, b);
        }
        assert_eq!(container.size_for(1.0), 2);
    }

    #[test]
    fn damaged_files_are_rejected_without_panicking() {
        let mut seed = 1_u32;
        let mut random = |limit: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % limit
        };
        const NUMBERS: [&str; 8] = ["0", "-1", "3", "1e30", "4294967296", "null", "[]", "99999"];
        for name in [
            "lstm.nam",
            "wavenet.nam",
            "slimmable_container.nam",
            "convnet.nam",
        ] {
            let json = String::from_utf8(fixture(name)).unwrap();
            assert!(Network::parse(&json.as_bytes()[..json.len() / 2]).is_err());
            let config = json.find("\"config\"").unwrap();
            for _ in 0..150 {
                // Replace one number near the configuration with something odd.
                let start = config + random(1500.min(json.len() - config));
                let is_number = |c: char| c.is_ascii_digit() || "+-.eE".contains(c);
                let Some(from) = json[start..].find(|c: char| c.is_ascii_digit()) else {
                    continue;
                };
                let from = start + from;
                let to = json[from..]
                    .find(|c| !is_number(c))
                    .map_or(json.len(), |i| from + i);
                let odd = NUMBERS[random(NUMBERS.len())];
                let text = format!("{}{odd}{}", &json[..from], &json[to..]);
                if let Ok(mut network) = Network::parse(text.as_bytes()) {
                    network.process(&mut [0.5; 100]);
                }
            }
        }
    }
}
