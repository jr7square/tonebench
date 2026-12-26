//! Tonebench desktop application.

// Windows opens a console next to programs that do not say they have windows of
// their own. Debug builds keep it, for their messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use anyhow::{Result, anyhow};
use clap::Parser;
use eframe::egui::{Key, Modifiers};
use tonebench_app::app::{
    self,
    latency::{Request, relaunch},
    offscreen,
    settings::Store,
};

#[derive(Parser)]
#[command(version, about = "A pedalboard for guitar")]
struct Args {
    /// Preset to open
    #[arg(long)]
    preset: Option<PathBuf>,
    /// Draw the interface into a PNG file instead of opening a window
    #[arg(long, value_name = "PNG", conflicts_with = "bench")]
    screenshot: Option<PathBuf>,
    /// Measure the CPU time of frames while a pedal is dragged, without opening
    /// a window
    #[arg(long)]
    bench: bool,
    /// Size of the picture or measurement in pixels
    #[arg(long, value_name = "WxH", default_value = "1920x1200", value_parser = parse_size)]
    size: [u32; 2],
    /// Pixels per point of the picture or measurement
    #[arg(long, default_value_t = 1.6, value_parser = parse_scale)]
    scale: f32,
    /// Keys to press before taking the picture, such as "Right Shift+Up F1"
    #[arg(long, value_delimiter = ' ', value_parser = parse_key, requires = "screenshot")]
    keys: Vec<(Modifiers, Key)>,
    /// Tones in Hz for the tuner to hear before taking the picture, such as
    /// "82.4 110.2"; 0 is silence
    #[arg(long, value_delimiter = ' ', requires = "screenshot")]
    tones: Vec<f64>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    if let Some(file) = args.screenshot {
        let Args {
            size, scale, keys, ..
        } = args;
        offscreen::screenshot(&file, size, scale, args.preset, &keys, &args.tones)
    } else if args.bench {
        offscreen::bench(args.size, args.scale, args.preset)
    } else {
        let result = run(args.preset);
        #[cfg(windows)]
        if let Err(error) = &result {
            show(error);
        }
        result
    }
}

/// Shows why the program ends, as there is no console to print it to.
#[cfg(windows)]
fn show(error: &anyhow::Error) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Tonebench cannot run")
        .set_description(format!("{error:#}"))
        .show();
}

fn run(preset: Option<PathBuf>) -> Result<()> {
    let store = Store::open();
    if cfg!(target_os = "linux") && Request::current() == Request::None {
        let error = relaunch(store.settings.buffer, std::env::args_os().skip(1));
        eprintln!("cannot ask for a small audio buffer: {error}");
    }
    let restart = app::run(store, preset).map_err(|error| anyhow!("{error}"))?;
    if let Some(restart) = restart {
        let preset = restart.preset.into_iter();
        let arguments = preset.flat_map(|path| ["--preset".into(), path.into_os_string()]);
        return Err(relaunch(restart.buffer, arguments).into());
    }
    Ok(())
}

fn parse_size(text: &str) -> Result<[u32; 2], String> {
    let parse = || {
        let (width, height) = text.split_once('x')?;
        Some([width.parse().ok()?, height.parse().ok()?])
    };
    parse()
        .filter(|size| size.iter().all(|side| (1..=16_384).contains(side)))
        .ok_or_else(|| "expected a size such as 1920x1200".to_owned())
}

fn parse_scale(text: &str) -> Result<f32, String> {
    match text.parse() {
        Ok(scale) if (0.5..=4.0).contains(&scale) => Ok(scale),
        _ => Err("expected 0.5 to 4".to_owned()),
    }
}

fn parse_key(text: &str) -> Result<(Modifiers, Key), String> {
    let mut modifiers = Modifiers::NONE;
    let mut parts = text.split('+');
    let key = parts.next_back().unwrap_or_default();
    for part in parts {
        modifiers |= match part {
            "Ctrl" | "Cmd" => Modifiers::COMMAND,
            "Shift" => Modifiers::SHIFT,
            "Alt" => Modifiers::ALT,
            other => return Err(format!("unknown modifier {other}")),
        };
    }
    let key = Key::from_name(key).ok_or_else(|| format!("unknown key {key}"))?;
    Ok((modifiers, key))
}
