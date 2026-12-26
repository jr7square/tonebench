//! The controls for the tempo that belong to a pedal: a small box under every delay
//! and tremolo, a section of the dashboard, and the note lengths to choose from.

use eframe::egui::{
    self, Align2, Area, Color32, Id, Margin, Order, Pos2, Rect, RichText, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use tonebench_dsp::Kind;
use tonebench_engine::BlockId;

use super::{
    Shell,
    dashboard::TempoRects,
    note_panel::{self, USUAL},
    notes,
    session::Block,
    style,
    tempo::{Chooser, name, sounding, tapped},
    value,
};
/// How far the box of a pedal reaches over its lower edge, and hangs below it.
const HOLD: f32 = 3.0;
/// Its height in millimetres, and the limits of that in points.
const TALL: f32 = 13.0;
const HEIGHTS: std::ops::RangeInclusive<f32> = 23.0..=36.0;
const GAP: f32 = 8.0;

/// Whether a pedal has the box. Many choruses and phasers are never played in time,
/// so they have these controls only in the dashboard and next to the knob.
fn has_tag(block: &Block) -> bool {
    matches!(block.effect.kind, Kind::Delay | Kind::Tremolo) && !tapped(block).is_empty()
}

fn tag_height(scale: f32) -> f32 {
    (TALL * scale).clamp(*HEIGHTS.start(), *HEIGHTS.end())
}

impl Shell {
    /// Space that the box takes under a pedal which is here.
    pub(super) fn tag_room(&self, block: &Block) -> f32 {
        if has_tag(block) {
            tag_height(self.stage.view.scale()) - HOLD
        } else {
            0.0
        }
    }

    /// Draws the box under every pedal that has one: what its time is, which leads
    /// to all note lengths, and a button to tap the tempo with.
    pub(super) fn tempo_tags(&mut self, ui: &mut Ui, clear: Rect) {
        let mut tap = None;
        let mut choose = None;
        let height = tag_height(self.stage.view.scale());
        for block in self.session.chain() {
            let Some(gear) = self.stage.block_rect(block.id).filter(|_| has_tag(block)) else {
                continue;
            };
            let top = gear.center_bottom() - vec2(0.0, HOLD);
            if !clear.intersects(Rect::from_min_size(
                gear.min,
                gear.size() + vec2(0.0, height),
            )) {
                continue;
            }
            let mut ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(clear)
                    .id_salt(("tempo tag", block.id)),
            );
            ui.set_clip_rect(clear);
            let tag = self.tag(&ui, (top, height, gear.width()), block);
            self.tapes.push(tag.rect.intersect(clear));
            if tag.choose {
                choose = Some((block.id, tapped(block)[0], tag.rect));
            }
            if tag.tap {
                tap = Some(block.id);
            }
        }
        if let Some((id, param, anchor)) = choose {
            self.toggle_chooser(id, param, anchor);
        }
        if let Some(id) = tap {
            self.tap(ui.ctx(), Some(id));
        }
    }

    /// What the display of a pedal can say, the longest first.
    fn time_texts(&self, ui: &Ui, block: &Block) -> [String; 2] {
        if self.tempo.is_waiting(block.id, ui.input(|i| i.time)) {
            return ["Tap again", "Again"].map(str::to_owned);
        }
        let params = tapped(block);
        let write = |short: bool| {
            let texts = params.iter().map(|param| match block.notes[*param] {
                Some(note) if short || params.len() > 1 => note.to_string(),
                Some(note) => name(note),
                None => value::format(&block.effect.params[*param], block.values[*param]),
            });
            texts.collect::<Vec<_>>().join(" | ")
        };
        [write(false), write(true)]
    }

    fn tag(&self, ui: &Ui, (top, height, room): (Pos2, f32, f32), block: &Block) -> Tag {
        const EDGE: f32 = 3.0;
        let painter = ui.painter();
        let size = (height * 0.46).clamp(11.0, 14.0);
        let is_following = tapped(block).iter().any(|p| block.notes[*p].is_some());
        let ink = match (is_following, block.bypassed) {
            (_, true) => style::MUTED,
            (true, false) => style::ACCENT,
            (false, false) => Color32::from_rgb(255, 226, 178),
        };
        let is_tight = room < 95.0;
        let arrow_width = if is_tight { 0.0 } else { 14.0 };
        let padding = if is_tight { 9.0 } else { 16.0 };
        let tap_width = height + if is_tight { 18.0 } else { 24.0 };
        let texts = self.time_texts(ui, block);
        let set = |text: &String| painter.layout_no_wrap(text.clone(), style::strong(size), ink);
        let around = arrow_width + padding + tap_width + 3.0 * EDGE;
        let width = |text: &egui::Galley| text.size().x + around;
        let mut text = set(&texts[0]);
        if width(&text) > room - 6.0 {
            text = set(&texts[1]);
        }
        let least = if is_tight { 0.0 } else { height * 4.4 };
        let size = vec2(width(&text).max(least), height);
        let rect = Rect::from_min_size(top - vec2(size.x / 2.0, 0.0), size);

        let shadow = egui::Shadow {
            offset: [3, 5],
            blur: 9,
            spread: 0,
            color: Color32::from_black_alpha(150),
        };
        painter.add(shadow.as_shape(rect, 5));
        let steel = [
            Color32::from_rgb(116, 118, 124),
            Color32::from_rgb(62, 64, 69),
        ];
        note_panel::raised(painter, rect, 5, steel, false);
        let inner = rect.shrink(EDGE).translate(vec2(0.0, -0.5));
        let button = inner.with_min_x(inner.right() - tap_width);
        let display = inner.with_max_x(button.left() - EDGE);

        let gear = block.effect.name;
        let shown = ui.interact(display, ui.scope_id().with("display"), Sense::click());
        shown.widget_info(|| {
            let times = tapped(block).into_iter().map(|param| {
                let spec = &block.effect.params[param];
                let time = match block.notes[param] {
                    Some(note) => name(note),
                    None => value::format(spec, block.values[param]),
                };
                format!(", {} {time}", spec.name)
            });
            let label = format!("Note length of {gear}{}", times.collect::<String>());
            WidgetInfo::labeled(Role::Button, true, label)
        });
        painter.rect_filled(display, 3, Color32::from_rgb(7, 7, 8));
        let edge = if shown.has_focus() {
            Stroke::new(2.0, style::ACCENT)
        } else if shown.hovered() {
            Stroke::new(1.0, style::ACCENT.gamma_multiply(0.8))
        } else {
            Stroke::new(1.0, Color32::from_rgb(34, 35, 38))
        };
        painter.rect_stroke(display, 3, edge, StrokeKind::Inside);
        let middle = display.center() - vec2(arrow_width / 2.0, 0.0);
        painter.galley(middle - text.size() / 2.0, text, ink);
        if !is_tight {
            let arrow = pos2(display.right() - 10.0, display.center().y);
            let tip = [vec2(-3.5, -1.8), vec2(3.5, -1.8), vec2(0.0, 2.6)].map(|by| arrow + by);
            let faint = ink.gamma_multiply(0.7);
            painter.add(egui::Shape::convex_polygon(
                tip.to_vec(),
                faint,
                Stroke::NONE,
            ));
        }
        let choose = shown.clicked();
        shown.on_hover_ui(|ui| style::hint(ui, "Choose a note length or free time", ""));

        let label = format!("Tap the tempo of {gear}");
        let pressed = note_panel::push_button(ui, button, &label, None);
        let light = self.tag_light(ui, block, is_following);
        let lamp = pos2(button.left() + tap_width * 0.24, button.center().y);
        note_panel::lamp(painter, lamp, height * 0.125, light);
        painter.text(
            pos2(button.left() + tap_width * 0.42, button.center().y),
            Align2::LEFT_CENTER,
            "TAP",
            style::strong((height * 0.42).clamp(10.0, 13.0)),
            style::TEXT,
        );
        let tap = note_panel::is_tapped(ui, &pressed);
        pressed.on_hover_ui(|ui| style::hint(ui, "Click on the beat", ""));
        Tag { rect, choose, tap }
    }

    /// The lamp of a pedal blinks if that follows the tempo, and while it is tapped.
    fn tag_light(&self, ui: &Ui, block: &Block, is_following: bool) -> f32 {
        let is_waiting = self.tempo.is_waiting(block.id, ui.input(|i| i.time));
        if is_following || is_waiting {
            self.tempo.light
        } else {
            0.0
        }
    }

    /// Opens the note lengths next to what was clicked, or closes them again.
    fn toggle_chooser(&mut self, id: BlockId, param: usize, anchor: Rect) {
        let is_open = (self.tempo.chooser).is_some_and(|open| open.id == id);
        self.tempo.chooser = (!is_open).then_some(Chooser {
            id,
            param,
            anchor,
            fresh: true,
        });
    }

    pub(super) fn close_chooser(&mut self, ctx: &egui::Context) {
        self.tempo.chooser = None;
        ctx.request_repaint();
    }

    /// The note lengths, until the player clicks somewhere else. Several can be tried
    /// one after the other.
    pub(super) fn show_chooser(&mut self, ctx: &egui::Context) {
        let Some(chooser) = self.tempo.chooser else {
            return;
        };
        let Some(block) = self.session.block(chooser.id).cloned() else {
            self.tempo.chooser = None;
            return;
        };
        let params = notes::of_tempo(block.effect);
        let param = chooser.param;
        if !params.contains(&param) || self.stage.is_dragging() {
            self.tempo.chooser = None;
            return;
        }
        let spec = &block.effect.params[param];
        let room = ctx.content_rect();
        // Below, so that the gear stays in view, unless there is no room.
        let is_above = chooser.anchor.bottom() + note_panel::HEIGHT + 100.0 > room.bottom();
        let (at, pivot) = if is_above {
            (
                chooser.anchor.center_top() - vec2(0.0, GAP),
                Align2::CENTER_BOTTOM,
            )
        } else {
            (
                chooser.anchor.center_bottom() + vec2(0.0, GAP),
                Align2::CENTER_TOP,
            )
        };
        let area = Area::new(Id::unique("note lengths"))
            .fixed_pos(at)
            .pivot(pivot)
            .constrain_to(room.shrink(6.0))
            .fade_in(false)
            .order(Order::Foreground);
        let mut pick = None;
        let mut other = None;
        let shown = area.show(ctx, |ui| {
            let frame = style::pill().inner_margin(Margin::symmetric(12, 10));
            frame.show(ui, |ui| {
                ui.set_width(note_panel::WIDTH);
                ui.spacing_mut().item_spacing.y = 2.0;
                if params.len() > 1 {
                    other = self.tabs(ui, &block, &params, param);
                    ui.add_space(4.0);
                }
                let note = self.session.note(block.id, param);
                ui.vertical_centered(|ui| {
                    let text = match note {
                        Some((note, _)) => name(note),
                        None => value::format(spec, block.values[param]),
                    };
                    ui.label(RichText::new(text).font(style::strong(16.0)));
                    match note {
                        Some((note, synced)) => {
                            sounding(ui, spec, note, synced);
                        }
                        None => {
                            let text = format!("{} does not follow the tempo", spec.name);
                            ui.label(
                                RichText::new(text)
                                    .font(style::regular(11.5))
                                    .color(style::MUTED),
                            );
                        }
                    };
                });
                ui.add_space(5.0);
                let note = note.map(|(note, _)| note);
                let focus = chooser.fresh && self.by_keyboard;
                pick = note_panel::panel(ui, note, self.tempo.light, focus);
            });
        });
        if let Some(param) = other {
            self.tempo.chooser = Some(Chooser { param, ..chooser });
            ctx.request_repaint();
        }
        if let Some(pick) = pick {
            self.pick(ctx, block.id, param, pick);
        }
        // The click that opened it is not one elsewhere. Neither is one on the same
        // place, which closes it by itself.
        let inside = shown.response.rect.union(chooser.anchor);
        let elsewhere = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|at| !inside.contains(at))
        });
        if elsewhere && !chooser.fresh {
            self.close_chooser(ctx);
        } else if let Some(open) = &mut self.tempo.chooser {
            open.fresh = false;
        }
    }

    /// Names to choose between if a pedal has more than one time. Returns a new choice.
    fn tabs(&self, ui: &mut Ui, block: &Block, params: &[usize], chosen: usize) -> Option<usize> {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        tab_row(ui, rect, block, params, chosen)
    }

    /// The part of the dashboard about the tempo: free time or a note, and a
    /// footswitch to tap with.
    pub(super) fn tempo_section(&mut self, ui: &mut Ui, block: &Block) {
        let Some(rects) = self.dashboard.tempo_rects() else {
            return;
        };
        let params = notes::of_tempo(block.effect);
        let tab = (self.tempo.tab).filter(|(id, param)| *id == block.id && params.contains(param));
        let Some(param) = tab.map(|(_, param)| param).or(params.first().copied()) else {
            return;
        };
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(self.dashboard.rect())
                .id_salt("tempo section"),
        );
        ui.set_clip_rect(ui.clip_rect().intersect(self.dashboard.rect()));
        let ui = &ui;
        self.dashboard_tap(ui, rects, block);

        const SPACE: f32 = 5.0;
        let TempoRects { notes: rect, .. } = rects;
        let head = rect.with_max_y(rect.top() + (rect.height() * 0.17).max(19.0));
        if params.len() > 1 {
            if let Some(param) = tab_row(ui, head, block, &params, param) {
                self.tempo.tab = Some((block.id, param));
                ui.ctx().request_repaint();
            }
        } else {
            let text = format!("{} as a note", block.effect.params[param].name);
            let color = Color32::from_rgb(222, 217, 206);
            let font = style::strong((rect.height() * 0.085).clamp(10.5, 13.0));
            let at = head.center();
            (ui.painter()).text(at, Align2::CENTER_CENTER, text, font, color);
        }
        let grid = rect.with_min_y(head.bottom() + SPACE);
        let size = vec2(
            (grid.width() - 2.0 * SPACE) / 3.0,
            (grid.height() - SPACE) / 2.0,
        );
        let place = |column: f32, row: f32| {
            let offset = vec2(column * (size.x + SPACE), row * (size.y + SPACE));
            Rect::from_min_size(grid.min + offset, size)
        };
        let current = block.notes[param];
        for (index, note) in USUAL.into_iter().enumerate() {
            let place = place((index % 2) as f32, (index / 2) as f32);
            if note_panel::note_button(ui, place, note, current == Some(note)).clicked() {
                self.pick(ui.ctx(), block.id, param, note_panel::Pick::Note(note));
            }
        }
        if note_panel::free_button(ui, place(2.0, 0.0), current.is_none()).clicked() {
            self.pick(ui.ctx(), block.id, param, note_panel::Pick::Free);
        }
        // It stands for whatever is not on the others.
        let other = current.filter(|note| !USUAL.contains(note));
        let word = other.map_or("More".to_owned(), |note| note.to_string());
        let place = place(2.0, 1.0);
        let more = note_panel::word_button(ui, place, "More notes", &word, other.is_some());
        if more.clicked() {
            // Not in the way of the other buttons.
            self.toggle_chooser(block.id, param, rect.expand(6.0));
        }
    }

    fn dashboard_tap(&mut self, ui: &Ui, rects: TempoRects, block: &Block) {
        let id = ui.scope_id().with("tap");
        let button = ui.interact(rects.tap, id, Sense::click());
        let label = format!("Tap the tempo with {}", block.effect.name);
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
        if note_panel::is_tapped(ui, &button) {
            self.dashboard.press_tap();
            self.tap(ui.ctx(), Some(block.id));
        }
        let painter = ui.painter();
        if button.has_focus() || button.hovered() {
            let strength = if button.has_focus() { 1.0 } else { 0.5 };
            let ring = Stroke::new(2.0, style::ACCENT.gamma_multiply(strength));
            painter.circle_stroke(rects.tap.center(), rects.tap.width() / 2.0 + 1.0, ring);
        }
        let is_following = tapped(block).iter().any(|p| block.notes[*p].is_some());
        let light = self.tag_light(ui, block, is_following);
        let lamp = rects.lamp;
        note_panel::lamp(painter, lamp.center(), lamp.width() / 2.0, light);
        let text = if self.tempo.is_waiting(block.id, ui.input(|i| i.time)) {
            "Tap again".to_owned()
        } else {
            format!("Tap  {} BPM", self.shown_tempo())
        };
        let font = style::strong((rects.label.height() * 0.6).clamp(10.5, 14.0));
        let color = Color32::from_rgb(222, 217, 206);
        let at = rects.label.center();
        painter.text(at, Align2::CENTER_CENTER, text, font, color);
        button.on_hover_ui(|ui| style::hint(ui, "Click on the beat", ""));
    }
}

