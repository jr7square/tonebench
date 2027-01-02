//! Colours, type and small painted widgets of the chrome.
//!
//! The chrome is quiet on purpose: near-black, no boxes until something is
//! pointed at, and one warm accent, so that the hardware is what one sees.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2,
    Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2, WidgetInfo,
    epaint::text::VariationCoords, pos2, vec2,
};

/// Bars and drawers. Lets a little of the board through.
pub const CHROME: Color32 = Color32::from_rgba_premultiplied(17, 17, 19, 244);
/// The panel that a drawer opens beside itself, a little nearer than [`CHROME`].
pub const DRAWER: Color32 = Color32::from_rgba_premultiplied(24, 24, 26, 246);
/// Pop-ups in front of the board.
pub const RAISED: Color32 = Color32::from_rgba_premultiplied(27, 27, 30, 248);
/// Hairlines.
pub const LINE: Color32 = Color32::from_rgba_premultiplied(22, 22, 22, 22);
/// Behind a pointed-at item.
pub const HOVER: Color32 = Color32::from_rgba_premultiplied(18, 18, 18, 18);
/// Behind a pressed or chosen item.
pub const PRESSED: Color32 = Color32::from_rgba_premultiplied(30, 30, 30, 30);
/// Main text.
pub const TEXT: Color32 = Color32::from_rgb(236, 233, 227);
/// Secondary text; 6:1 or more on [`CHROME`] and [`RAISED`].
pub const MUTED: Color32 = Color32::from_rgb(158, 154, 146);
/// Selection, focus and unsaved changes.
pub const ACCENT: Color32 = Color32::from_rgb(242, 169, 72);
/// Working as it should.
pub const GOOD: Color32 = Color32::from_rgb(112, 214, 138);
/// Destructive actions.
pub const DANGER: Color32 = Color32::from_rgb(255, 128, 112);
/// Shown where the board does not draw.
pub const BACKDROP: Color32 = Color32::from_rgb(24, 23, 23);

/// Corner radius of pop-ups.
pub const ROUND: u8 = 12;

/// Regular text.
#[must_use]
pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Emphasised text.
#[must_use]
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

/// Draws text around its middle, with the same room for every digit, so that it
/// stays put while a number changes.
pub fn figures(painter: &Painter, center: Pos2, text: &str, font: &FontId, color: Color32) {
    let (glyphs, size) = figures_layout(painter.ctx(), text, font, color);
    let corner = center - size / 2.0;
    for (x, glyph) in glyphs {
        painter.galley(corner + vec2(x, 0.0), glyph, color);
    }
}

fn figures_layout(
    ctx: &egui::Context,
    text: &str,
    font: &FontId,
    color: Color32,
) -> (Vec<(f32, Arc<egui::Galley>)>, Vec2) {
    ctx.fonts_mut(|fonts| {
        // The widest digit.
        let room = fonts.glyph_width(font, '4');
        let mut size = vec2(0.0, fonts.row_height(font));
        let glyphs = text.chars().map(|c| {
            let glyph = fonts.layout_no_wrap(c.to_string(), font.clone(), color);
            let own = fonts.glyph_width(font, c);
            let width = if c.is_ascii_digit() { room } else { own };
            let x = size.x + (width - own) / 2.0;
            size.x += width;
            (x, glyph)
        });
        (glyphs.collect(), size)
    })
}

/// A label written with [`figures`].
pub fn figures_label(ui: &mut Ui, text: &str, font: FontId) -> Response {
    let color = ui.visuals().text_color();
    let (_, size) = figures_layout(ui.ctx(), text, &font, color);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    figures(ui.painter(), rect.center(), text, &font, color);
    response
}

/// Installs fonts and styling.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    for (name, weight, family) in [
        ("inter", 430.0, FontFamily::Proportional),
        ("inter", 430.0, FontFamily::Monospace),
        ("inter-strong", 620.0, FontFamily::Name("strong".into())),
    ] {
        let mut data = FontData::from_static(include_bytes!("fonts/Inter.ttf"));
        data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        // What it does not have comes from the fonts of the system.
        fonts.families.insert(family, vec![name.to_owned()]);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    // Those keys zoom the board.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, regular(11.5)),
            (TextStyle::Body, regular(13.5)),
            (TextStyle::Button, regular(13.5)),
            (TextStyle::Heading, strong(16.0)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
        ]
        .into();
        style.animation_time = 0.14;
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.45;
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 7.0);
        style.spacing.window_margin = egui::Margin::same(20);
        style.spacing.menu_margin = egui::Margin::symmetric(10, 7);
        style.spacing.scroll.floating = true;
        let visuals = &mut style.visuals;
        visuals.panel_fill = CHROME;
        visuals.window_fill = RAISED;
        visuals.window_stroke = Stroke::new(1.0, LINE);
        visuals.window_corner_radius = CornerRadius::same(ROUND);
        visuals.menu_corner_radius = CornerRadius::same(8);
        visuals.window_shadow = shadow(28);
        visuals.popup_shadow = shadow(14);
        visuals.extreme_bg_color = Color32::from_rgb(10, 10, 11);
        visuals.weak_text_color = Some(MUTED);
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.32);
        visuals.selection.stroke = Stroke::new(1.5, ACCENT);
        visuals.text_cursor.stroke = Stroke::new(1.5, ACCENT);
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        let widgets = &mut visuals.widgets;
        for (state, fill, text) in [
            (&mut widgets.noninteractive, Color32::TRANSPARENT, TEXT),
            (&mut widgets.inactive, HOVER, TEXT),
            (&mut widgets.hovered, PRESSED, Color32::WHITE),
            (&mut widgets.active, PRESSED, Color32::WHITE),
            (&mut widgets.open, PRESSED, TEXT),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = CornerRadius::same(8);
            state.expansion = 0.0;
        }
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    });
}

