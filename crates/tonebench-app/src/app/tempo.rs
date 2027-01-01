//! The tempo: tapping it, showing it, and choosing note lengths.

use eframe::egui::{self, DragValue, Response, RichText, Stroke, StrokeKind, Ui, vec2};
use tonebench_dsp::{Kind, ParamSpec};
use tonebench_engine::BlockId;

use super::{
    Shell,
    library::NoticeAction,
    note_panel::{self, Pick},
    notes::{self, Feel, Note, Synced},
    session::{Block, TEMPOS},
    style, value,
};

/// Longest time between taps that belong together, just over a beat at the
/// slowest tempo.
const LONGEST_BEAT: f64 = 2.2;
/// Two taps closer than this are one tap that bounced.
const BOUNCE: f64 = 0.12;
/// A gap this many beats long means that the player stopped and began again.
const PAUSE_BEATS: f64 = 3.0;
/// Most beats averaged.
const BEATS: usize = 8;
/// How far a beat may be from the usual one to be counted.
const TOLERANCE: f64 = 0.18;
/// Beats without a tap after which tapping has ended.
const FINISHED_BEATS: f64 = 1.25;

/// Works out a tempo from taps.
#[derive(Debug, Default)]
pub struct Taps {
    last: Option<f64>,
    /// Seconds between taps, oldest first.
    beats: Vec<f64>,
}

impl Taps {
    /// Takes a tap at a time in seconds. Returns the tempo in beats per minute
    /// from the second tap on.
    pub fn tap(&mut self, now: f64) -> Option<f32> {
        let Some(last) = self.last else {
            self.last = Some(now);
            return None;
        };
        let gap = now - last;
        if (0.0..BOUNCE).contains(&gap) {
            return self.tempo();
        }
        self.last = Some(now);
        let paused = self.beat().is_some_and(|beat| gap > beat * PAUSE_BEATS);
        if !(0.0..=LONGEST_BEAT).contains(&gap) || paused {
            self.beats.clear();
            return None;
        }
        // Two beats that agree with each other but not with those before mean
        // that the player has changed the tempo.
        if let (Some(beat), Some(previous)) = (self.beat(), self.beats.last())
            && is_close(gap, *previous)
            && !is_close(gap, beat)
            && !is_close(*previous, beat)
        {
            self.beats.drain(..self.beats.len() - 1);
        }
        if self.beats.len() == BEATS {
            self.beats.remove(0);
        }
        self.beats.push(gap);
        self.tempo()
    }

    /// Length of the usual beat: the average of those near the median, so that
    /// a missed or extra tap does not count.
    fn beat(&self) -> Option<f64> {
        let mut sorted = self.beats.clone();
        sorted.sort_by(f64::total_cmp);
        // With two, the shorter: a missed tap is likelier than an extra one.
        let median = *sorted.get(sorted.len().checked_sub(1)? / 2)?;
        sorted.retain(|beat| is_close(*beat, median));
        Some(sorted.iter().sum::<f64>() / sorted.len() as f64)
    }

    /// Songs have whole tempos, and fingers are not more precise than that.
    fn tempo(&self) -> Option<f32> {
        let tempo = (60.0 / self.beat()?).round() as f32;
        Some(tempo.clamp(*TEMPOS.start(), *TEMPOS.end()))
    }
}

fn is_close(beat: f64, usual: f64) -> bool {
    (beat - usual).abs() <= usual * TOLERANCE
}

/// A tapped tempo that may still become more precise.
#[derive(Clone, Copy, Debug)]
struct Tapping {
    tempo: f32,
    /// What the session was given at the start. If it has something else now,
    /// the player has moved on.
    applied: f32,
    until: f64,
}

/// Where note lengths are being chosen, next to the gear they are for.
#[derive(Clone, Copy, Debug)]
pub struct Chooser {
    /// The gear and the parameter.
    pub id: BlockId,
    /// Index of the parameter.
    pub param: usize,
    /// What was clicked to get it.
    pub anchor: egui::Rect,
    /// Whether it has only just been opened.
    pub fresh: bool,
}

