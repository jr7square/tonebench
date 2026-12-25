# Design

## Goals

A standalone pedalboard for guitar that sounds good, never glitches, and feels
like touching real gear. Linux first, then Windows and macOS. Plays open formats
(NAM captures, WAV impulse responses). Training captures and plugin formats are
out of scope.

## Structure

| Crate | Status | Job |
|---|---|---|
| `tonebench-dsp` | exists | Effects and primitives; no I/O |
| `tonebench-engine` | exists | Chain, edits, presets |
| `tonebench-cli` | exists | Offline rendering |
| `tonebench-app` | in progress | Interface |
| `tonebench-audio` | exists | Devices: JACK on Linux; `cpal` elsewhere is planned |
| `tonebench-captures` | exists | NAM models and cabinet impulse responses |

The engine has two halves joined by lock-free queues. The `Controller` holds the
chain as the player sees it and answers instantly. The `Processor` runs on the
audio thread, crossfades every edit, and sends old effects back to be freed.
Adding, removing, bypassing and swapping are crossfaded; reordering and preset
changes happen behind a brief dip at input and output (8 ms down, 8 ms up,
rounded up to the audio buffer). Delays and reverbs ring out when bypassed or
removed. A final safety stage keeps live output within full scale.

Files load on worker threads and are swapped in when ready. Presets store their
path and hash; a missing or changed file is reported, never silently dropped.

## Interface

The interface is a main feature, not a skin over the engine.

### Real hardware

- Pedals, amps and cabs are objects on a surface, not cards with sliders.
  Enclosures have thickness, bevels, screws, jacks and worn edges.
- One light source for the whole scene. Highlights, reflections and shadows all
  follow it, so a knob's highlight stays put while its pointer turns.
- Materials are computed on the GPU (powder coat, brushed metal, bakelite,
  tolex, grille cloth), so they stay sharp at any size and zoom.
- Controls behave physically: knobs have weight, footswitches travel and click,
  toggles snap, LEDs glow onto the enclosure, tubes warm up with the signal.
- Cables hang between pedals and swing when one is moved.
- All designs are original. No manufacturer names, logos or trade dress.

### Drag and drop

- Picking up a pedal lifts it: it grows slightly, its shadow spreads and softens,
  and it tilts with the direction of travel.
- The pedal stays locked to the pointer. Only lift and tilt are animated, never
  position, because smoothing position feels like lag.
- Neighbours slide aside on springs as soon as the drop position changes. The
  gap shows exactly where the pedal will land.
- Dropping settles with a small, quick bounce. Escape returns it home.
- The sound changes on drop, not while hovering, so dragging never interrupts
  playing.
- Dragging from the browser and dragging a file from the desktop use the same
  motion.

### Speed

| Measure | Target |
|---|---|
| Frame rate | Display refresh rate, tested to 144 Hz |
| Work per frame | Under 4 ms CPU and 4 ms GPU on integrated graphics |
| Response to input | Next frame |
| Window visible after launch | Under 500 ms |
| Idle | No redraws when nothing moves |

Loading models, files and thumbnails never happens on the UI thread. Springs can
be interrupted at any point and keep their velocity; nothing waits for an
animation to finish. Animation is time-based, not frame-based.

### Usable as well as beautiful

Every control works from the keyboard, shows its exact value, accepts typed
values, and resets on double-click. Fine adjustment is always available. Edits
can be undone. Labels meet WCAG AA contrast. Reduced motion is respected.

### Technology

`egui` handles windows, text, input and ordinary panels. The board is drawn by
our own `wgpu` renderer inside it, because stock widgets cannot provide this
look. This is a decision to test, not a given: the prototype in milestone 2 must
meet the targets above, or we move the board to `winit` and `wgpu` directly.

## Roadmap

1. **Foundation** (done): engine, gain, EQ, presets, WAV rendering, CI config.
2. **Interface prototype:** a few pedals on a board with lighting, knobs,
   footswitches, cables and drag and drop, connected to the real engine.
   Judged on feel and measured against the targets.
3. **First playable rig:** live audio on Linux, noise gate, NAM, cab IRs.
4. **Complete board:** browser, presets, undo, meters, tuner.
5. **Core effects:** compressor, drives, chorus, phaser, flanger, tremolo,
   delay, reverb, wah, tap tempo.
6. **Release 0.1:** documentation, packages, redistributable starter content.
7. **Later:** Windows and macOS releases, pitch effects, original amp models,
   more capture formats.
