//! Small pictures of gear for lists, made with
//! `render_board --pictures crates/tonebench-app/assets/gear`. Make them again
//! when a design changes.

use eframe::egui::{
    self, Color32, ColorImage, Id, Pos2, Rect, Stroke, StrokeKind, TextureHandle, TextureOptions,
    epaint::RectShape, vec2,
};

use crate::{
    app::{effects, library::models::Gear},
    gear::{self, Look},
    render::StandIn,
    scene::Face,
};

macro_rules! pictures {
    ($($id:literal),* $(,)?) => {
        fn file(id: &str) -> Option<&'static [u8]> {
            match id {
                $($id => Some(include_bytes!(concat!("../../assets/gear/", $id, ".png"))),)*
                _ => None,
            }
        }
    };
}

pictures!(
    "amp-bass",
    "amp-blackface",
    "amp-block",
    "amp-boutique",
    "amp-chime",
    "amp-hardwood",
    "amp-ivory",
    "amp-jazz",
    "amp-lead",
    "amp-orange",
    "amp-plain",
    "amp-plexi",
    "amp-rectifier",
    "amp-stage",
    "amp-steel",
    "amp-tweed",
    "cab",
    "cab-1x10",
    "cab-1x12",
    "cab-1x15",
    "cab-2x12",
    "cab-2x12-diamonds",
    "cab-4x10",
    "cab-4x12",
    "cab-4x12-mesh",
    "cab-4x12-orange",
    "cab-8x10",
    "capstan",
    "cassette",
    "chorus",
    "cloud",
    "compressor",
    "cremona",
    "delay",
    "digital",
    "distortion",
    "dual_delay",
    "emerald",
    "ensemble",
    "eq",
    "escapement",
    "firefly",
    "flanger",
    "fuzz",
    "gain",
    "galilean",
    "gate",
    "glasshouse",
    "grotto",
    "halcyon",
    "hall",
    "meridian",
    "monolith",
    "moonrise",
    "nam",
    "odeon",
    "orrery",
    "overdrive",
    "parabola",
    "pedal-boost",
    "pedal-compressor",
    "pedal-distortion-black",
    "pedal-distortion-blue",
    "pedal-distortion-gold",
    "pedal-distortion-green",
    "pedal-distortion-orange",
    "pedal-distortion-red",
    "pedal-distortion-silver",
    "pedal-distortion-yellow",
    "pedal-equalizer",
    "pedal-fuzz-black",
    "pedal-fuzz-blue",
    "pedal-fuzz-gold",
    "pedal-fuzz-green",
    "pedal-fuzz-orange",
    "pedal-fuzz-red",
    "pedal-fuzz-silver",
    "pedal-fuzz-yellow",
    "pedal-overdrive-black",
    "pedal-overdrive-blue",
    "pedal-overdrive-gold",
    "pedal-overdrive-green",
    "pedal-overdrive-orange",
    "pedal-overdrive-red",
    "pedal-overdrive-silver",
    "pedal-overdrive-yellow",
    "pedal-wah",
    "phaser",
    "ping_pong",
    "plate",
    "regatta",
    "reverb",
    "reverse",
    "ridgeline",
    "rig-bass",
    "rig-blackface",
    "rig-block",
    "rig-boutique",
    "rig-chime",
    "rig-hardwood",
    "rig-ivory",
    "rig-jazz",
    "rig-lead",
    "rig-orange",
    "rig-plain",
    "rig-plexi",
    "rig-rectifier",
    "rig-stage",
    "rig-steel",
    "rig-tweed",
    "room",
    "rotary",
    "shimmer",
    "split",
    "stillwater",
    "tremolo",
    "turbine",
    "vibrato",
    "wah",
    "waterlily",
);

/// Shows a piece of gear as large as fits in `rect`.
pub fn paint(painter: &egui::Painter, rect: Rect, gear: &Gear) {
    let (id, face) = match gear.look {
        Some(look) => (look.id(), gear::captured_face(gear.effect, look)),
        None => (gear.effect.id, gear::face(gear.effect)),
    };
    let scale = (rect.width() / face.size.x).min(rect.height() / face.size.y);
    let body = Rect::from_center_size(rect.center(), vec2(face.size.x, face.size.y) * scale);
    let corner = (face.corner * scale).max(1.0);
    let shade = Color32::from_black_alpha(120);
    painter.rect_filled(body.translate(vec2(0.0, 1.5)), corner, shade);
    if let Some(texture) = texture(painter.ctx(), id) {
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let shape = RectShape::filled(body, corner, Color32::WHITE);
        painter.add(shape.with_texture(texture.id(), whole));
    } else {
        painter.rect_filled(body, corner, Color32::from_gray(70));
    }
    let edge = Stroke::new(1.0, Color32::from_white_alpha(30));
    painter.rect_stroke(body, corner, edge, StrokeKind::Inside);
}

/// All gear, with the pictures that stand in for its artwork until that is painted.
pub fn stand_ins() -> impl Iterator<Item = (&'static Face, StandIn)> {
    let plain = effects::all().map(|effect| (effect.id, gear::face(effect)));
    let captured = Look::all().filter_map(|look| {
        let effect = effects::find(look.effect_id())?;
        Some((look.id(), gear::captured_face(effect, look)))
    });
    let read = |id: &str| {
        let image = decode(file(id)?)?;
        let size = image.resolution().map(|side| side as u32);
        Some((size, bytemuck::cast_slice(image.pixels()).to_vec()))
    };
    plain
        .chain(captured)
        .map(move |(id, face)| (face, (id, read as _)))
}

/// Reads a picture the first time it is seen.
fn texture(ctx: &egui::Context, id: &'static str) -> Option<TextureHandle> {
    let key = Id::unique("gear picture").with(id);
    if let Some(known) = ctx.data(|data| data.get_temp::<TextureHandle>(key)) {
        return Some(known);
    }
    let image = decode(file(id)?)?;
    let options = TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..TextureOptions::LINEAR
    };
    let texture = ctx.load_texture(id, image, options);
    ctx.data_mut(|data| data.insert_temp(key, texture.clone()));
    Some(texture)
}

pub(super) fn decode(file: &[u8]) -> Option<ColorImage> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(file))
        .read_info()
        .ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    let size = [info.width as usize, info.height as usize];
    let rgba = info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight;
    rgba.then(|| ColorImage::from_rgba_unmultiplied(size, &pixels[..info.buffer_size()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_gear_has_a_picture_of_its_shape() {
        let captured = Look::all().map(|look| {
            let effect = effects::find(look.effect_id()).unwrap();
            (look.id(), gear::captured_face(effect, look))
        });
        let plain = effects::all().map(|effect| (effect.id, gear::face(effect)));
        for (id, face) in plain.chain(captured) {
            let image = decode(file(id).expect(id)).expect(id);
            let size = face.size * 1.6;
            let off = [
                size.x - image.resolution()[0] as f32,
                size.y - image.resolution()[1] as f32,
            ];
            assert!(off.iter().all(|v| v.abs() <= 0.5), "{id}: {off:?}");
        }
    }
}