/// State of the tempo controls.
#[derive(Debug, Default)]
pub struct Tempo {
    taps: Taps,
    tapping: Option<Tapping>,
    /// Time of a beat, to which the light keeps.
    beat: f64,
    /// Until when the light shows a tempo that nothing follows.
    lively_until: f64,
    /// Brightness of that light in this frame.
    pub(super) light: f32,
    /// The gear that was tapped once, and until when a second tap counts.
    waiting: Option<(BlockId, f64)>,
    /// The parameter that the notes in the dashboard are for.
    pub(super) tab: Option<(BlockId, usize)>,
    pub(super) chooser: Option<Chooser>,
}

impl Tempo {
    /// Whether a second tap on this gear is awaited, without which there is no
    /// tempo yet.
    #[must_use]
    pub fn is_waiting(&self, id: BlockId, now: f64) -> bool {
        self.waiting
            .is_some_and(|(tapped, until)| tapped == id && now < until)
    }

    /// Whether a tapped tempo is not final yet.
    #[must_use]
    pub fn is_tapping(&self) -> bool {
        self.tapping.is_some()
    }
}

/// How long the light shows a tempo that nothing follows, after a change.
const LIVELY_SECONDS: f64 = 5.0;
/// Time in which the light fades to a third.
const FADE: f64 = 0.11;
/// After this it is dark.
const FLASH: f64 = 0.45;
/// Time between frames of the fading light, which is too small to need more.
const LIGHT_FRAME: f64 = 1.0 / 30.0;

/// Brightness of the light some seconds after a beat, and when to look again.
fn light(since_beat: f64, beat: f64) -> (f32, f64) {
    let since = since_beat.rem_euclid(beat);
    if since < FLASH {
        let left = (beat - since).min(LIGHT_FRAME);
        ((-since / FADE).exp() as f32, left)
    } else {
        (0.0, beat - since)
    }
}

impl Shell {
    /// Takes a tap. The second one already sets the tempo, so that it is heard
    /// at once. Later ones only make it more precise, which is applied after the
    /// last, because an echo that is retuned on every beat stumbles.
    ///
    /// Whoever taps `on` a pedal expects to hear it there, so that begins to follow
    /// the tempo if it did not.
    pub(super) fn tap(&mut self, ctx: &egui::Context, on: Option<BlockId>) {
        if self.tempo_is_given {
            // There is nothing to tap, but the pedal can follow what is given.
            if let Some(id) = on {
                self.session.commit();
                self.start_following(id);
                self.session.commit();
            }
            return;
        }
        let now = ctx.input(|i| i.time);
        self.tempo.waiting = None;
        self.tempo.beat = now;
        self.tempo.lively_until = now + LIVELY_SECONDS;
        if let Some(tempo) = self.tempo.taps.tap(now) {
            let until = now + 60.0 / f64::from(tempo) * FINISHED_BEATS;
            let applied = match self.tempo.tapping {
                Some(tapping) if tapping.applied == self.session.tempo() => tapping.applied,
                _ => {
                    self.session.commit();
                    self.session.set_tempo(tempo);
                    if on.is_none() {
                        self.offer_following(ctx);
                    }
                    self.session.tempo()
                }
            };
            if let Some(id) = on {
                self.start_following(id);
            }
            self.tempo.tapping = Some(Tapping {
                tempo,
                applied,
                until,
            });
        } else if let Some(id) = on {
            self.tempo.waiting = Some((id, now + LONGEST_BEAT));
            ctx.request_repaint_after_secs(LONGEST_BEAT as f32);
        }
        ctx.request_repaint();
    }

    /// Makes what tapping on a pedal is about follow the tempo: the time of an echo,
    /// or the speed of anything else. If some of it does already, the rest is as the
    /// player wants it.
    fn start_following(&mut self, id: BlockId) {
        let Some(block) = self.session.block(id) else {
            return;
        };
        let params = tapped(block);
        if params.iter().any(|param| block.notes[*param].is_some()) {
            return;
        }
        let tempo = self.session.tempo();
        let choices = params.into_iter().map(|param| {
            let spec = &block.effect.params[param];
            let note = notes::first_choice(block.effect, spec, block.values[param], tempo);
            (param, note)
        });
        for (param, note) in choices.collect::<Vec<_>>() {
            self.session.set_note(id, param, Some(note));
        }
    }