fn shadow(blur: u8) -> egui::Shadow {
    egui::Shadow {
        offset: [0, (blur / 3) as i8],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(130),
    }
}

/// Frame of a small pop-up in front of the board.
pub fn pill() -> egui::Frame {
    egui::Frame::new()
        .fill(RAISED)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(10)
        .shadow(shadow(14))
}

/// Line icons, drawn on a 24-unit grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Add gear.
    Plus,
    /// Smaller.
    Minus,
    /// New preset.
    Page,
    /// Open preset.
    Folder,
    /// Save.
    Save,
    /// Save under another name.
    SaveAs,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
    /// Bypass.
    Power,
    /// Exchange a block.
    Swap,
    /// Remove.
    Bin,
    /// Shortcuts.
    Keyboard,
    /// Tuner.
    Tuner,
    /// Search.
    Search,
    /// Close.
    Close,
    /// Gear next to other gear.
    Parallel,
    /// A path that divides.
    Split,
    /// Exchange two lanes.
    SwapLanes,
    /// Pan apart.
    Spread,
    /// Pan to the middle.
    Gather,
    /// Previous.
    Left,
    /// Next, or closed.
    Right,
    /// Opens a list, or open.
    Down,
    /// Not in the set list.
    Star,
    /// In the set list.
    Starred,
    /// Rename.
    Pencil,
    /// Duplicate.
    Copy,
    /// Send elsewhere.
    Export,
    /// Take in from elsewhere.
    Import,
    /// The one in use.
    Check,
    /// MIDI input and mappings (5-pin DIN).
    Midi,
}

