//! Buttons and keys that show the board larger or smaller.

use eframe::egui::{self, Align2, Area, DragValue, Id, Key, Margin, Modifiers, Order, Rect, vec2};

use super::{
    Shell,
    keys::{Command, shortcut},
    style::{self, Icon, icon_button},
    view::ZOOMS,
};

/// Sizes that the buttons and keys go through, in percent.
const STOPS: [f32; 14] = [
    15.0, 20.0, 25.0, 33.0, 40.0, 50.0, 60.0, 75.0, 90.0, 100.0, 125.0, 150.0, 175.0, 200.0,
];
/// Closer to a stop than this counts as being there.
const THERE: f32 = 0.6;

/// The stop after a size, `steps` further up or down.
fn stop(percent: f32, steps: i8) -> f32 {
    let further = usize::from(steps.unsigned_abs().saturating_sub(1));
    let found = if steps > 0 {
        let mut above = STOPS.iter().filter(|stop| **stop > percent + THERE);
        above.nth(further)
    } else {
        let mut below = STOPS.iter().rev().filter(|stop| **stop < percent - THERE);
        below.nth(further)
    };
    let end = if steps > 0 {
        ZOOMS.end()
    } else {
        ZOOMS.start()
    };
    *found.unwrap_or(end)
}

impl Shell {
    /// Zooms by a number of stops, towards the selected gear if it is in sight.
    pub(super) fn zoom(&mut self, steps: i8) {
        let to = stop(self.stage.view.percent(), steps);
        self.zoom_to(to);
    }

    fn zoom_to(&mut self, percent: f32) {
        let board = self.board_area;
        let selected = self.selected.and_then(|id| self.stage.block_rect(id));
        let middle = selected.map(|rect| rect.center());
        let at = middle.filter(|at| board.contains(*at));
        let at = at.unwrap_or(board.center());
        self.stage.view.zoom_to(percent, at, false);
    }

    /// Shows how large the board is seen, in the corner of the part of it that is
    /// `clear`.
    pub(super) fn zoom_controls(&mut self, ctx: &egui::Context, clear: Rect) {
        let mut command = None;
        let mut chosen = None;
        let fitted = self.stage.view.is_fitted();
        let area = Area::new(Id::unique("zoom"))
            .fixed_pos(clear.right_bottom() - vec2(10.0, 6.0))
            .pivot(Align2::RIGHT_BOTTOM)
            .constrain_to(clear)
            .order(Order::Middle);
        area.show(ctx, |ui| {
            let frame = style::pill().inner_margin(Margin::same(3));
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let main = |key| shortcut(Modifiers::COMMAND, key);
                    let percent = self.stage.view.percent();
                    let (low, high) = (*ZOOMS.start(), *ZOOMS.end());
                    let smaller = percent > low + THERE;
                    let keys = main(Key::Minus);
                    if icon_button(ui, Icon::Minus, "Zoom out", &keys, smaller).clicked() {
                        command = Some(Command::Zoom(-1));
                    }
                    let mut wanted = percent.round();
                    let field = DragValue::new(&mut wanted)
                        .range(low..=high)
                        .speed(0.5)
                        .max_decimals(0)
                        .suffix(" %")
                        .update_while_editing(false);
                    let field = ui.add(field.min_size(vec2(58.0, 28.0)));
                    ui.ctx().accesskit_node_builder(field.id, |node| {
                        node.set_label("Zoom");
                    });
                    if field.changed() && wanted != percent.round() {
                        chosen = Some(wanted);
                    }
                    field.on_hover_ui(|ui| style::hint(ui, "Zoom", "Drag, or click to type"));
                    let larger = percent < high - THERE;
                    let keys = main(Key::Plus);
                    if icon_button(ui, Icon::Plus, "Zoom in", &keys, larger).clicked() {
                        command = Some(Command::Zoom(1));
                    }
                    let color = if fitted { style::ACCENT } else { style::TEXT };
                    let text = egui::RichText::new("Fit").color(color);
                    let fit = ui.add(egui::Button::new(text).min_size(vec2(42.0, 28.0)));
                    fit.widget_info(|| {
                        let label = "Fit the whole chain";
                        egui::WidgetInfo::selected(egui::Role::Button, true, fitted, label)
                    });
                    let hint = if fitted {
                        "The whole chain stays in view"
                    } else {
                        "Show the whole chain"
                    };
                    let keys = main(Key::Num0);
                    let fit = fit.on_hover_ui(|ui| style::hint(ui, hint, &keys));
                    if fit.clicked() {
                        command = Some(Command::Fit);
                    }
                });
            });
        });
        if let Some(percent) = chosen {
            self.zoom_to(percent);
            ctx.request_repaint();
        }
        if let Some(command) = command {
            self.run(ctx, command);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_lead_from_one_end_to_the_other_and_back() {
        let mut percent = *ZOOMS.start();
        for expected in &STOPS[1..] {
            percent = stop(percent, 1);
            assert_eq!(percent, *expected);
        }
        assert_eq!(stop(percent, 1), *ZOOMS.end());
        assert_eq!(stop(*ZOOMS.start(), -1), *ZOOMS.start());
        // From a size in between, which fitting usually is.
        assert_eq!(stop(43.7, 1), 50.0);
        assert_eq!(stop(43.7, -1), 40.0);
        assert_eq!(stop(50.3, 1), 60.0);
    }
}