    /// Says why a new tempo is not heard, if there is an echo that could follow it.
    fn offer_following(&mut self, ctx: &egui::Context) {
        let has_delay = self.delays().next().is_some();
        if has_delay && !self.session.uses_tempo() {
            let text = "The tempo is set, but no delay follows it yet.".to_owned();
            self.notify_with(ctx, text, NoticeAction::FollowTempo);
        }
    }

    fn delays(&self) -> impl Iterator<Item = BlockId> + '_ {
        let chain = self.session.chain().iter();
        chain
            .filter(|block| block.effect.kind == Kind::Delay)
            .map(|block| block.id)
    }

    /// Makes every delay follow the tempo, in one step.
    pub(super) fn follow_with_delays(&mut self) {
        self.finish_tapping();
        self.session.commit();
        for id in self.delays().collect::<Vec<_>>() {
            self.start_following(id);
        }
        self.session.commit();
    }

    /// Settles for the tapped tempo and makes it one undo step.
    pub(super) fn finish_tapping(&mut self) {
        if let Some(tapping) = self.tempo.tapping.take()
            && tapping.applied == self.session.tempo()
        {
            self.session.set_tempo(tapping.tempo);
            self.session.commit();
        }
    }

    pub(super) fn poll_tapping(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(Tapping { until, .. }) = self.tempo.tapping {
            if now >= until {
                self.finish_tapping();
            } else {
                ctx.request_repaint_after_secs((until - now) as f32);
            }
        }
    }

    /// The tempo as it was last tapped or set.
    #[must_use]
    pub(super) fn shown_tempo(&self) -> f32 {
        match self.tempo.tapping {
            Some(tapping) => tapping.tempo,
            None => self.session.tempo(),
        }
    }

    /// The tap button with its beat light and the tempo, in one frame. With
    /// `wide`, there is room to say what is tapped.
    pub(super) fn tempo_controls(&mut self, ui: &mut Ui, wide: bool) {
        let given = self.tempo_is_given;
        let controls = ui.add_enabled_ui(!given, |ui| self.own_tempo(ui, wide));
        if given {
            let response = controls.response.interact(egui::Sense::hover());
            response.on_hover_text("The tempo of your project");
        }
    }

    fn own_tempo(&mut self, ui: &mut Ui, wide: bool) {
        let shown = self.shown_tempo();
        self.tempo.light = self.beat_light(ui.ctx(), shown);
        let frame = ui.painter().add(egui::Shape::Noop);
        let label = if wide { "Tap tempo" } else { "Tap" };
        let left = ui.cursor().left();
        let button = note_panel::tap_button(ui, label, self.tempo.light);
        if note_panel::is_tapped(ui, &button) {
            self.tap(ui.ctx(), None);
        }
        let whole = button.rect.with_min_x(left);

        let mut tempo = shown;
        let field = DragValue::new(&mut tempo)
            .range(TEMPOS)
            .speed(0.4)
            .max_decimals(1)
            .custom_formatter(|tempo, _| format!("{} BPM", (tempo * 10.0).round() / 10.0))
            .custom_parser(|text| {
                let text = text.trim().to_lowercase().replace(',', ".");
                text.trim_end_matches("bpm").trim().parse().ok()
            })
            .update_while_editing(false);
        let response = ui.add(field.min_size(vec2(80.0, 30.0)));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label("Tempo");
        });
        if response.drag_started() {
            self.finish_tapping();
            self.session.commit();
        }
        if response.changed() && tempo != shown {
            let fine = ui.input(|i| i.modifiers.shift);
            if response.dragged() && !fine {
                tempo = tempo.round();
            }
            self.finish_tapping();
            self.session.set_tempo(tempo);
            self.tempo.lively_until = ui.input(|i| i.time) + LIVELY_SECONDS;
            if !response.dragged() {
                self.session.commit();
            }
        }
        if response.drag_stopped() {
            self.session.commit();
        }
        let whole = whole.union(response.rect).expand2(vec2(0.0, 1.0));
        let line = Stroke::new(1.0, style::LINE);
        let outline = egui::epaint::RectShape::stroke(whole, 9, line, StrokeKind::Outside);
        ui.painter().set(frame, outline);
        response.on_hover_ui(|ui| style::hint(ui, "Tempo", "Drag, or click to type"));
    }

    /// Brightness of the beat light. It rests when the tempo means nothing, so
    /// that an idle window stays idle.
    fn beat_light(&self, ctx: &egui::Context, tempo: f32) -> f32 {
        let now = ctx.input(|i| i.time);
        let alive = self.session.uses_tempo() || now < self.tempo.lively_until;
        if !alive || self.stage.reduced_motion() {
            return if alive { 0.6 } else { 0.0 };
        }
        let beat = 60.0 / f64::from(tempo);
        let (level, next) = light(now - self.tempo.beat, beat);
        ctx.request_repaint_after_secs(next as f32);
        level
    }

    /// Makes a parameter follow the tempo, or stop following it, in one step.
    pub(super) fn toggle_follow(&mut self, id: BlockId, param: usize) {
        let Some(block) = self.session.block(id) else {
            return;
        };
        let spec = &block.effect.params[param];
        if !notes::can_follow(spec) {
            return;
        }
        let note = match block.notes[param] {
            Some(_) => None,
            None => Some(notes::first_choice(
                block.effect,
                spec,
                block.values[param],
                self.session.tempo(),
            )),
        };
        self.choose_note(id, param, note);
    }

    /// Does what was picked in a [`note_panel::panel`] for a parameter.
    pub(super) fn pick(&mut self, ctx: &egui::Context, id: BlockId, param: usize, pick: Pick) {
        if pick == Pick::Tap {
            self.tap(ctx, Some(id));
            return;
        }
        self.finish_tapping();
        self.choose_note(
            id,
            param,
            match pick {
                Pick::Note(note) => Some(note),
                Pick::Free | Pick::Tap => None,
            },
        );
        ctx.request_repaint();
    }

    pub(super) fn choose_note(&mut self, id: BlockId, param: usize, note: Option<Note>) {
        self.session.commit();
        self.session.set_note(id, param, note);
        self.session.commit();
    }
}

