//! What the panels of the drawer list.

use eframe::egui::{
    self, Align2, CursorIcon, Id, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};
use tonebench_dsp::{Descriptor, Kind};

use super::{
    super::{
        effects,
        library::models::{Gear, Model},
        pictures,
        style::{self, Icon, paint_button, paint_icon},
    },
    LIST, RAIL, icons,
};
use crate::gear::Stomp;

/// Least height of a row, which fits its picture.
const ROW_HEIGHT: f32 = 88.0;
/// Height of a row with an amp or cab. They are all alike, so that those out of
/// sight cost nothing.
const MODEL_HEIGHT: f32 = 74.0;
const ADD_HEIGHT: f32 = 52.0;
const HEADING_HEIGHT: f32 = 30.0;
/// Where the text of a row starts, after its picture.
const TEXT_LEFT: f32 = 102.0;
/// Between a section and the sides of the list.
const SIDE: f32 = 6.0;

fn section_id(kind: Kind) -> Id {
    Id::unique("gear section").with(kind.plural())
}

/// Gives the row of a section the keyboard.
pub fn focus_section(ctx: &egui::Context, kind: Kind) {
    ctx.memory_mut(|memory| memory.request_focus(section_id(kind)));
}

/// A section in the first panel.
pub struct SectionRow {
    pub kind: Kind,
    pub count: usize,
    pub is_open: bool,
    /// Whether the search found nothing in it.
    pub is_quiet: bool,
    /// From only the icon to all of it.
    pub fullness: f32,
}

impl SectionRow {
    /// Draws it. A click opens or closes the section.
    pub fn show(self, ui: &mut Ui, size: Vec2) -> egui::Response {
        let name = self.kind.plural();
        let whole = ui.allocate_space(size).1;
        // The same one whether the list is wide or slim, so that it keeps focus.
        let response = ui.interact(whole, section_id(self.kind), Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(Role::DisclosureTriangle, true, self.is_open, name)
        });
        let rect = whole.shrink2(vec2(SIDE, 1.0));
        if self.is_open {
            // Reaches over to what it opened.
            let tab = rect.with_max_x(whole.right());
            let corners = egui::CornerRadius {
                nw: 8,
                sw: 8,
                ..egui::CornerRadius::ZERO
            };
            ui.painter().rect_filled(tab, corners, style::PRESSED);
            let middle = pos2(rect.left() + 1.5, rect.center().y);
            let bar = Rect::from_center_size(middle, vec2(3.0, rect.height() - 12.0));
            ui.painter().rect_filled(bar, 1.5, style::ACCENT);
        }
        paint_button(ui, rect, &response);
        let strength = if self.is_quiet { 0.4 } else { 1.0 };
        let icon = if self.is_open {
            style::ACCENT
        } else {
            style::MUTED
        };
        let painter = ui.painter();
        let middle = whole.center().y;
        let place = Rect::from_center_size(
            pos2(whole.left() + RAIL / 2.0, middle),
            Vec2::splat(icons::SIZE),
        );
        icons::paint(painter, place, self.kind, icon.gamma_multiply(strength));
        let strength = strength * self.fullness;
        if strength > 0.0 {
            painter.text(
                pos2(whole.left() + RAIL - 4.0, middle),
                Align2::LEFT_CENTER,
                name,
                style::strong(13.0),
                style::TEXT.gamma_multiply(strength),
            );
            if !self.is_quiet {
                painter.text(
                    pos2(whole.left() + LIST - SIDE - 8.0, middle),
                    Align2::RIGHT_CENTER,
                    self.count,
                    style::regular(11.5),
                    style::MUTED.gamma_multiply(strength),
                );
            }
        }
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if self.fullness > 0.0 {
            return response;
        }
        response.on_hover_ui(|ui| style::hint(ui, name, &self.count.to_string()))
    }
}

/// Says which section the results below it are from.
pub fn heading(ui: &mut Ui, kind: Kind) {
    let size = vec2(ui.available_width(), HEADING_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let text = format!("In {}", kind.plural());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    ui.painter().text(
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        kind.plural(),
        style::strong(12.0),
        style::MUTED,
    );
}

/// A pedal, with what it is and does.
pub fn gear(ui: &mut Ui, effect: &'static Descriptor, draggable: bool) -> egui::Response {
    const PADDING: f32 = 10.0;
    let width = ui.available_width();
    let lines = |text: &str, font, color| {
        let room = width - TEXT_LEFT - PADDING;
        ui.painter().layout(text.to_owned(), font, color, room)
    };
    let mut texts = vec![lines(effect.name, style::strong(13.5), style::TEXT)];
    if let Some(pedal) = effect.inspired_by {
        let text = format!("Inspired by the {pedal}");
        texts.push(lines(&text, style::regular(11.5), style::ACCENT));
    }
    texts.push(lines(effect.about, style::regular(11.5), style::MUTED));
    let gaps = 3.0 * (texts.len() - 1) as f32;
    let height = texts.iter().map(|text| text.size().y).sum::<f32>() + gaps;

    let size = vec2(width, ROW_HEIGHT.max(height + 2.0 * PADDING));
    let sense = if draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, effect.name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    paint_button(ui, rect, &response);
    let picture = Rect::from_center_size(
        pos2(rect.left() + 50.0, rect.center().y),
        vec2(84.0, ROW_HEIGHT - 12.0),
    );
    pictures::paint(ui.painter(), picture, &Gear::from(effect));
    let mut at = pos2(rect.left() + TEXT_LEFT, rect.center().y - height / 2.0);
    for text in texts {
        let below = text.size().y + 3.0;
        ui.painter().galley(at, text, style::TEXT);
        at.y += below;
    }
    if draggable {
        response.on_hover_cursor(CursorIcon::Grab)
    } else {
        response
    }
}

/// What is special about an amp or cab in the list.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    /// The block that is about to be swapped plays it.
    Current,
    /// It was just added.
    New,
}

