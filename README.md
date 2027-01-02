# Tonebench

An open source guitar multi-effects app in Rust: build a pedalboard, play
through it live, and load [Neural Amp Modeler](https://www.neuralampmodeler.com/)
captures and cabinet impulse responses.

![A pedalboard in Tonebench](docs/screenshot.jpg)

**Status: alpha.** Presets may still change, and live audio on Windows and macOS is new.
See [the design and roadmap](docs/DESIGN.md).

- Forty-five pedals, each with artwork of its own, plus NAM captures and cabinet impulse responses
- Twenty of them follow classics. The six drives, from the Tube Screamer to the RAT, were
  matched with recordings of the real pedals and differ from them by less than 1 % on
  average over many clips of guitar playing, more with the gain all the way up. The plate
  reverb was fitted to recordings of a real EMT 140. The other echoes, reverbs and
  modulation, from the Space Echo to the Uni-Vibe, follow published circuits. The names
  and looks are ours
- Ambience for worship and post-rock: room, hall, plate, shimmer and nimbus reverbs,
  digital, ping-pong, dual and reverse delays, retro tape, rotary, vibrato and tri chorus
- A gear drawer sorted by type: pick a section and its gear opens right beside the list,
  with a description of every pedal and a search that knows the originals too
- Amps and cabs to choose from right in the drawer, and **Add model** for your own `.nam`
  captures and `.wav` impulse responses
- **Your own pedals too:** add NAM captures, A2 included, of overdrives, distortions, fuzzes,
  compressors, equalizers, wahs and boosts to their sections. Each looks like a pedal of
  its kind, and presets you share bring it along
- The whole chain in view: the board zooms out as it grows, or to any size you like.
  When knobs get too small to turn, those of the selected pedal appear in large
- Knobs that read from 0 to 10, like on an amp; mix and blend are a percentage,
  filters and EQ bands are in hertz, delay times are in milliseconds, and the Input and
  Output of the app are in decibels
- Mono or stereo for every block
- Cabinets look like the ones they were made of, with the right number of speakers
- Captures look like the kind of amp they were made of: only a head if a cab has to
  follow, or a combo or stack if its speakers were captured too. Tonebench listens to
  each capture to tell which it is
- Splits: parallel pedals, two amps in stereo, up to three splits deep
- Six ready-made rigs to start from, with six amp heads, eight full amps
  that need no cab, and ten cabinets
- Preset library with search, a set list, and `.tonebench` files that carry
  their captures with them
- Tap tempo and note lengths: every delay has a TAP button and a display under it.
  Click the display for 1/4, 1/4 dotted, 1/8, 1/8 dotted and more, or keep a free time
  in milliseconds. Tapping on a pedal makes it follow the tempo. Tremolos have the same,
  and all modulation can follow from the knobs below the board
- Input and output level knobs that stay put when presets change
- A tuner as simple as the one on your floor: play a string, turn the peg until the
  display is green. It knows every note, so any tuning works
- **A plugin for your recording program:** the same board as VST3 and CLAP, new and
  experimental. It follows the tempo of the song, and the project remembers the board
- Live audio on Windows, macOS and Linux (JACK or PipeWire), from an audio interface
  or a microphone. On Windows also through ASIO® drivers, which is new and experimental

## Try it

Tonebench is an alpha. Get it from the
[releases](https://github.com/jr7square/tonebench/releases); on Linux, unpack it and run
`./install.sh`. It needs Ubuntu 22.04, Debian 12 or something newer (glibc 2.35).
On Windows, start `tonebench-app.exe`; on a Mac with Apple silicon, open Tonebench. The
downloads are not signed. If macOS refuses to open it, go to System Settings, Privacy &
Security, and choose **Open Anyway**.

### In a recording program

![Tonebench as a plugin in Ardour](docs/plugin-in-ardour.jpg)

Each download has the plugin in its `plugins` folder, as VST3 and CLAP. `PLUGINS.txt`
there says where to copy it; on Linux, `./install.sh` does that. Put it on the track with
your guitar, and turn on input monitoring for that track to hear it while you play.
Presets and captures are shared with the app.

It is an experiment: on Linux it has been played with a guitar in Ardour, on Windows and
macOS it has only been through automatic tests. On Linux, keys such as the space bar do
not reach the recording program while the window of Tonebench has the keyboard. If the guitar sounds
like static in Ardour, another microphone may be setting the pace: disconnect it from Ardour.

To run it from the source:

```sh
cargo run --release -p tonebench-app
```

On Linux, building needs the JACK development files (`pipewire-jack` on Arch,
`libjack-jackd2-dev` on Debian and Ubuntu). To add it to your app menu:

```sh
cargo build --release --locked -p tonebench-app -p tonebench-cli
./packaging/install.sh
```

Add gear with **+** and press **F1** for the shortcuts. Click the name on an amp or cab
to play another one instead. Click **No live audio** to choose
your input and output; nothing is connected until you do. If you only want to tune,
choose **Only the tuner** as the output. Settings, presets and copies of the
amps and cabs you add are kept in `tonebench` inside your configuration directory. Input and output levels belong to the app,
not to presets.

A smaller buffer makes the sound follow your hands more quickly, but may crackle:

- On Windows, how small it can be depends on the driver of your device. The panel says
  so if it needs more than you chose. If no input works, allow desktop apps to use the
  microphone in the privacy settings of Windows.
- If your interface has an ASIO driver, it is in the same lists, after the other devices,
  and usually has the shortest delay. Input and output are then both on that interface.
  Many drivers have a window of their own to set the buffer, which then counts.
- macOS asks once whether Tonebench may use the microphone, which means every input. If
  you said no, change it in System Settings under Privacy & Security.
- On Linux, the app asks PipeWire for a 128-sample buffer by restarting itself once with
  `PIPEWIRE_LATENCY` set, and respects a value you set yourself.

| Key | Action |
|---|---|
| G | Add gear |
| P, Page Up / Page Down | Presets, previous / next |
| T | Tuner; M turns its mute off and on |
| B | Tap the tempo for every pedal that is set to a note |
| Y / L | Split here / add in parallel |
| Space | Bypass; a bypassed split plays lane A alone |
| Ctrl + / Ctrl − | Zoom in / out; Ctrl and the wheel zoom to the pointer |
| Ctrl 0 | Fit the whole chain, and keep it in view |

A saved preset always opens as it was saved. If you switch away from unsaved
edits, they are set aside in the library, where you can bring them back.

There is also a command-line tool:

```sh
cargo run --release -p tonebench-cli -- list
cargo run --release -p tonebench-cli -- render -p presets/example.toml -i guitar.wav -o out.wav
cargo run --release -p tonebench-cli -- bench
```

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Read [CONTRIBUTING.md](CONTRIBUTING.md) before adding an effect.

## License

The source code is under the [MIT license](LICENSE), and so are the downloads for Linux
and macOS. The app for Windows contains parts of Steinberg's ASIO SDK and is
therefore under the [GPLv3](packaging/GPL-3.0.txt), see
[its license note](packaging/WINDOWS-LICENSE.txt).

<img src="docs/asio-compatible.png" alt="ASIO compatible" width="110">

ASIO and VST are registered trademarks of Steinberg Media Technologies GmbH.

The bundled fonts are under the SIL Open Font License 1.1;
their licenses are next to them. The tone mapping curve is Khronos PBR Neutral (Apache-2.0).
Product names in the descriptions of pedals belong to their owners. They only say
which circuit inspired a pedal. Tonebench is not affiliated with or endorsed by them.

Sources of the capture test files are listed next to them. The captures and
cabinets that come with the app were made by others and have their own terms (MIT
and CC BY 4.0), see [their credits](crates/tonebench-app/assets/starter/CREDITS.txt).
