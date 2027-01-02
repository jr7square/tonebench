# Design

## Goals

A standalone pedalboard for guitar that sounds good, never glitches, and feels
like touching real gear, and a plugin with the same board. Linux first, then Windows and
macOS. Plays open formats (NAM captures, WAV impulse responses). Training captures is out
of scope.

## Structure

| Crate | Status | Job |
|---|---|---|
| `tonebench-dsp` | exists | Effects and primitives; no I/O |
| `tonebench-engine` | exists | Chain, edits, presets |
| `tonebench-cli` | exists | Offline rendering |
| `tonebench-app` | exists | Interface |
| `tonebench-plugin` | experimental | The interface and engine as a VST3 and CLAP plugin |
| `tonebench-audio` | exists | Devices: JACK on Linux, WASAPI and ASIO on Windows, Core Audio on macOS |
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

The input is one instrument, copied to both sides. Every block is mono or stereo,
and mono unless the player says otherwise, in the toolbar under the selected block
or with the M key. It is a property of the block and not a control on its face. A
mono block is like a pedal with one input and one output: it joins what arrives,
also while it is bypassed. A stereo block keeps the sides apart. Switching glides,
so it does not click (`Slot::width` in the engine).

Choruses, phasers, flangers, tremolos and the like move their sides at different
moments. Their average would move far less, so in mono their left side is heard, which is
the whole effect.

Starting settings are chosen to be heard through a clean amp and a cabinet, at the level
of a guitar that is played firmly. Amps even out what changes the level: of 6 dB of
tremolo, a clean amp that is pushed leaves 1 dB. So half of the tremolo's depth is
12 dB. Pedals after a real one keep their circuit; only their knobs start elsewhere.

A stereo capture is two copies of one amp. The second one pauses after two seconds
of identical sides and warms up unheard before it returns. Presets from before this
choice existed are all stereo, as they were heard.

## Classic circuits

Pedals that follow well-known ones are made in one of two ways.

- Escapement, Meridian and Turbine are lists of parts in
  `tonebench-dsp/src/schematics`, played in real time by `live.rs` with the nodal
  DK method. Everything linear is solved when a knob moves; only the nonlinear
  parts are solved at every step, at about 384 kHz. A circuit is cut into stages at
  op-amp outputs, where that changes nothing.
- Pedals with oscillators, delay chips or tape, and the other three drives, are
  written by hand in `tonebench-dsp/src/classic`.

Each cites the published schematic or analysis it follows and says what it leaves
out or assumes. `circuit.rs` is a separate, slow simulator that tests compare the
circuits with. The drives were also compared with recordings of the real pedals, and the
spring and plate reverbs with those of a real tank and a real plate (see below). A drive, fuzz, compressor or wah that
follows a real pedal is only offered if there is a recording to check it against and it
passes; thirty that had none, or failed, were taken out. The echoes, the other reverbs
and modulation have not been checked like that yet. Presets from before open without the
missing pedals, and the app names them. Names and looks are ours. The description
names the pedal that one was inspired by, which says where the circuit comes from and nothing more: Tonebench is
not affiliated with or endorsed by any maker.

### Reverbs and clean delays

- `time/reverb.rs` is one core, a network of sixteen delay lines. A `Voice` in
  `time/rooms.rs` turns it into a room, hall, plate, shimmer or cloud: line lengths,
  diffusion, first reflections and which controls there are. A new space is a new voice.
- The shimmer's octave and fifth go round the loop. Their power is kept below one, so
  it always dies away, whatever the settings.
- `time/echo.rs` does the same for digital, ping-pong and dual delays.
- They are original designs, voiced by measurement only. None copies a product.

### Compared with real gear

Six pedals were fitted to recordings or captures of the real ones. Their sources say
which part values are not the printed ones. The error is the share of the power that is different after the best gain
and delay, with our knobs at the marks of the real ones, or within one and a half of them:

| Ours | Real | Compared with | Same marks | Knobs fitted |
|---|---|---|---|---|
| Emerald | TS808HW Tube Screamer | recording | 0.6 % | 0.5 % |
| Meridian | Boss BD-2 | recording | 0.5 % | 0.4 % |
| Escapement | Fulltone OCD 1.3 | recording | 0.7 % | 0.4 % |
| Halcyon | Klon KTR | recording | 0.5 % | 0.3 % |
| Monolith | Pro Co RAT2 | recording | 0.8 % | 0.9 % |
| Turbine | Boss HM-2 | captures | 0.7 % | 0.8 % |

The RAT2 was only recorded at one setting.

