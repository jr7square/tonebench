//! Choosing and watching live audio.

use eframe::egui::{
    self, Align, Color32, Id, Layout, Modal, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, WidgetInfo, pos2, vec2,
};
use tonebench_audio::{Event, Port, Ports, Stats};

use super::{
    Shell,
    audio::{Report, State},
    document::{Leave, Popup},
    effects::engine,
    latency::Request,
    meters::{self, Knob, Meters},
    overlay::popup_frame,
    sentence,
    settings::{BUFFERS, FIRST_OUTPUT_GAIN, INPUT_GAINS, OUTPUT_GAINS, PortChoice},
    silent::{self, Silent},
    style::{self, Icon, icon_button, paint_button},
};

/// Choices being made, not yet in effect.
#[derive(Default)]
pub struct AudioPanel {
    input: Option<String>,
    output: Option<[String; 2]>,
    /// Whether to list other applications as well as hardware.
    software: bool,
}

/// What a button in the panel does.
enum Choice {
    Connect(PortChoice),
    Disconnect,
    Refresh,
    Restart,
}

impl Shell {
    /// Connects to the saved ports, if the player has ever chosen some.
    pub fn start_audio(&mut self, ctx: &egui::Context) {
        if let Some(choice) = self.store.settings.ports.clone() {
            // The current stream, if any, is about to stop taking changes.
            self.go_silent();
            self.audio.open(ctx, &choice);
        }
    }

    /// Lets the engine run without a device, so that editing goes on.
    fn go_silent(&mut self) {
        if self.silent.is_none() {
            let (controller, processor) = engine(silent::SAMPLE_RATE, silent::BLOCK);
            self.session.connect(controller);
            self.silent = Some(Silent::start(processor));
        }
    }

    pub(super) fn apply_gains(&mut self) {
        let settings = &self.store.settings;
        (self.session).set_gains(settings.input_gain, settings.output_gain);
        // Follows from what is open, so that sound comes back however the tuner
        // is closed.
        let tuning = self.tuner.is_some();
        self.session.set_muted(tuning && settings.tuner.mute);
    }

    pub(super) fn watch_levels(&mut self, ctx: &egui::Context, now: f64) {
        if self.audio.state == State::Live {
            let levels = self.session.take_levels();
            ctx.request_repaint_after_secs(self.meters.update(levels, now));
        }
    }

    fn audio_failed(&mut self, ctx: &egui::Context, reason: String) {
        self.go_silent();
        self.audio.stop(ctx);
        self.notify(ctx, reason.clone());
        self.audio.state = State::Failed(reason);
    }

    pub(super) fn poll_audio(&mut self, ctx: &egui::Context) {
        while let Some(report) = self.audio.poll() {
            match report {
                Report::Ports(ports) => {
                    if let (Some(Popup::Audio(panel)), Ok(ports)) = (&mut self.popup, &ports)
                        && panel.output.is_none()
                    {
                        let suggested = ports.default_output();
                        panel.output = suggested.map(|pair| pair.map(|port| port.id.clone()));
                    }
                    self.audio.ports = Some(ports);
                }
                Report::Opened(format) => {
                    let rate = format.sample_rate as f32;
                    let (controller, processor) = engine(rate, silent::BLOCK);
                    self.session.connect(controller);
                    // Before the first sound, or it would be too loud.
                    self.apply_gains();
                    self.sync_engine(ctx, ctx.input(|i| i.time));
                    self.meters = Meters::default();
                    self.silent = None;
                    self.audio.play(ctx, processor, rate);
                }
                Report::Refused(error) => self.audio_failed(ctx, sentence(&error)),
                Report::Event(Event::SampleRateChanged(_)) => self.start_audio(ctx),
                Report::Event(Event::ServerShutdown) => {
                    self.audio_failed(ctx, "The audio server stopped".to_owned());
                }
                Report::Event(Event::CallbackPanicked) => {
                    let reason = "An effect stopped working, so audio was switched off";
                    self.audio_failed(ctx, reason.to_owned());
                }
            }
        }
    }

    pub(super) fn open_audio_panel(&mut self, ctx: &egui::Context) {
        let ports = self.store.settings.ports.clone();
        let (input, output) = ports.map(|ports| (ports.input, ports.output)).unzip();
        self.popup = Some(Popup::Audio(AudioPanel {
            input,
            output,
            software: false,
        }));
        self.audio.list(ctx);
    }