/// Paints an icon in the middle of `rect`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    const SIZE: f32 = 18.0;
    let origin = rect.center() - Vec2::splat(SIZE / 2.0);
    let at = |x: f32, y: f32| origin + vec2(x, y) * (SIZE / 24.0);
    let stroke = Stroke::new(1.5, color);
    let line = |points: &[(f32, f32)]| {
        painter.line(points.iter().map(|(x, y)| at(*x, *y)).collect(), stroke);
    };
    let outline = |points: &[(f32, f32)]| {
        let points = points.iter().map(|(x, y)| at(*x, *y)).collect();
        painter.add(Shape::closed_line(points, stroke));
    };
    // Angles in degrees, clockwise from the right.
    let arc = |x: f32, y: f32, radius: f32, from: f32, to: f32| {
        let points = (0..=20)
            .map(|i| {
                let angle = (from + (to - from) * i as f32 / 20.0).to_radians();
                at(x + radius * angle.cos(), y + radius * angle.sin())
            })
            .collect();
        painter.line(points, stroke);
    };
    match icon {
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icon::Minus => line(&[(5.0, 12.0), (19.0, 12.0)]),
        Icon::Page => {
            outline(&[
                (6.0, 3.0),
                (14.0, 3.0),
                (19.0, 8.0),
                (19.0, 21.0),
                (6.0, 21.0),
            ]);
            line(&[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)]);
        }
        Icon::Folder => outline(&[
            (3.0, 5.0),
            (9.0, 5.0),
            (11.5, 8.0),
            (21.0, 8.0),
            (21.0, 19.0),
            (3.0, 19.0),
        ]),
        Icon::Save | Icon::SaveAs => {
            line(&[(12.0, 3.0), (12.0, 15.0)]);
            line(&[(7.5, 10.5), (12.0, 15.0), (16.5, 10.5)]);
            line(&[(4.0, 15.0), (4.0, 20.0), (20.0, 20.0), (20.0, 15.0)]);
            if icon == Icon::SaveAs {
                line(&[(17.0, 5.0), (22.0, 5.0)]);
                line(&[(19.5, 2.5), (19.5, 7.5)]);
            }
        }
        Icon::Undo | Icon::Redo => {
            let flip = |x: f32| if icon == Icon::Undo { x } else { 24.0 - x };
            line(&[(flip(8.0), 5.0), (flip(4.0), 9.0), (flip(8.0), 13.0)]);
            line(&[(flip(4.0), 9.0), (flip(14.5), 9.0)]);
            if icon == Icon::Undo {
                arc(14.5, 14.0, 5.0, -90.0, 90.0);
            } else {
                arc(9.5, 14.0, 5.0, -90.0, -270.0);
            }
            line(&[(flip(14.5), 19.0), (flip(9.0), 19.0)]);
        }
        Icon::Power => {
            line(&[(12.0, 3.0), (12.0, 11.0)]);
            arc(12.0, 13.0, 7.5, -52.0, 232.0);
        }
        Icon::Swap => {
            line(&[(4.0, 8.5), (20.0, 8.5)]);
            line(&[(16.0, 4.5), (20.0, 8.5), (16.0, 12.5)]);
            line(&[(20.0, 16.5), (4.0, 16.5)]);
            line(&[(8.0, 12.5), (4.0, 16.5), (8.0, 20.5)]);
        }
        Icon::Bin => {
            line(&[(4.0, 6.5), (20.0, 6.5)]);
            line(&[(9.0, 6.5), (9.0, 3.5), (15.0, 3.5), (15.0, 6.5)]);
            line(&[(6.0, 6.5), (7.0, 20.5), (17.0, 20.5), (18.0, 6.5)]);
        }
        Icon::Keyboard => {
            outline(&[(2.5, 6.0), (21.5, 6.0), (21.5, 18.0), (2.5, 18.0)]);
            line(&[(8.0, 14.5), (16.0, 14.5)]);
            for x in [6.5, 10.2, 13.8, 17.5] {
                painter.circle_filled(at(x, 10.0), 0.9, color);
            }
        }
        Icon::Tuner => {
            // A tuning fork.
            line(&[(8.0, 3.0), (8.0, 9.5)]);
            line(&[(16.0, 3.0), (16.0, 9.5)]);
            arc(12.0, 9.5, 4.0, 0.0, 180.0);
            line(&[(12.0, 13.5), (12.0, 21.5)]);
        }
        Icon::Search => {
            painter.circle_stroke(at(10.5, 10.5), 6.5 * SIZE / 24.0, stroke);
            line(&[(15.3, 15.3), (20.5, 20.5)]);
        }
        Icon::Parallel => {
            outline(&[(8.0, 3.0), (16.0, 3.0), (16.0, 9.5), (8.0, 9.5)]);
            line(&[(8.0, 6.2), (3.0, 6.2), (3.0, 17.8), (7.0, 17.8)]);
            line(&[(16.0, 6.2), (21.0, 6.2), (21.0, 17.8), (17.0, 17.8)]);
            line(&[(12.0, 14.3), (12.0, 21.3)]);
            line(&[(8.5, 17.8), (15.5, 17.8)]);
        }
        Icon::Split => {
            line(&[(2.5, 12.0), (8.0, 12.0), (13.0, 6.0), (21.0, 6.0)]);
            line(&[(8.0, 12.0), (13.0, 18.0), (21.0, 18.0)]);
            line(&[(18.0, 3.0), (21.0, 6.0), (18.0, 9.0)]);
            line(&[(18.0, 15.0), (21.0, 18.0), (18.0, 21.0)]);
        }
        Icon::SwapLanes => {
            line(&[(8.0, 4.0), (8.0, 20.0)]);
            line(&[(4.0, 8.0), (8.0, 4.0), (12.0, 8.0)]);
            line(&[(16.0, 4.0), (16.0, 20.0)]);
            line(&[(12.0, 16.0), (16.0, 20.0), (20.0, 16.0)]);
        }
        Icon::Spread | Icon::Gather => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            for side in [-1.0, 1.0] {
                let at = |x: f32, y: f32| (12.0 + side * x, y);
                let (tip, back) = if icon == Icon::Spread {
                    (10.0, 6.5)
                } else {
                    (3.0, 6.5)
                };
                line(&[at(3.0, 12.0), at(10.0, 12.0)]);
                line(&[at(back, 8.5), at(tip, 12.0), at(back, 15.5)]);
            }
        }
        Icon::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]),
        Icon::Midi => {
            painter.circle_stroke(at(12.0, 12.0), 8.5 * SIZE / 24.0, stroke);
            // Five pins in the classic lower-arc DIN layout.
            for (x, y) in [
                (7.5, 13.5),
                (9.0, 16.5),
                (12.0, 17.5),
                (15.0, 16.5),
                (16.5, 13.5),
            ] {
                painter.circle_filled(at(x, y), 1.1, color);
            }
        }
        Icon::Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Left => line(&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)]),
        Icon::Right => line(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)]),
        Icon::Down => line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]),
        Icon::Star | Icon::Starred => {
            let tip = |index: u8| {
                let radius = if index.is_multiple_of(2) { 9.5 } else { 4.2 };
                let (sin, cos) = (f32::from(index) * std::f32::consts::PI / 5.0).sin_cos();
                (12.0 + radius * sin, 12.6 - radius * cos)
            };
            let tips: [_; 10] = std::array::from_fn(|index| tip(index as u8));
            if icon == Icon::Starred {
                // Filled in convex pieces: the middle, then each tip.
                let fill = |points: &[(f32, f32)]| {
                    let points = points.iter().map(|(x, y)| at(*x, *y)).collect();
                    painter.add(Shape::convex_polygon(points, ACCENT, Stroke::NONE));
                };
                fill(&[tips[1], tips[3], tips[5], tips[7], tips[9]]);
                for tip in (0..10).step_by(2) {
                    fill(&[tips[(tip + 9) % 10], tips[tip], tips[tip + 1]]);
                }
                let points = tips.iter().map(|(x, y)| at(*x, *y)).collect();
                painter.add(Shape::closed_line(points, Stroke::new(1.5, ACCENT)));
            } else {
                outline(&tips);
            }
        }
        Icon::Pencil => {
            outline(&[
                (4.0, 20.0),
                (5.0, 15.5),
                (16.5, 4.0),
                (20.0, 7.5),
                (8.5, 19.0),
            ]);
            line(&[(14.0, 6.5), (17.5, 10.0)]);
        }
        Icon::Copy => {
            outline(&[(8.0, 8.0), (20.0, 8.0), (20.0, 20.5), (8.0, 20.5)]);
            line(&[
                (16.0, 8.0),
                (16.0, 3.5),
                (4.0, 3.5),
                (4.0, 16.0),
                (8.0, 16.0),
            ]);
        }
        Icon::Export | Icon::Import => {
            let turn = |y: f32| if icon == Icon::Export { y } else { 19.0 - y };
            line(&[(12.0, 3.0), (12.0, 16.0)]);
            line(&[(7.5, turn(7.5)), (12.0, turn(3.0)), (16.5, turn(7.5))]);
            line(&[
                (8.0, 10.5),
                (5.0, 10.5),
                (5.0, 20.5),
                (19.0, 20.5),
                (19.0, 10.5),
                (16.0, 10.5),
            ]);
        }
    }
}

