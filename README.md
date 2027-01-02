<div align="center">

<img src="packaging/tonebench.svg" alt="" width="128">

<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/title-dark.svg">
    <img src="docs/title-light.svg" alt="Tonebench" width="420">
  </picture>
</h1>

**A free, open source guitar rig for your computer.**<br>
Build a pedalboard, pick an amp and a cab, and play, on its own or inside your DAW.

[![Release](https://img.shields.io/github/v/release/jr7square/tonebench?include_prereleases&label=release&color=8a5cf0)](https://github.com/jr7square/tonebench/releases)
[![Build](https://img.shields.io/github/actions/workflow/status/jr7square/tonebench/ci.yml?branch=main&label=build)](https://github.com/jr7square/tonebench/actions/workflows/ci.yml?query=branch%3Amain)
[![Downloads](https://img.shields.io/github/downloads/jr7square/tonebench/total?color=2f9fd0)](https://github.com/jr7square/tonebench/releases)
[![License](https://img.shields.io/badge/license-MIT-2ea88a)](#license)<br>
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-555)
![Formats](https://img.shields.io/badge/formats-Standalone%20%7C%20VST3%20%7C%20CLAP-555)

[**Download**](https://github.com/jr7square/tonebench/releases) ·
[Listen](#listen) ·
[Features](#features) ·
[Get started](#get-started) ·
[Build from source](#build-from-source)

</div>

![A pedalboard in the Tonebench app](docs/screenshot.jpg)

Tonebench turns your computer into a guitar multi-effects unit. Plug your guitar into an
audio interface, put pedals, amps and cabinets on a board, and connect them any way you
like. Amps are [Neural Amp Modeler](https://www.neuralampmodeler.com/) (NAM) captures and
cabinets are impulse responses, so you can also load your own.

It comes in two forms, with the same board, sounds and presets:

- **A standalone app** for Windows, macOS and Linux, to plug in and play.
- **A VST3 and CLAP plugin**, to use it on a track in your recording program (DAW).

> [!NOTE]
> Tonebench is in **alpha**. Presets may still change between versions, and the plugin is
> experimental.

## Listen

Click a picture to open its sample, then press play.

| | |
|:---:|:---:|
| [![Clean Chorus rig](docs/audio/clean-chorus.jpg)](docs/audio/clean-chorus.mp4)<br>[▶ **Clean Chorus**](docs/audio/clean-chorus.mp4) | [![Edge of Breakup rig](docs/audio/edge-of-breakup.jpg)](docs/audio/edge-of-breakup.mp4)<br>[▶ **Edge of Breakup**](docs/audio/edge-of-breakup.mp4) |
| [![British Crunch rig](docs/audio/british-crunch.jpg)](docs/audio/british-crunch.mp4)<br>[▶ **British Crunch**](docs/audio/british-crunch.mp4) | [![Modern High Gain rig](docs/audio/modern-high-gain.jpg)](docs/audio/modern-high-gain.mp4)<br>[▶ **Modern High Gain**](docs/audio/modern-high-gain.mp4) |
| [![Ambient rig](docs/audio/ambient.jpg)](docs/audio/ambient.mp4)<br>[▶ **Ambient**](docs/audio/ambient.mp4) | |

The first four are presets that come with Tonebench. The guitar parts are arranged from
recorded single notes of a Stratocaster, see [the credits](docs/audio/CREDITS.txt).

## Features

**Sounds**

- **47 built-in effects:** drives, fuzz, compressor, gate, EQ, wah, choruses, flangers,
  phasers, tremolos, delays, reverbs and more
- **Modeled on classics:** six of the drives were matched against recordings or captures of
  real pedals, such as the Tube Screamer, Klon and RAT
- **Amps and cabs included:** 6 amp heads, 8 amps with their cab, and 10 cabinets
- **Your own captures:** add `.nam` files of amps and pedals, and `.wav` impulse responses

**The board**

- **Any routing:** run pedals in parallel, or two amps in stereo, with splits inside splits
- **Mono or stereo** for every block
- **Tap tempo and note lengths** for delays and modulation
- **Built-in tuner** that works with any tuning

**Presets**

- Ready-made rigs to start from, and a searchable library with a set list for playing live
- Share a rig as one `.tonebench` file, with its captures inside

**In your DAW**

- The project remembers the whole board, and synced effects follow the tempo of the song
- Your track stays dry, so you can change the amp or pedals after recording

![Tonebench as a plugin in Ardour](docs/plugin-in-ardour.jpg)

## Get started

Download the latest version from the
[**releases page**](https://github.com/jr7square/tonebench/releases) and unpack it.

| System | Start the app |
|---|---|
| **Windows** (x86-64) | Run `tonebench-app.exe` |
| **macOS** (Apple silicon) | Open Tonebench. If macOS refuses, choose **Open Anyway** in System Settings, Privacy & Security |
| **Linux** (x86-64) | Run `./install.sh`, which adds the app to your menu and installs the plugin. Needs Ubuntu 22.04, Debian 12 or newer, with PipeWire's JACK library or JACK |

The downloads are not signed, so Windows and macOS may warn you about them.

### Play with the app

1. Click **No live audio** and choose your input and output.
2. Pick a preset at the top, or press **+** to add gear.
3. Turn the knobs, and play.

<details>
<summary><b>No sound, crackles or delay?</b></summary>

- A smaller buffer makes the sound follow your hands more quickly, but may crackle. If it
  does, choose a larger one.
- **Windows:** if no input works, allow desktop apps to use the microphone in the privacy
  settings. If your interface has an ASIO driver, choose it for the shortest delay.
- **macOS:** allow the microphone when asked; it means every input. You can change this in
  System Settings, Privacy & Security.
- **Linux:** the app asks PipeWire for a buffer of 128 samples. Set `PIPEWIRE_LATENCY` to
  use another.

</details>

<details>
<summary><b>Keyboard shortcuts</b></summary>

Press **F1** in the app to see them all.

| Key | Action |
|---|---|
| G | Add gear |
| P | Presets |
| Page Up / Page Down | Previous / next preset |
| T | Tuner |
| B | Tap the tempo |
| Space | Bypass the selected block |
| Y / L | Split here / add in parallel |
| Ctrl + / Ctrl − / Ctrl 0 | Zoom in / zoom out / fit the whole board |

</details>

### Use the plugin in a DAW

1. Copy `Tonebench.vst3` or `Tonebench.clap` from the `plugins` folder of the download to
   where your DAW looks for plugins. `PLUGINS.txt` next to them lists the folders. On Linux,
   `./install.sh` has already done this.
2. Restart your DAW and put Tonebench on your guitar track.
3. Turn on input monitoring for that track to hear yourself play.

So far the plugin has been played in Ardour on Linux. On Windows and macOS it has only been
through automatic tests, and its knobs cannot be automated yet. If you try it in another
DAW, please [tell us how it went](https://github.com/jr7square/tonebench/issues).

## Build from source

You need Git and [Rust](https://rustup.rs) 1.100 or newer. On Linux, also install the JACK
development files: `libjack-jackd2-dev` on Debian and Ubuntu, `pipewire-jack` on Arch.

```sh
git clone https://github.com/jr7square/tonebench.git
cd tonebench
cargo run --release -p tonebench-app
```

Before you send a change, run the same checks as CI:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

There is also a command-line tool that plays a WAV file through a preset:

```sh
cargo run --release -p tonebench-cli -- render -p presets/example.toml -i guitar.wav -o out.wav
```

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to build the plugin and add an effect, and
[the design document](docs/DESIGN.md) how everything works inside. Bug reports and ideas are
welcome in the [issues](https://github.com/jr7square/tonebench/issues).

## License

The source code, the plugins, and the downloads for Linux and macOS are under the
[MIT license](LICENSE). The Windows app contains parts of Steinberg's ASIO SDK and is
therefore under the [GPLv3](packaging/GPL-3.0.txt), see
[its license note](packaging/WINDOWS-LICENSE.txt).

Some included material was made by others and has its own terms:

- Captures and cabinets: MIT, CC BY 4.0 and CC0, see [their credits](crates/tonebench-app/assets/starter/CREDITS.txt)
- Audio samples: CC BY 4.0, see [their credits](docs/audio/CREDITS.txt)
- Fonts: SIL Open Font License 1.1, with the license next to each font
- Tone mapping curve: Khronos PBR Neutral, Apache-2.0

Product names only say which gear inspired a sound. They belong to their owners, and
Tonebench is not affiliated with or endorsed by them.

<img src="docs/asio-compatible.png" alt="ASIO compatible" width="110">

ASIO and VST are registered trademarks of Steinberg Media Technologies GmbH.