/// The parameters of a pedal that tapping on it is about.
#[must_use]
pub fn tapped(block: &Block) -> Vec<usize> {
    let mut params = notes::of_tempo(block.effect);
    if block.effect.kind == Kind::Delay {
        params.retain(|param| block.effect.params[*param].unit == "ms");
    }
    params
}

/// Name of a note length for reading, such as `1/8 dotted`.
#[must_use]
pub fn name(note: Note) -> String {
    let feel = match note.feel {
        Feel::Straight => "",
        Feel::Dotted => " dotted",
        Feel::Triplet => " triplet",
    };
    format!("1/{}{feel}", note.division)
}

/// What a parameter that follows the tempo does, in full.
#[must_use]
pub fn describe(spec: &ParamSpec, note: Note, synced: Synced) -> String {
    let mut text = name(note);
    if let Some(value) = length(spec, synced) {
        text += &format!(", {value}");
    }
    if synced.octaves != 0 {
        let heard = name(notes::heard(note, synced.octaves));
        text += &format!(", played as {heard}");
    }
    text
}

/// What a note comes to, for times. Where the knob of a speed would point says
/// nothing about a note.
fn length(spec: &ParamSpec, synced: Synced) -> Option<String> {
    (spec.unit == "ms").then(|| value::format(spec, synced.value))
}