/// A square button with an icon. `label` is its accessible name and tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, keys: &str, enabled: bool) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
        paint_button(ui, rect, &response);
        let color = if response.hovered() || response.has_focus() {
            Color32::WHITE
        } else {
            TEXT.gamma_multiply(0.86)
        };
        paint_icon(ui.painter(), rect, icon, color);
        response.on_hover_ui(|ui| hint(ui, label, keys))
    })
    .inner
}

/// Contents of a tooltip.
pub fn hint(ui: &mut Ui, label: &str, keys: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        if !keys.is_empty() {
            ui.weak(keys);
        }
    });
}

/// Background and focus ring of a painted button.
pub fn paint_button(ui: &Ui, rect: Rect, response: &Response) {
    let fill = if response.is_pointer_button_down_on() {
        PRESSED
    } else if response.hovered() {
        HOVER
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8, fill);
    if response.has_focus() {
        let ring = Stroke::new(1.5, ACCENT);
        (ui.painter()).rect_stroke(rect, 8, ring, StrokeKind::Inside);
    }
}

/// A button that is the obvious choice.
pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let text = egui::RichText::new(label)
        .font(strong(13.5))
        .color(Color32::from_rgb(30, 20, 6));
    ui.add(egui::Button::new(text).fill(ACCENT))
}

/// Paints a key cap and returns its width.
pub fn key_cap(ui: &mut Ui, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), strong(11.5), TEXT);
    let size = vec2((galley.size().x + 14.0).max(24.0), 22.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 5, Color32::from_rgb(12, 12, 13));
    let face = Rect::from_min_max(rect.min, rect.max - vec2(0.0, 2.0));
    painter.rect(
        face,
        5,
        Color32::from_rgb(48, 48, 52),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    let position: Pos2 = face.center() - galley.size() / 2.0;
    painter.galley(pos2(position.x, position.y), galley, TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_as_wide_whatever_its_digits() {
        let harness = crate::app::offscreen::Harness::new([800, 600], 1.0);
        let width = |text: &str| {
            let (_, size) = figures_layout(&harness.ctx, text, &strong(16.0), TEXT);
            size.x
        };
        assert_eq!(width("1.1"), width("8.4"));
        assert_eq!(width("111 ms"), width("409 ms"));
        assert!(width("10.0") > width("9.9"));
    }
}
