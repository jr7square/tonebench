# Tonebench

An open source guitar multi-effects app in Rust: build a pedalboard, play
through it live, and load [Neural Amp Modeler](https://www.neuralampmodeler.com/)
captures and cabinet impulse responses.

**Status: early development.** The engine, fourteen effects, NAM and cabinet
loading, live audio on Linux (JACK or PipeWire) and offline rendering work. The
desktop interface is being built. See [the design and roadmap](docs/DESIGN.md).

## Try it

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

[MIT](LICENSE)