Clean and processed recordings come from the pOD-set (zenodo.org/records/15389653),
EGFxSet (zenodo.org/records/7044411) and a set of the TS808HW; the captures from
github.com/pelennor2170/NAM_models. The spring reverb was compared with a real tank
(zenodo.org/records/3746119). Odeon was fitted to impulse responses of an EMT 140 with its
damper at five places, by Greg Hopkins (Creative Commons Attribution,
github.com/oramics/sampled): it rings as long within about 10 % in most octaves, and its tone is
within 3 dB from 80 Hz to 8 kHz and a little brighter above. None of them is part of this repository. What such numbers
do not say: how the pedal behaves at knob positions that nobody recorded, and that other
units of the same pedal differ from the recorded one by 1 to 2 %.

Default volumes are set so that a guitar with peaks between -9 and -16 dB is about as
loud with a pedal as without (`measure::boost`).

## Tempo and tuner

Presets store a tempo and the note length of every control that follows it. A
note outside a control's range moves by octaves until it fits. The beat light runs
only while something follows the tempo, so an idle app still draws nothing.

New delays start on free time, so adding one sounds the same whatever the tempo is.
Tapping on a pedal that follows nothing sets it to a usual note, together with the
tempo in one undo step. Tapping in the top bar only changes what follows already, and
offers to make the delays follow if none does.

The tuner hears the instrument before any effect and mutes the output by default.
It has no settings but the mute: it names the nearest note at A = 440 Hz, whatever
the tuning, and turns green within 2 cents.
It finds the period, then fits the partials of a stiff string and reports the first.

## Presets

At the first start, a few presets are copied into the library. They are ordinary
presets from then on. The captures and cabinets that come with them are there to
choose from as well, so missing ones are put back at every start, and so are ones that
were cut short. If the first start is interrupted, the next one adds the rest.

Presets are TOML files in `presets`. Deleted ones move to `presets/deleted`. Edits
that were not saved are kept in `drafts`, which is also how work survives a crash.
A `.tonebench` file is a ZIP holding `preset.toml` and its captures; paths inside
it are never used as paths on disk.

The last copy of an edit is only deleted once the edit is somewhere else on disk. So
closing without saving waits until the edits are kept. If they cannot be, as on a full
disk, the player reads why and chooses to try again, to close anyway or to stay.

A preset stores the hash of every file it plays, also if it is saved before they are
loaded. Work on files runs on threads of its own. A bug there is reported and costs one
operation, not all later ones.

`settings.toml` belongs to all running copies of the app. Each changes only what the
player has changed in it, under a lock that the system releases if a copy crashes.

## Amps and cabs

The sections Amps, Amp + Cab and Cabs list every one by itself, and none of them is ever an empty
block that asks for a file. The list is the folder `captures` (`app/library/models.rs`): what
comes with the application, what imported presets brought, and what the player added.

- **Add model**, or dropping a file on the window, copies the file there, so that it
  stays when the original is moved. It is tried out first; one that cannot be played is
  refused and leaves nothing behind. The same contents are kept once, and a file with a
  name that is taken gets a number.
- The name on an amp or cab on the board, or the F key, opens the same list to choose
  another. The knobs stay as they are, and the list stays open to compare.
- **Amp + Cab** has the captures that need no cab after them. Files call nearly everything
  an amp, so unless one clearly says that it is a full rig, Tonebench plays noise through
  it: a speaker lets next to nothing through above 7 kHz (`speaker.rs` in
  `tonebench-captures`).
- **Pedals** can be captured if what they do to a note depends on that note and what came
  right before it: overdrives, distortions, fuzzes, compressors, equalizers, boosts, and
  a wah that is left in one position. Those sections have **Add model** as well. Echoes,
  reverbs, modulation and gates do not, as a NAM model knows no more than the last
  0.1 s or so and has nothing that moves by itself.
- What is added in such a section stays there, whatever the file says it is: it goes into
  a folder of its own, such as `captures/fuzzes`. Other captures that say they are of a
  pedal are sorted by its name. A `.tonebench` file notes the sections in
  `sections.toml`.
- **Normalize** is off for a pedal at first and on for an amp. How loud a pedal was set
  decides how hard it drives what follows.
- Only what the player added can be removed. It is moved to `deleted` next to it, can be
  put back, and is asked about if a preset plays it.
- Presets go on storing a path and hash. Files elsewhere are played from where they are
  and are not listed.
- The folder is read on a thread of its own, which looks for changes every two seconds.

## Interface

The interface is a main feature, not a skin over the engine.

### Gear drawer

- The drawer lists its sections, such as Amps and Overdrives, all in sight at once.
  Clicking one opens a second panel beside the list with what is in it; clicking another
  changes what that panel shows, and clicking the open one closes it (`app/drawer.rs`).
