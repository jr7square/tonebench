# Tonebench

An open source guitar multi-effects app in Rust: build a pedalboard, play
through it live, and load [Neural Amp Modeler](https://www.neuralampmodeler.com/)
captures and cabinet impulse responses.

**Status: early development.** The real-time engine, a gain, a parametric EQ
and offline WAV rendering work today. Live audio, NAM, cabinets and the app's
interface do not exist yet. See [the design and roadmap](docs/DESIGN.md).

## Try it

```sh
cargo run --release -p tonebench-cli -- list
cargo run --release -p tonebench-cli -- render -p presets/example.toml -i guitar.wav -o out.wav
```

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Read [CONTRIBUTING.md](CONTRIBUTING.md) before adding an effect.

## License

[MIT](LICENSE)
