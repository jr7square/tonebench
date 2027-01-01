# Contributing

## Where DSP may come from

Every effect must be original work or based on published literature, your own
analysis of a circuit, or code under an MIT-compatible license. Cite the source
in the module's documentation. Do not submit anything derived from decompiled
or extracted commercial software or firmware, including code, coefficients,
impulse responses, captures or reference recordings. Captures and impulse
responses need a license that allows redistribution.

## Audio-thread rules

`Effect::process`, `set_param` and `reset`, and everything in `Processor`, must
not allocate, free, lock, do I/O or panic. Parameters must be smoothed. Effects
must behave the same for any buffer size and at 44.1 to 192 kHz.

Tests in `tonebench-dsp` go through every registered effect.
`tests/audio_thread.rs` plays each at 44.1, 48, 96 and 192 kHz while its knobs
move. It fails if one allocates or frees, panics, gives anything that is not
finite, sounds different in buffers of another size or keeps something after
`reset`. `src/every.rs` checks that no effect sounds different at 44.1, 48 and
96 kHz, swaps the sides or has a knob that does nothing, and that a wet signal
hears both inputs. Nothing finds locks or I/O, and only some families are tested
for clicks while a knob moves, so look after those yourself.
The tests in `tonebench-engine` check that a whole chain does not allocate
while playing either.

## Tests that need a server or a graphics card

Without an audio server or a graphics adapter, the tests that need one are
skipped. Set `TONEBENCH_REQUIRE_AUDIO` or `TONEBENCH_REQUIRE_GPU` to make them
fail instead.

Live audio on Windows and macOS needs a real device to be tested in full:
`cargo run -p tonebench-audio --example monitor` lists the devices and plays an
input through an output. What joins two devices with clocks of their own
(`bridge.rs`) is tested on every system with simulated ones.

ASIO is behind the feature `asio`, on Windows only. It needs Steinberg's SDK, which
`packaging/asio-sdk.sh` downloads, and LLVM. Never add files of the SDK to this repository:
the source stays under the MIT license, but what is built with that feature is under the
GPLv3. The tests play through the SDK's sample driver if it is installed. Without the SDK,
`DOCS_RS=1 cargo clippy --target x86_64-pc-windows-msvc -p tonebench-audio --features asio`
checks the code on any system.

## The plugin

`crates/tonebench-plugin` is the same board as a VST3 and CLAP plugin. It is
experimental. To build it on Linux and put it where recording programs look:

```sh
cargo build --release -p tonebench-plugin
packaging/plugin.sh target/release/libtonebench_plugin.so x86_64-unknown-linux-gnu out
mkdir -p ~/.vst3 ~/.clap
cp -r out/Tonebench.vst3 ~/.vst3/
cp out/Tonebench.clap ~/.clap/
```

Close the recording program first: replacing a plugin that is in use crashes it.
`pluginval` checks the VST3 and `clap-validator` the CLAP. VST is a registered
trademark of Steinberg Media Technologies GmbH.

## Adding an effect

Implement `Effect` in `crates/tonebench-dsp/src`, add its `Descriptor` to the
`EFFECTS` list of its family (such as `time.rs`), and test what it is supposed to do to the sound.
Effect and parameter identifiers are saved in presets, so they must never change
after a release.

The sound of every pedal in `schematics` is written down in `voicings.txt`, and a
test fails when it changes. `schematics/voicings.rs` says when and how to write it
down again; a new pedal needs its line there too.