- The second panel scrolls on its own and remembers how far for each section.
- A search looks through everything and shows what it found in the second panel. Clearing
  it leads back to the section that was open.
- In a window without room for both panels and the board, the list shrinks to its icons
  while the second panel is open, and the search moves over to that panel.
- The board gets its new room at once and glides there while the panel slides out.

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
- No cable is dragged. Picking gear up unplugs it, and a cable whose ends move apart is
  unplugged as well. They are plugged in again once everything lies still.
- A faint copy of carried gear, in a lit outline, shows exactly where it would land.
- Where left and right can differ, there are two cables and two sockets. Which
  places those are follows from which blocks are stereo (`app/stereo.rs`), not from
  the sound.
- The chain starts at an input box and ends at an output box. They are part of the
  board, not of the preset. Gear dropped on them goes first or last.
- Pedal designs are original. No maker's names or logos on any gear.
- A NAM block looks like the kind of amp that was captured: its covering, cloth,
  panel and knobs (`gear/amps`). What the file says about itself tells which, then
  its name and folder. If nothing does, it is a head with glowing tubes.
- A captured pedal is drawn as a stompbox (`gear/amps/stomp.rs`). A strip of light on it
  shows what its kind does to a note. Drives take the colour of the pedal they are of.
- A captured head is drawn as a head. One with its cabinet shows its speakers, as a combo
  or a stack, so that it is plain whether a cab has to follow.
- Its knobs are those of an amp: gain, bass, mid, treble and volume. The tone controls
  follow the capture, which has the amp's own ones baked in, and leave its sound
  alone while they point straight up. Gain is how hard the capture is driven.

### Artwork

- Every pedal pictures what it does, and has its own layout, lettering and
  knobs. A design is a layout in `gear/pedals/NAME.rs` and a small shader next to
  it, which paints colour, light, relief and foil once into textures.
- The art is lit like the rest of the pedal, and parts of it glow while the pedal
  is on. It costs nothing per frame beyond reading the textures.
- Painting happens on other threads and in slices of about 4 ms. A pedal must
  never look unfinished: all shaders are compiled right after the start, new gear is
  sketched within its first frame, and its picture stands in if the shader is late.
- Lists, and gear whose shader is late, show pictures of the gear, made with `render_board --pictures
  crates/tonebench-app/assets/gear`. Make them again when a design changes.
- All art is original. No names or logos, and no look-alikes of real pedals.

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

### Overview and dashboard

A chain is one picture. It should be seen as a whole, and still be playable.

- **Fit** picks the rows that show the gear as large as possible with all of it in
  view, and follows every change of the chain, the window and the drawer. It stops at
  20 %, where pedals can still be told apart; longer chains scroll.
- Zooming by hand, from 15 to 200 %, holds until Fit is chosen again. Rows never depend
  on it, so it only moves the camera and gear stays where it is.
- Size and position ease in proportion, so what is under the pointer stays there. The
  picture is drawn anew at every size and always sharp.
- Below 50 % knobs are too small to read and turn. The **dashboard** then slides up with
  the controls of the selected gear, and the small ones on the board cannot be
  turned by accident. It goes again above 56 %, so sizes in between do not make it flicker.
- What decides about the dashboard is the zoom without it. The board does get smaller to
  make room, but keeps its rows, and this can never be a reason to close it.
- While the drawer is open, the dashboard shows only if every section of the drawer still
  fits above it. In smaller windows it waits until the drawer is closed.
- The dashboard is a board with one piece of gear on it, made of the same knobs in the
  same lettering. So turning, fine adjustment, the wheel, reset and undo steps are not
  just alike, they are the same code. It has a renderer of its own, which shares
  pipelines with the board's, so that sliding it does not draw it again.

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

Every control works from the keyboard, shows its value, accepts typed values, and
resets on double-click. Fine adjustment is always available. Edits can be undone. Labels meet WCAG AA contrast. Reduced motion is respected.

### Numbers for players

Knobs read from 0.0 to 10.0, like the dial of an amp. The number is where the knob
points, so 5.0 is the middle, and on an EQ that is neither more nor less. Only what
says something to a player reads otherwise: delay times and pre-delay in whole
milliseconds, reverb decay in seconds, mix and blend as a percentage, pan as left or
right, and modes and switches by name. Low cuts, high cuts, EQ bands and those tone
knobs that are a plain filter are in hertz, on everything but drives. The Input and
Output of the app are in decibels. The rule is in `app/value.rs`, and a test holds all gear to it. A value can still be
typed with its unit, such as `3.5k` or `-6 dB`. Presets, the command line and the effects
use the real values, which are never rounded for being shown.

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
