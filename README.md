# Tonebench

An open source guitar multi-effects app in Rust: build a pedalboard, play
through it live, and load [Neural Amp Modeler](https://www.neuralampmodeler.com/)
captures and cabinet impulse responses.

**Status: early development.** The pedalboard app, fourteen effects, NAM and
cabinet loading, presets, and live audio on Linux (JACK or PipeWire) work.
Nothing has been released, and presets may still change. See
[the design and roadmap](docs/DESIGN.md).

## Try it

```sh
cargo run --release -p tonebench-app
```

On Linux, building needs the JACK development files (`pipewire-jack` on Arch,
`libjack-jackd2-dev` on Debian and Ubuntu).

Add gear with **+** and press **F1** for the shortcuts. Click **No live audio** to choose
your input and output; nothing is connected until you do. The app asks PipeWire
for a 128-sample buffer by restarting itself once with `PIPEWIRE_LATENCY` set, and
respects a value you set yourself. Settings and presets are kept in `tonebench`
inside your configuration directory. Input and output levels belong to the app,
not to presets.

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

[MIT](LICENSE). The bundled Inter and Montserrat fonts are under the SIL Open
Font License 1.1. The tone mapping curve is Khronos PBR Neutral (Apache-2.0).
Sources of the capture test files are listed next to them.
