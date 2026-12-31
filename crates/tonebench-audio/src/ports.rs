//! Finding and naming ports.

use std::fmt;

/// An audio port of a device or another application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// Identifier to use in [`Config`](crate::Config) and to save in settings.
    pub id: String,
    /// Device or application, as the server names it.
    pub device: String,
    /// Channel within the device, in words where known.
    pub channel: String,
    /// Whether this is a connector on real hardware.
    pub physical: bool,
}

/// How the identifiers of ports with an ASIO driver begin.
pub(crate) const ASIO: &str = "asio:";

impl Port {
    /// Whether this belongs to an ASIO driver. Input and output then have to be
    /// on the same device.
    #[must_use]
    pub fn is_asio(&self) -> bool {
        self.id.starts_with(ASIO)
    }
}

impl fmt::Display for Port {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.device, self.channel)
    }
}

/// Ports to record from and play to, in the server's order of preference.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ports {
    /// Ports that produce sound, such as an instrument jack.
    pub inputs: Vec<Port>,
    /// Ports that accept sound, such as headphones.
    pub outputs: Vec<Port>,
}

impl Ports {
    /// Suggests where to play: the first two ports of the first physical
    /// device that has two.
    #[must_use]
    pub fn default_output(&self) -> Option<[&Port; 2]> {
        let physical = || self.outputs.iter().filter(|port| port.physical);
        physical().enumerate().find_map(|(index, left)| {
            let right = physical()
                .skip(index + 1)
                .find(|port| port.device == left.device)?;
            Some([left, right])
        })
    }

    /// Suggests what to record: a physical port, preferably on the interface
    /// that [`default_output`](Self::default_output) plays through. The
    /// system's own default is often a webcam or headset microphone.
    #[must_use]
    pub fn default_input(&self) -> Option<&Port> {
        let output = self.default_output().map(|[left, _]| left);
        let asio = output.is_some_and(Port::is_asio);
        let output = output.map_or("", |left| &left.device);
        // Windows writes "Microphone (Interface X)" and "Speakers (Interface X)".
        let hardware = |name: &'_ str| -> String {
            let inside = name.split_once(" (").and_then(|(_, x)| x.strip_suffix(')'));
            inside.unwrap_or(name).to_owned()
        };
        let output = hardware(output);
        let shared_words = |port: &Port| {
            let input = hardware(&port.device);
            let words = input.split(' ').zip(output.split(' '));
            words.take_while(|(a, b)| a == b).count()
        };
        // `max_by_key` returns the last of equals; the first is preferred.
        let physical = self.inputs.iter().rev().filter(|port| port.physical);
        let physical = physical.filter(|port| output.is_empty() || port.is_asio() == asio);
        physical.max_by_key(|port| shared_words(port))
    }
}

/// Describes a channel. `PipeWire` calls ports `capture_FL` or `playback_AUX0`,
/// JACK calls them `capture_1`.
#[cfg_attr(not(any(test, target_os = "linux")), expect(dead_code))]
pub(crate) fn channel_name(port: &str) -> String {
    let Some((kind @ ("capture" | "playback" | "monitor"), channel)) = port.split_once('_') else {
        return port.to_owned();
    };
    let aux = channel
        .strip_prefix("AUX")
        .and_then(|n| n.parse::<u32>().ok());
    let name = match (channel, aux) {
        (_, Some(index)) => format!("Channel {}", u64::from(index) + 1),
        ("MONO", _) => "Mono".to_owned(),
        ("FL", _) => "Left".to_owned(),
        ("FR", _) => "Right".to_owned(),
        _ => format!("Channel {channel}"),
    };
    if kind == "monitor" {
        name + " (what is playing)"
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(device: &str, port: &str, physical: bool) -> Port {
        Port {
            id: format!("{device}:{port}"),
            device: device.to_owned(),
            channel: channel_name(port),
            physical,
        }
    }

    #[test]
    fn suggests_the_interface_rather_than_the_webcam() {
        let ports = Ports {
            inputs: vec![
                port("Some App", "out", false),
                port("Webcam Mono", "capture_MONO", true),
                port("Interface X Headphones", "monitor_FL", false),
                port("Interface X 0", "capture_AUX0", true),
                port("Interface X 0", "capture_AUX1", true),
            ],
            outputs: vec![
                port("Some App", "in", false),
                port("Mono Speaker", "playback_MONO", true),
                port("Interface X Headphones", "playback_FL", true),
                port("Interface X Headphones", "playback_FR", true),
            ],
        };
        let input = ports.default_input().unwrap();
        assert_eq!(input.id, "Interface X 0:capture_AUX0");
        assert_eq!(input.to_string(), "Interface X 0: Channel 1");
        let output = ports.default_output().unwrap().map(|port| &*port.channel);
        assert_eq!(output, ["Left", "Right"]);
    }

    #[test]
    fn suggests_the_input_of_the_same_hardware_on_windows() {
        let ports = Ports {
            inputs: vec![
                port("Microphone (Webcam)", "a", true),
                port("Line In (Interface X (2))", "a", true),
                port("Microphone (Interface X (2))", "a", true),
            ],
            outputs: vec![
                port("Speakers (Interface X (2))", "a", true),
                port("Speakers (Interface X (2))", "b", true),
            ],
        };
        let input = ports.default_input().unwrap();
        assert_eq!(input.device, "Line In (Interface X (2))");
    }

    #[test]
    fn never_suggests_software_ports() {
        let ports = Ports {
            inputs: vec![port("Browser", "output_FL", false)],
            outputs: vec![port("Recorder", "a", false), port("Recorder", "b", false)],
        };
        assert_eq!(ports.default_input(), None);
        assert_eq!(ports.default_output(), None);
    }

    #[test]
    fn channels_are_named_in_words() {
        assert_eq!(channel_name("capture_1"), "Channel 1");
        assert_eq!(channel_name("playback_FC"), "Channel FC");
        assert_eq!(channel_name("monitor_FR"), "Right (what is playing)");
        assert_eq!(channel_name("out_left"), "out_left");
    }
}