/// The row of an amp or cab.
pub struct ModelRow {
    pub row: egui::Response,
    /// Whether the player wants it gone.
    pub remove: bool,
}

/// An amp or cab.
pub fn model(ui: &mut Ui, model: &Model, mark: Mark, draggable: bool) -> ModelRow {
    const END: f32 = 38.0;
    let size = vec2(ui.available_width(), MODEL_HEIGHT);
    let sense = if draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, row) = ui.allocate_exact_size(size, sense);
    row.widget_info(|| {
        WidgetInfo::selected(Role::Button, true, mark == Mark::Current, &model.name)
    });
    if !ui.is_rect_visible(rect) {
        return ModelRow { row, remove: false };
    }
    if mark == Mark::Current {
        let tint = style::ACCENT.gamma_multiply(0.09);
        ui.painter().rect_filled(rect, 8, tint);
    }
    paint_button(ui, rect, &row);
    let picture = Rect::from_center_size(
        pos2(rect.left() + 50.0, rect.center().y),
        vec2(84.0, MODEL_HEIGHT - 12.0),
    );
    pictures::paint(ui.painter(), picture, &Gear::from(model));

    let end = Rect::from_center_size(
        pos2(rect.right() - 4.0 - 15.0, rect.center().y),
        Vec2::splat(30.0),
    );
    // On top of the row, so that it gets the click.
    let bin = (!model.included).then(|| {
        let bin = ui.interact(end, row.id.with("remove"), Sense::click());
        let label = format!("Remove {}", model.name);
        bin.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
        bin
    });
    let pointed = row.contains_pointer() || row.has_focus();
    let shows_bin = bin
        .as_ref()
        .is_some_and(|bin| pointed || bin.hovered() || bin.has_focus());
    if let Some(bin) = bin.as_ref().filter(|_| shows_bin) {
        paint_button(ui, end, bin);
        let is_aimed_at = bin.hovered() || bin.has_focus();
        let color = if is_aimed_at {
            style::DANGER
        } else {
            style::MUTED
        };
        paint_icon(ui.painter(), end, Icon::Bin, color);
    } else if mark == Mark::Current {
        paint_icon(ui.painter(), end, Icon::Check, style::ACCENT);
    } else if mark == Mark::New {
        ui.painter().circle_filled(end.center(), 3.5, style::ACCENT);
    }

    // Two lines each at most, however long the name is.
    let keeps_end = !model.included || mark != Mark::None;
    let room = rect.width() - TEXT_LEFT - if keeps_end { END } else { 10.0 };
    let lines = |text: &str, rows, font, color| {
        let mut job = egui::text::LayoutJob::single_section(
            text.to_owned(),
            egui::TextFormat::simple(font, color),
        );
        job.wrap.max_width = room;
        job.wrap.max_rows = rows;
        ui.painter().layout_job(job)
    };
    let name = lines(&model.name, 2, style::strong(13.5), style::TEXT);
    let rows = if name.rows.len() > 1 { 1 } else { 2 };
    let about = lines(&model.about, rows, style::regular(11.5), style::MUTED);
    let height = name.size().y + 3.0 + about.size().y;
    let at = pos2(rect.left() + TEXT_LEFT, rect.center().y - height / 2.0);
    let below = at + vec2(0.0, name.size().y + 3.0);
    ui.painter().galley(at, name, style::TEXT);
    ui.painter().galley(below, about, style::MUTED);

    let remove = bin.is_some_and(|bin| {
        let bin = bin.on_hover_cursor(CursorIcon::PointingHand);
        bin.on_hover_text("Remove from the list").clicked()
    });
    let row = if draggable {
        row.on_hover_cursor(CursorIcon::Grab)
    } else {
        row
    };
    ModelRow { row, remove }
}

/// The way to more amps, cabs or captured pedals.
pub fn add(ui: &mut Ui, effect: &Descriptor, kind: Kind, busy: bool) -> egui::Response {
    let need = effects::file_need(effect);
    let (name, extension) = need.map_or(("", ""), |need| (need.name, need.extension));
    let name = match Stomp::of(kind) {
        Some(stomp) => stomp.name(),
        None if kind == Kind::AmpCab => "amp + cab",
        None => name,
    };
    let size = vec2(ui.available_width(), ADD_HEIGHT);
    let sense = if busy { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let label = format!("Add {name} model");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, !busy, &label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    paint_button(ui, rect, &response);
    let painter = ui.painter();
    let tile = Rect::from_center_size(
        pos2(rect.left() + 50.0, rect.center().y),
        vec2(84.0, ADD_HEIGHT - 12.0),
    );
    painter.rect(
        tile,
        6,
        style::ACCENT.gamma_multiply(0.08),
        Stroke::new(1.0, style::ACCENT.gamma_multiply(0.45)),
        StrokeKind::Inside,
    );
    paint_icon(painter, tile, Icon::Plus, style::ACCENT);
    let title = if busy { "Adding\u{2026}" } else { "Add model" };
    let left = rect.left() + TEXT_LEFT;
    let middle = rect.center().y;
    painter.text(
        pos2(left, middle),
        Align2::LEFT_BOTTOM,
        title,
        style::strong(13.5),
        style::ACCENT,
    );
    painter.text(
        pos2(left, middle + 2.0),
        Align2::LEFT_TOP,
        if Stomp::of(kind).is_some() {
            "From your own NAM captures".to_owned()
        } else {
            format!("From your own .{extension} files")
        },
        style::regular(11.5),
        style::MUTED,
    );
    response
}