    /// The part of the top bar about audio, from right to left.
    pub(super) fn audio_status(&mut self, ui: &mut Ui) {
        let latency = self.audio.stats().map(|stats| milliseconds(&stats));
        let (text, light) = match &self.audio.state {
            State::Off => ("No live audio".to_owned(), None),
            State::Starting => ("Connecting\u{2026}".to_owned(), None),
            State::Live => (latency.unwrap_or("Live".to_owned()), Some(style::GOOD)),
            State::Failed(_) => ("Audio off".to_owned(), Some(style::DANGER)),
        };
        let galley = (ui.painter()).layout_no_wrap(text.clone(), style::regular(12.0), style::TEXT);
        let size = vec2(galley.size().x + 36.0, 28.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let label = format!("Audio settings, {text}");
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
        paint_button(ui, rect, &response);
        let painter = ui.painter();
        let line = Stroke::new(1.0, Color32::from_white_alpha(30));
        painter.rect_stroke(rect, 8, line, StrokeKind::Inside);
        let center = pos2(rect.left() + 14.0, rect.center().y);
        match light {
            Some(color) => {
                painter.circle_filled(center, 7.0, color.gamma_multiply(0.18));
                painter.circle_filled(center, 3.5, color);
            }
            None => {
                painter.circle_stroke(center, 3.5, Stroke::new(1.5, style::ACCENT));
            }
        }
        let at = pos2(center.x + 11.0, rect.center().y - galley.size().y / 2.0);
        painter.galley(at, galley, style::TEXT);
        let hint = match &self.audio.state {
            State::Off => {
                "You will not hear anything until you choose where your guitar and \
                 headphones are. Click to choose."
            }
            State::Starting => "Waiting for the audio server",
            State::Live => "Delay from guitar to headphones. Click for audio settings.",
            State::Failed(reason) => reason,
        };
        let clicked = response.on_hover_text(hint).clicked();
        ui.add_space(10.0);
        self.levels(ui);
        if clicked {
            self.open_audio_panel(ui.ctx());
        }
    }

    /// The knobs for the level of everything, from right to left, with meters
    /// while there is something to measure. They belong to the player's setup, not
    /// to a preset.
    fn levels(&mut self, ui: &mut Ui) {
        let live = self.audio.state == State::Live;
        // Whatever is left after the knobs and a bit of preset name.
        let width = ((ui.available_width() - 2.0 * meters::KNOB_SIZE.x - 170.0) / 2.0).min(110.0);
        let compact = width < 10.0;
        let width = (live && width >= 24.0).then_some(width);
        let advice = if live {
            self.meters.advice().text()
        } else {
            "How loud your guitar goes into the first pedal"
        };
        let settings = &mut self.store.settings;
        if let Some(width) = width {
            meters::show(ui, "Output", &self.meters.output, width, false);
            ui.add_space(4.0);
        }
        let output = Knob {
            name: "Output",
            gain: &mut settings.output_gain,
            range: OUTPUT_GAINS,
            // Quiet, because a double click must never be a shock.
            home: FIRST_OUTPUT_GAIN,
            lit_from: *OUTPUT_GAINS.start(),
            hint: "How loud everything is",
            compact,
        };
        let mut done = output.show(ui);
        ui.add_space(8.0);
        if let Some(width) = width {
            meters::show(ui, "Input", &self.meters.input, width, true).on_hover_text(advice);
            ui.add_space(4.0);
        }
        let input = Knob {
            name: "Input",
            gain: &mut settings.input_gain,
            range: INPUT_GAINS,
            home: 0.0,
            lit_from: 0.0,
            hint: advice,
            compact,
        };
        done |= input.show(ui);
        if done {
            self.store.save();
        }
    }

    /// Returns the panel unless it was closed.
    pub(super) fn audio_panel(
        &mut self,
        ctx: &egui::Context,
        mut panel: AudioPanel,
    ) -> Option<AudioPanel> {
        let modal = Modal::new(Id::unique("audio")).frame(popup_frame(24));
        let response = modal.show(ctx, |ui| {
            ui.set_width(560.0);
            let mut choice = None;
            let mut close = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Audio").font(style::strong(18.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = icon_button(ui, Icon::Close, "Close", "Esc", true).clicked();
                });
            });
            self.health(ui);
            ui.add_space(12.0);
            match &self.audio.ports {
                None => {
                    ui.weak("Looking for audio devices\u{2026}");
                }
                Some(Err(error)) => {
                    ui.colored_label(style::DANGER, sentence(error));
                }
                Some(Ok(ports)) => choose_ports(ui, ports, &mut panel),
            }
            ui.add_space(12.0);
            if self.buffer_choice(ui) {
                choice = Some(Choice::Restart);
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ports = panel.input.clone().zip(panel.output.clone());
                let chosen = ports.map(|(input, output)| PortChoice { input, output });
                let playing = matches!(self.audio.state, State::Live | State::Starting);
                let unchanged = playing && chosen == self.store.settings.ports;
                ui.add_enabled_ui(chosen.is_some() && !unchanged, |ui| {
                    if style::primary_button(ui, "Connect").clicked() {
                        choice = chosen.map(Choice::Connect);
                    }
                });
                if playing && ui.button("Disconnect").clicked() {
                    choice = Some(Choice::Disconnect);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if ui.button("Look again").clicked() {
                        choice = Some(Choice::Refresh);
                    }
                    ui.checkbox(&mut panel.software, "Show other apps");
                });
            });
            (choice, close)
        });
        let closing = response.should_close();
        let (choice, close) = response.inner;
        match choice {
            Some(Choice::Connect(ports)) => {
                let old = self.store.settings.ports.replace(ports);
                let new = self.store.settings.ports.as_ref();
                if old.as_ref().map(|old| &old.output) != new.map(|new| &new.output) {
                    // Other headphones may be much louder.
                    let gain = &mut self.store.settings.output_gain;
                    *gain = gain.min(FIRST_OUTPUT_GAIN);
                }
                self.store.save();
                self.start_audio(ctx);
            }
            Some(Choice::Disconnect) => {
                self.go_silent();
                self.audio.stop(ctx);
            }
            Some(Choice::Refresh) => self.audio.list(ctx),
            Some(Choice::Restart) => {
                self.leave(ctx, Leave::Restart);
                return None;
            }
            None => {}
        }
        (!close && !closing).then_some(panel)
    }

    fn health(&self, ui: &mut Ui) {
        match &self.audio.state {
            State::Off => {
                ui.weak("Nothing is connected until you choose.");
            }
            State::Starting => {
                ui.weak("Connecting\u{2026}");
            }
            State::Failed(reason) => {
                ui.colored_label(style::DANGER, reason);
            }
            State::Live => {
                if let Some(stats) = self.audio.stats() {
                    let dropouts = match stats.xruns {
                        1 => "1 dropout".to_owned(),
                        count => format!("{count} dropouts"),
                    };
                    ui.weak(format!(
                        "{} delay  \u{b7}  {} samples at {} kHz  \u{b7}  {:.0} % of time used  \
                         \u{b7}  {dropouts}",
                        milliseconds(&stats),
                        stats.format.buffer_size,
                        f64::from(stats.format.sample_rate) / 1000.0,
                        stats.load * 100.0,
                    ));
                }
            }
        }
    }

    /// Returns whether to restart.
    fn buffer_choice(&mut self, ui: &mut Ui) -> bool {
        heading(
            ui,
            "Buffer",
            "Smaller is quicker to respond, but may crackle",
        );
        let request = Request::current();
        if let Request::Theirs(value) = &request {
            ui.label(format!("Set to {value} by PIPEWIRE_LATENCY"));
            return false;
        }
        let mut restart = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let before = self.store.settings.buffer;
            for samples in BUFFERS {
                let buffer = &mut self.store.settings.buffer;
                ui.selectable_value(buffer, samples, format!("{samples}"));
            }
            if self.store.settings.buffer != before {
                self.store.save();
            }
            ui.add_space(8.0);
            if let Request::Ours(active) = request
                && active != self.store.settings.buffer
            {
                restart = ui.button("Restart to apply").clicked();
            }
        });
        restart
    }
}