/// What a frame did with the box of a pedal.
struct Tag {
    rect: Rect,
    /// Whether the display was clicked.
    choose: bool,
    tap: bool,
}

fn tab_row(ui: &Ui, rect: Rect, block: &Block, params: &[usize], chosen: usize) -> Option<usize> {
    let mut new = None;
    let width = rect.width() / params.len() as f32;
    for (index, param) in params.iter().enumerate() {
        let left = rect.left() + index as f32 * width;
        let place = rect.with_min_x(left).with_max_x(left + width);
        let spec = &block.effect.params[*param];
        let id = ui.scope_id().with(("tab", *param));
        let tab = ui.interact(place, id, Sense::click());
        let is_chosen = *param == chosen;
        let label = format!("Notes of {}", spec.name);
        tab.widget_info(|| WidgetInfo::selected(Role::Tab, true, is_chosen, &label));
        let color = match (is_chosen, tab.hovered()) {
            (true, _) => style::ACCENT,
            (false, true) => Color32::WHITE,
            (false, false) => style::MUTED,
        };
        let mut job = egui::text::LayoutJob::simple_singleline(
            spec.name.to_owned(),
            style::strong(12.0),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(width - 6.0);
        let galley = ui.painter().layout_job(job);
        let at = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), place);
        ui.painter().galley(at.min, galley, color);
        let line = Stroke::new(if is_chosen { 2.0 } else { 1.0 }, color.gamma_multiply(0.8));
        ui.painter().hline(
            place.shrink2(vec2(4.0, 0.0)).x_range(),
            place.bottom() - 1.0,
            line,
        );
        if tab.has_focus() {
            let ring = Stroke::new(1.5, style::ACCENT);
            ui.painter().rect_stroke(place, 4, ring, StrokeKind::Inside);
        }
        if tab.clicked() {
            new = Some(*param);
        }
    }
    new
}
