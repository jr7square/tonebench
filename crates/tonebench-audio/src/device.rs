//! Devices as the player sees them.

use crate::{Config, Error, Port};

/// A device in a list of the system.
pub(crate) struct Found {
    /// Identifier of the system, which stays the same after a restart.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) channels: usize,
}

/// Makes one port of every channel. `inputs` tells which way the sound goes.
pub(crate) fn ports(devices: &[Found], inputs: bool) -> Vec<Port> {
    let mut ports = Vec::new();
    for (index, device) in devices.iter().enumerate() {
        let namesakes = devices[..index].iter().filter(|x| x.name == device.name);
        let device_name = match namesakes.count() {
            0 => device.name.clone(),
            before => format!("{} ({})", device.name, before + 1),
        };
        ports.extend((0..device.channels).map(|channel| Port {
            id: format!("{}:{channel}", device.id),
            device: device_name.clone(),
            channel: match (device.channels, channel) {
                (1, _) => "Mono".to_owned(),
                // The jacks of an interface are numbered.
                (_, 0) if !inputs => "Left".to_owned(),
                (_, 1) if !inputs => "Right".to_owned(),
                _ => format!("Channel {}", channel + 1),
            },
            physical: true,
        }));
    }
    ports
}

/// A chosen device, and which of its channels to use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice<const N: usize> {
    pub(crate) device: String,
    pub(crate) channels: [usize; N],
}

impl<const N: usize> Choice<N> {
    /// The port to name when the device or one of the channels is not there.
    pub(crate) fn unavailable(&self) -> Error {
        Error::PortUnavailable(format!("{}:{}", self.device, self.channels[0]))
    }

    /// Fails if a device with so many channels does not have the chosen ones.
    pub(crate) fn check(&self, channels: usize) -> Result<(), Error> {
        if self.channels.iter().all(|channel| *channel < channels) {
            Ok(())
        } else {
            Err(self.unavailable())
        }
    }
}

/// Splits the port identifiers in a configuration.
pub(crate) fn choices(config: &Config) -> Result<(Option<Choice<1>>, Option<Choice<2>>), Error> {
    let split = |id: &str| {
        let (device, channel) = id.rsplit_once(':')?;
        Some((device.to_owned(), channel.parse().ok()?))
    };
    let split = |id: &String| split(id).ok_or_else(|| Error::PortUnavailable(id.clone()));
    let input = config.input.as_ref().map(split).transpose()?;
    let input = input.map(|(device, channel)| Choice {
        device,
        channels: [channel],
    });
    let Some([left, right]) = &config.output else {
        if input.is_none() {
            return Err(Error::Refused("nothing to record or play".to_owned()));
        }
        return Ok((input, None));
    };
    let ((device, left), (other, right)) = (split(left)?, split(right)?);
    if device != other {
        let reason = "left and right have to be on the same device";
        return Err(Error::Refused(reason.to_owned()));
    }
    let output = Choice {
        device,
        channels: [left, right],
    };
    Ok((input, Some(output)))
}

/// What to put into the chosen channels of an output. A single speaker gets the
/// average of both sides.
pub(crate) fn levels(channels: [usize; 2], left: f32, right: f32) -> [(usize, f32); 2] {
    if channels[0] == channels[1] {
        [(channels[0], f32::midpoint(left, right)); 2]
    } else {
        [(channels[0], left), (channels[1], right)]
    }
}

/// The block size nearest to the wanted one, or the next larger, that a device
/// can do: a multiple of `step` within its limits.
pub(crate) fn block_size(wanted: u32, step: u32, (min, max): (u32, u32)) -> u32 {
    let wanted = wanted.clamp(min, max.max(min));
    wanted.next_multiple_of(step.max(1)).min(max.max(min))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: &str, name: &str, channels: usize) -> Found {
        Found {
            id: id.to_owned(),
            name: name.to_owned(),
            channels,
        }
    }

    #[test]
    fn devices_of_the_same_name_can_be_told_apart() {
        let devices = [
            found("{0.0.1}.{a}", "USB Mic", 1),
            found("{0.0.1}.{b}", "USB Mic", 2),
        ];
        let inputs = ports(&devices, true);
        let names: Vec<_> = inputs.iter().map(ToString::to_string).collect();
        assert_eq!(
            names,
            [
                "USB Mic: Mono",
                "USB Mic (2): Channel 1",
                "USB Mic (2): Channel 2"
            ]
        );
        let outputs = ports(&[found("x:y", "Desk", 4)], false);
        let names: Vec<_> = outputs.iter().map(|port| &*port.channel).collect();
        assert_eq!(names, ["Left", "Right", "Channel 3", "Channel 4"]);

        let config = Config {
            input: Some(inputs[2].id.clone()),
            output: Some([outputs[2].id.clone(), outputs[3].id.clone()]),
            ..Config::default()
        };
        let (input, output) = choices(&config).unwrap();
        let input = input.unwrap();
        assert_eq!((&*input.device, input.channels), ("{0.0.1}.{b}", [1]));
        assert!(input.check(2).is_ok());
        let error = Error::PortUnavailable("{0.0.1}.{b}:1".to_owned());
        assert_eq!(input.check(1), Err(error));
        let output = output.unwrap();
        assert_eq!((&*output.device, output.channels), ("x:y", [2, 3]));
    }

    #[test]
    fn refuses_choices_that_make_no_sense() {
        let choose = |input: Option<&str>, output: Option<[&str; 2]>| {
            choices(&Config {
                input: input.map(str::to_owned),
                output: output.map(|pair| pair.map(str::to_owned)),
                ..Config::default()
            })
        };
        // One from another system, such as Linux.
        let foreign = choose(Some("Interface:capture_FL"), None);
        assert!(matches!(foreign, Err(Error::PortUnavailable(_))));
        let apart = choose(None, Some(["a:0", "b:1"]));
        assert!(matches!(apart, Err(Error::Refused(_))));
        assert!(matches!(choose(None, None), Err(Error::Refused(_))));
        assert!(choose(Some("a:0"), None).is_ok());
    }

    #[test]
    fn block_sizes_stay_within_what_the_device_can_do() {
        assert_eq!(block_size(128, 32, (128, 480)), 128);
        assert_eq!(block_size(100, 32, (64, 480)), 128);
        assert_eq!(block_size(64, 32, (128, 480)), 128);
        assert_eq!(block_size(512, 32, (128, 480)), 480);
        assert_eq!(block_size(128, 480, (480, 480)), 480);
        assert_eq!(block_size(128, 0, (0, 0)), 0);
    }
}
