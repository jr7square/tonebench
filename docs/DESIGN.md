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
| `tonebench-app` | exists | Interface |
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

## Routing

A split is a block with two lanes. The signal is copied into both and mixed again
after them, with level and pan per lane. On the board it is two boxes: a Y-split
where the lanes begin and a reverse Y where they join. Lanes hold any gear,
including more splits, which covers parallel pedals, wet/dry rigs and two amps in
stereo. Removing a split keeps the gear of both lanes, in series.

The chain stays one flat list: a split, then its lane A, then its lane B. Every
block says which lane it is in. Lanes are delay-aligned using `Effect::latency`.
Splits nest up to 3 deep, and a rig holds 32 blocks, counting splits.

Pan is a balance control. A bypassed split plays lane A alone, like an A/B box,
because passing the dry signal could send an instrument without an amp to the
speakers. Inserting a split is crossfaded. Removing one uses the short dip if both
lanes hold active gear.

On the board, lane A is orange and lane B is blue, on the boxes and the cables. A
row never breaks inside a split: if a split is too wide, each lane wraps between
its boxes.

## Stereo

The input is one instrument, copied to both sides; everything after it is stereo.
Modulation, echo and reverb widen a mono signal by default. A NAM capture is mono,
so it runs twice, once per side, while the sides differ. The second one pauses after
two seconds of identical sides and warms up unheard before it returns. Its Stereo
switch averages the sides into one amp instead, which halves the processor time.

## Classic circuits

Eight pedals in `tonebench-dsp/src/classic` follow the circuits of well-known
ones. Each solves its published schematic, cited in its module. Tests compare it
with a simulation of that whole schematic, `circuit.rs`, which is slow and simple:
response within 1 dB from 80 Hz to 6 kHz, strong harmonics within 2 dB, aliases
below -60 dB. None has been compared with a real pedal. Names and looks are ours.

## Tempo and tuner

Presets store a tempo and the note length of every control that follows it. A
note outside a control's range moves by octaves until it fits. The beat light runs
only while something follows the tempo, so an idle app still draws nothing.

The tuner hears the instrument before any effect and mutes the output by default.
It finds the period, then fits the partials of a stiff string and reports the first.

## Presets

At the first start, a few presets and the captures they use are copied into the
library. They are ordinary presets from then on.

Presets are TOML files in `presets`. Deleted ones move to `presets/deleted`. Edits
that were not saved are kept in `drafts`, which is also how work survives a crash.
A `.tonebench` file is a ZIP holding `preset.toml` and its captures; paths inside
it are never used as paths on disk.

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
- Cables are stiff: they go along with the gear and never swing.
- Where left and right can differ, there are two cables and two sockets. Which
  places those are follows from the effects and their settings (`app/stereo.rs`),
  not from the sound.
- The chain starts at an input box and ends at an output box. They are part of the
  board, not of the preset. Gear dropped on them goes first or last.
- All designs are original. No manufacturer names, logos or trade dress.

### Artwork

- Every pedal pictures what it does, and has its own layout, lettering and
  knobs. A design is a layout in `gear/pedals/NAME.rs` and a small shader next to
  it, which paints colour, light, relief and foil once into textures.
- The art is lit like the rest of the pedal, and parts of it glow while the pedal
  is on. It costs nothing per frame beyond reading the textures.
- Painting happens on other threads and in slices of about 4 ms. Until it is done
  a pedal shows its bare finish.
- Lists show pictures of the gear, made with `render_board --pictures
  crates/tonebench-app/assets/gear`. Make them again when a design changes.
- All art is original. No names, logos or look-alikes of real products.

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
look. This meets the targets on a fast GPU. If it does not on integrated graphics or
in daily use, the board moves to `winit` and `wgpu` directly.

## Roadmap

1. **Foundation** (done): engine, presets, WAV rendering, CI config.
2. **Interface** (built): hardware rendering, drag and drop, drawer, undo, meters.
   Still to be judged by hand, and measured on integrated graphics.
3. **Playable rig** (built): live audio on Linux, NAM, cabinets and the core
   effects. Still to be played and voiced by ear.
4. **Rigs** (built): splits and parallel lanes, tuner, tap tempo and synced times,
   preset library. Still to be judged by ear and by hand.
5. **Release 0.1:** documentation, packages, redistributable starter content.
6. **Later:** Windows and macOS releases, pitch effects, original amp models,
   more capture formats.
