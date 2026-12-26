//! Listing and refusing devices on systems where they are opened one by one.
//! None is opened, so this works on machines without any, and nobody is asked
//! for permission to use the microphone.

#![cfg(any(windows, target_os = "macos"))]
#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use tonebench_audio::{Config, Connection, Error, ports};

#[test]
fn lists_what_there_is() {
    let ports = match ports() {
        Ok(ports) => ports,
        Err(Error::ServerUnavailable(reason) | Error::Refused(reason)) => {
            eprintln!("skipped: {reason}");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    for ports in [&ports.inputs, &ports.outputs] {
        let ids: HashSet<_> = ports.iter().map(|port| &port.id).collect();
        assert_eq!(ids.len(), ports.len());
        let names: HashSet<_> = ports.iter().map(ToString::to_string).collect();
        assert_eq!(names.len(), ports.len(), "{names:?}");
        for port in ports {
            assert!(port.physical && !port.device.is_empty());
        }
    }
    let again = tonebench_audio::ports().unwrap();
    assert_eq!(again, ports);
}

#[test]
fn refuses_devices_that_are_not_there() {
    for id in ["no such device:0", "Interface:capture_FL", ""] {
        let result = Connection::open(&Config {
            input: Some(id.to_owned()),
            ..Config::default()
        });
        match result.err() {
            Some(Error::PortUnavailable(port)) => assert_eq!(port, id),
            Some(Error::ServerUnavailable(reason) | Error::Refused(reason)) => {
                eprintln!("skipped: {reason}");
            }
            other => panic!("{other:?}"),
        }
    }
}