/// Second line of the readout of a parameter that follows the tempo: what the
/// note comes to, and whether it had to be moved to fit. Nothing if there is nothing
/// to say.
pub fn sounding(ui: &mut Ui, spec: &ParamSpec, note: Note, synced: Synced) -> Option<Response> {
    let value = length(spec, synced);
    let text = if synced.octaves == 0 {
        RichText::new(value?).color(style::MUTED)
    } else {
        let heard = notes::heard(note, synced.octaves);
        let value = value.map_or(String::new(), |value| format!(": {value}"));
        RichText::new(format!("Out of range, plays {heard}{value}")).color(style::ACCENT)
    };
    Some(ui.label(text.font(style::regular(11.5))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Taps after each of these pauses and returns the last tempo.
    fn tapped(taps: &mut Taps, start: f64, gaps: &[f64]) -> Option<f32> {
        let mut now = start;
        let mut tempo = taps.tap(now);
        for gap in gaps {
            now += gap;
            tempo = taps.tap(now);
        }
        tempo
    }

    #[test]
    fn unsteady_taps_average_out() {
        let mut taps = Taps::default();
        assert_eq!(tapped(&mut taps, 5.0, &[]), None);
        // 92 beats per minute, up to 25 ms off.
        let gaps = [0.667, 0.627, 0.662, 0.645, 0.675, 0.638];
        assert_eq!(tapped(&mut Taps::default(), 1.0, &gaps), Some(92.0));
        assert_eq!(tapped(&mut Taps::default(), 1.0, &[0.5]), Some(120.0));
    }

    #[test]
    fn missed_double_and_late_taps_do_not_count() {
        let steady = [0.5; 4];
        for odd in [&[1.0][..], &[0.05, 0.45], &[0.7], &[0.25, 0.25]] {
            let gaps = [&steady, odd, &[0.5, 0.5]].concat();
            let tempo = tapped(&mut Taps::default(), 0.0, &gaps);
            assert_eq!(tempo, Some(120.0), "{odd:?}");
        }
    }

    #[test]
    fn a_pause_starts_again() {
        let mut taps = Taps::default();
        assert_eq!(tapped(&mut taps, 0.0, &[0.5, 0.5, 0.5]), Some(120.0));
        // Long after, and soon after but too long for a missed beat.
        assert_eq!(tapped(&mut taps, 60.0, &[]), None);
        assert_eq!(taps.tap(60.8), Some(75.0));
        assert_eq!(tapped(&mut taps, 60.8 + 2.1, &[]), Some(75.0));
        let mut taps = Taps::default();
        tapped(&mut taps, 0.0, &[0.4, 0.4]);
        assert_eq!(tapped(&mut taps, 2.1, &[]), None);
        assert_eq!(taps.tap(2.7), Some(100.0));
    }

    #[test]
    fn a_new_tempo_takes_over_without_a_pause() {
        let gaps = [0.5, 0.5, 0.5, 0.5, 0.5, 0.8, 0.8, 0.8];
        assert_eq!(tapped(&mut Taps::default(), 0.0, &gaps), Some(75.0));
    }

    #[test]
    fn extremes_stay_in_range() {
        assert_eq!(
            tapped(&mut Taps::default(), 0.0, &[0.13, 0.13]),
            Some(300.0)
        );
        assert_eq!(tapped(&mut Taps::default(), 0.0, &[2.1, 2.1]), Some(30.0));
        // A clock that jumps back does no harm.
        let mut taps = Taps::default();
        assert_eq!(tapped(&mut taps, 9.0, &[0.5, -3.0]), None);
        assert_eq!(taps.tap(7.0), Some(120.0));
    }

    #[test]
    fn the_light_flashes_on_the_beat_and_then_sleeps() {
        let (on, _) = light(4.0, 0.5);
        let (off, next) = light(4.46, 0.5);
        assert!(on > 0.99 && off == 0.0);
        assert!((next - 0.04).abs() < 1e-9);
        // A beat takes few frames.
        let mut now = 0.0;
        let frames = std::iter::from_fn(|| {
            now += light(now, 0.8).1;
            (now < 0.79).then_some(())
        });
        assert!(frames.count() < 16);
    }
}