fn milliseconds(stats: &Stats) -> String {
    format!("{:.1} ms", stats.latency.as_secs_f64() * 1000.0)
}

fn heading(ui: &mut Ui, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(style::strong(13.5)));
        ui.label(RichText::new(hint).size(12.0).color(style::MUTED));
    });
}

fn choose_ports(ui: &mut Ui, ports: &Ports, panel: &mut AudioPanel) {
    let shown = |port: &&Port| port.physical || panel.software;
    let inputs: Vec<_> = ports.inputs.iter().filter(shown).collect();
    let outputs: Vec<_> = ports.outputs.iter().filter(shown).collect();
    ui.columns(2, |columns| {
        let ui = &mut columns[0];
        heading(ui, "Guitar", "The jack it is plugged into");
        port_list(ui, "inputs", |ui| {
            let mut device = "";
            for port in &inputs {
                device_name(ui, &mut device, &port.device);
                let chosen = panel.input.as_ref() == Some(&port.id);
                if row(ui, &port.channel, &port.device, chosen) {
                    panel.input = Some(port.id.clone());
                }
            }
            if inputs.is_empty() {
                ui.weak("No inputs found");
            }
        });
        let ui = &mut columns[1];
        heading(ui, "Output", "Headphones or speakers");
        port_list(ui, "outputs", |ui| {
            let mut device = "";
            for (port, label, pair) in pairs(&outputs) {
                device_name(ui, &mut device, &port.device);
                let chosen = panel.output.as_ref() == Some(&pair);
                if row(ui, &label, &port.device, chosen) {
                    panel.output = Some(pair);
                }
            }
            if outputs.is_empty() {
                ui.weak("No outputs found");
            }
        });
    });
}

