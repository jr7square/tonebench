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
must behave the same for any buffer size and at 44.1 to 192 kHz; the tests in
`tonebench-dsp` check every registered effect for this.

## Adding an effect

Implement `Effect` in `crates/tonebench-dsp/src`, add its `Descriptor` to the
`EFFECTS` list of its family (such as `time.rs`), and test what it is supposed to do to the sound.
Effect and parameter identifiers are saved in presets, so they must never change
after a release.
