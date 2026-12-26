//! Strips of tape on gear that plays a file, with the file's name on them.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};
use tonebench_engine::FileStatus;

use super::{
    Shell,
    effects::{FileNeed, file_need},
    files::article,
    library::models::label,
    sentence,
    session::Block,
    style,
};

const HEIGHT: f32 = 24.0;
/// Distance from the lower edge of the gear.
const LOW: f32 = 4.0;
/// Width of the gear that is not covered.
const MARGIN: f32 = 52.0;
/// The part of the gear's height, from its lower edge, that has no lettering.
const FREE: f32 = 0.07;
const PAPER: Color32 = Color32::from_rgb(233, 224, 200);
const WARNING_PAPER: Color32 = Color32::from_rgb(246, 178, 150);
const PEN: Color32 = Color32::from_rgb(38, 34, 30);

impl Shell {
    /// Draws the tape of every amp and cab. Clicking it shows the others to choose
    /// from.
    pub(super) fn tapes(&mut self, ui: &Ui, clear: Rect) {
        self.tapes.clear();
        let mut chosen = None;
        for block in self.session.chain() {
            let Some(need) = file_need(block.effect) else {
                continue;
            };
            let Some(gear) = self.stage.block_rect(block.id) else {
                continue;
            };
            let id = egui::Id::unique(("tape", block.id));
            let rect = self.tape(ui, clear, hung(gear), block, (id, need));
            self.tapes.push(rect.0);
            if rect.1 {
                chosen = Some(block.id);
            }
        }
        if let Some(id) = chosen {
            self.selected = Some(id);
            self.choose_model(id);
        }
    }

    /// Draws the tape of an amp or cab in a place on the dashboard.
    pub(super) fn dashboard_tape(&mut self, ui: &Ui, place: Rect, block: &Block) {
        let Some(need) = file_need(block.effect) else {
            return;
        };
        let bottom = place.center().y + HEIGHT / 2.0 + LOW;
        let gear = place.expand2(vec2(MARGIN / 2.0, 0.0)).with_max_y(bottom);
        let id = egui::Id::unique("dashboard tape");
        if self.tape(ui, ui.clip_rect(), gear, block, (id, need)).1 {
            self.choose_model(block.id);
        }
    }

    fn tape(
        &self,
        ui: &Ui,
        clear: Rect,
        gear: Rect,
        block: &Block,
        widget: (egui::Id, FileNeed),
    ) -> (Rect, bool) {
        let status = self.session.file_status(block.id);
        let name = (block.file.as_ref()).map(|file| label(&file.path));
        let text = tape_text(name.as_deref(), status.as_ref(), widget.1);
        tape(ui, clear, gear, &text, status.as_ref(), widget)
    }
}

/// The tape stays readable at any zoom, so on small gear it hangs over the lower
/// edge instead of covering the lettering of the knobs.
fn hung(gear: Rect) -> Rect {
    let over = (HEIGHT + LOW - FREE * gear.height()).max(0.0);
    gear.with_max_y(gear.bottom() + over)
}

fn tape_text(name: Option<&str>, status: Option<&FileStatus>, need: FileNeed) -> String {
    let Some(name) = name else {
        return format!("Choose {} {}\u{2026}", article(need.name), need.name);
    };
    match status {
        Some(FileStatus::Loading) => format!("Loading {name}\u{2026}"),
        Some(FileStatus::Changed) => format!("Changed: {name}"),
        Some(FileStatus::Missing) => format!("Not found: {name}"),
        Some(FileStatus::Failed(_)) => format!("Cannot load {name}"),
        Some(FileStatus::Ready) | None => name.to_owned(),
    }
}

/// Returns where the tape is, and whether it was clicked.
fn tape(
    ui: &Ui,
    clear: Rect,
    gear: Rect,
    text: &str,
    status: Option<&FileStatus>,
    (id, need): (egui::Id, FileNeed),
) -> (Rect, bool) {
    let painter = ui.painter_at(clear);
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.to_owned(), style::strong(12.0), PEN);
    job.wrap = egui::text::TextWrapping::truncate_at_width(gear.width() - MARGIN);
    let galley = painter.layout_job(job);
    let size = vec2(galley.size().x + 26.0, HEIGHT);
    let rect = Rect::from_center_size(gear.center_bottom() - vec2(0.0, HEIGHT / 2.0 + LOW), size);
    let problem = status.is_some_and(FileStatus::is_problem);
    let response = ui
        .interact(rect.intersect(clear), id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));

    let paper = if problem { WARNING_PAPER } else { PAPER };
    let paper = if response.hovered() {
        paper
    } else {
        paper.gamma_multiply(0.94)
    };
    let shadow = Color32::from_black_alpha(90);
    painter.rect_filled(rect.translate(vec2(0.0, 1.5)), 1, shadow);
    painter.rect_filled(rect, 1, paper);
    if response.has_focus() {
        let ring = Stroke::new(2.0, style::ACCENT);
        painter.rect_stroke(rect.expand(2.0), 2, ring, StrokeKind::Outside);
    }
    let at = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect);
    painter.galley(at.min, galley, PEN);

    let clicked = response.clicked();
    let hint = match status {
        None => return (rect, clicked),
        Some(FileStatus::Changed) => {
            "The file is not the one this preset was saved with. Choose it again to accept it."
                .to_owned()
        }
        Some(status) if problem => sentence(status),
        Some(_) => format!("Click to choose another {}", need.name),
    };
    response.on_hover_text(hint);
    (rect, clicked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_gear_keeps_its_lettering_clear_of_the_tape() {
        for height in [80.0, 200.0, 288.0, 368.0, 900.0] {
            let gear = Rect::from_min_size(egui::pos2(10.0, 20.0), vec2(300.0, height));
            let top = hung(gear).bottom() - LOW - HEIGHT;
            let lettering = gear.bottom() - FREE * height;
            assert!(top >= lettering - 0.01, "covered at {height}");
            // It still sticks to the gear.
            assert!(top < gear.bottom(), "loose at {height}");
        }
        let large = Rect::from_min_size(egui::pos2(10.0, 20.0), vec2(700.0, 900.0));
        assert_eq!(hung(large), large);
    }
}