fn port_list(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::new()
        .fill(Color32::from_rgb(14, 14, 15))
        .corner_radius(8)
        .inner_margin(6);
    frame.show(ui, |ui| {
        ScrollArea::vertical()
            .id_salt(id)
            .max_height(230.0)
            .min_scrolled_height(230.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                add(ui);
            });
    });
}

fn device_name<'a>(ui: &mut Ui, last: &mut &'a str, device: &'a str) {
    if *last != device {
        if !last.is_empty() {
            ui.add_space(8.0);
        }
        *last = device;
        let text = RichText::new(device).size(11.5).color(style::MUTED);
        ui.add(egui::Label::new(text).truncate())
            .on_hover_text(device);
    }
}

fn row(ui: &mut Ui, label: &str, device: &str, chosen: bool) -> bool {
    let size = vec2(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            Role::RadioButton,
            true,
            chosen,
            format!("{device}, {label}"),
        )
    });
    if chosen {
        (ui.painter()).rect_filled(rect, 8, style::ACCENT.gamma_multiply(0.16));
    }
    paint_button(ui, rect, &response);
    let painter = ui.painter();
    let center = pos2(rect.left() + 16.0, rect.center().y);
    let (ring, color) = if chosen {
        painter.circle_filled(center, 3.5, style::ACCENT);
        (style::ACCENT, Color32::WHITE)
    } else {
        (Color32::from_white_alpha(90), style::TEXT)
    };
    painter.circle_stroke(center, 7.0, Stroke::new(1.5, ring));
    painter.text(
        pos2(rect.left() + 32.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        style::regular(13.5),
        color,
    );
    response.clicked()
}

/// Groups outputs into left and right. A single speaker gets both.
fn pairs<'a>(outputs: &[&'a Port]) -> Vec<(&'a Port, String, [String; 2])> {
    let devices = outputs.chunk_by(|a, b| a.device == b.device);
    let pairs = devices.flat_map(|ports| ports.chunks(2));
    pairs
        .map(|pair| match pair {
            [left, right] => (
                *left,
                format!("{} + {}", left.channel, right.channel),
                [left.id.clone(), right.id.clone()],
            ),
            _ => (
                pair[0],
                pair[0].channel.clone(),
                [pair[0].id.clone(), pair[0].id.clone()],
            ),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_are_offered_in_pairs_of_one_device() {
        let port = |device: &str, channel: &str| Port {
            id: format!("{device}:{channel}"),
            device: device.to_owned(),
            channel: channel.to_owned(),
            physical: true,
        };
        let ports = [
            port("A", "1"),
            port("A", "2"),
            port("A", "3"),
            port("B", "Left"),
            port("B", "Right"),
        ];
        let found = pairs(&ports.iter().collect::<Vec<_>>());
        let ids: Vec<_> = found.iter().map(|(_, _, pair)| pair.clone()).collect();
        let expected = [["A:1", "A:2"], ["A:3", "A:3"], ["B:Left", "B:Right"]];
        assert_eq!(ids, expected.map(|pair| pair.map(str::to_owned)));
    }
}
