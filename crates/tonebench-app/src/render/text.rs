//! Glyphs as signed distance fields, packed into one texture on demand.

use std::collections::HashMap;

use eframe::wgpu;
use glam::Vec2;
use ttf_parser::{GlyphId, OutlineBuilder, Tag};

use crate::scene::Font;

const ATLAS_SIZE: u32 = 2048;
/// Distance range in texels on each side of an outline; `SDF_RANGE` in
/// `print.wgsl` is twice this.
const SPREAD: f32 = 8.0;
/// Extra space between letters, in ems.
const TRACKING: f32 = 0.035;

/// Names are printed larger than labels, so they need more detail.
fn texels_per_em(font: Font) -> f32 {
    match font {
        Font::Plain | Font::Bold => 64.0,
        _ => 128.0,
    }
}

/// Roughly how much wider a glyph's quad is than its ink.
#[cfg(test)]
pub(super) fn halo(font: Font, cap_height: f32) -> f32 {
    2.0 * SPREAD / texels_per_em(font) * cap_height / 0.72
}

fn parse(font: Font) -> ttf_parser::Face<'static> {
    macro_rules! file {
        ($name:literal) => {
            include_bytes!(concat!("../../assets/fonts/", $name, ".ttf"))
        };
    }
    let data: &[u8] = match font {
        Font::Plain | Font::Bold => file!("Montserrat"),
        Font::Audiowide => file!("Audiowide"),
        Font::Bangers => file!("Bangers"),
        Font::Chango => file!("Chango"),
        Font::CinzelDecorative => file!("CinzelDecorative"),
        Font::Limelight => file!("Limelight"),
        Font::Michroma => file!("Michroma"),
        Font::Monoton => file!("Monoton"),
        Font::Orbitron => file!("Orbitron"),
        Font::Pacifico => file!("Pacifico"),
        Font::RacingSansOne => file!("RacingSansOne"),
        Font::Shrikhand => file!("Shrikhand"),
    };
    let mut face = ttf_parser::Face::parse(data, 0).expect("the bundled fonts are valid");
    let weight = if font == Font::Plain { 600.0 } else { 800.0 };
    // The result only says whether the font has different weights.
    let _ = face.set_variation(Tag::from_bytes(b"wght"), weight);
    face
}

/// A glyph placed on a label, in millimetres from the label's centre.
#[derive(Clone, Copy, Debug)]
pub(super) struct PlacedGlyph {
    pub center: Vec2,
    pub half: Vec2,
    /// Left, top, right and bottom texture coordinates.
    pub uv: [f32; 4],
}

#[derive(Clone, Copy)]
struct Glyph {
    advance: f32,
    /// Centre and half size of the quad in ems, Y down. `None` for spaces.
    quad: Option<(Vec2, Vec2, [f32; 4])>,
}

pub(super) struct GlyphAtlas {
    faces: HashMap<Font, ttf_parser::Face<'static>>,
    glyphs: HashMap<(char, Font), Glyph>,
    kerning: HashMap<(char, char, Font), f32>,
    texels: Vec<u8>,
    dirty: bool,
    full: bool,
    cursor: [u32; 2],
    row_height: u32,
}

impl GlyphAtlas {
    pub fn new() -> Self {
        Self {
            faces: HashMap::new(),
            glyphs: HashMap::new(),
            kerning: HashMap::new(),
            texels: vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize],
            dirty: true,
            full: false,
            cursor: [0, 0],
            row_height: 0,
        }
    }

    pub fn create_texture(device: &wgpu::Device) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("board glyphs"),
            size: extent(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    /// Makes room if the last frame ran out of it.
    pub fn begin_frame(&mut self) {
        if self.full {
            self.glyphs.clear();
            self.texels.fill(0);
            self.cursor = [0, 0];
            self.row_height = 0;
            self.full = false;
            self.dirty = true;
        }
    }

    /// Whether the last frame needed more letters than fit.
    pub fn is_full(&self) -> bool {
        self.full
    }

    /// Sends new glyphs to the GPU.
    pub fn upload(&mut self, queue: &wgpu::Queue, texture: &wgpu::Texture) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        queue.write_texture(
            texture.as_image_copy(),
            &self.texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE),
                rows_per_image: None,
            },
            extent(),
        );
    }

    /// Lays out one centred line and passes each visible glyph to `place`.
    pub fn layout(
        &mut self,
        text: &str,
        cap_height: f32,
        font: Font,
        mut place: impl FnMut(PlacedGlyph),
    ) {
        let face = self.faces.entry(font).or_insert_with(|| parse(font));
        let em = f32::from(face.units_per_em());
        let cap = f32::from(face.capital_height().unwrap_or(700)) / em;
        let size = cap_height / cap;
        let width = self.advance(text, font, |_, _| {});
        self.advance(text, font, |x, glyph| {
            if let Some((center, half, uv)) = glyph.quad {
                place(PlacedGlyph {
                    center: (Vec2::new(x - width / 2.0, cap / 2.0) + center) * size,
                    half: half * size,
                    uv,
                });
            }
        });
    }

    /// Walks the line in ems and returns its width.
    fn advance(&mut self, text: &str, font: Font, mut visit: impl FnMut(f32, Glyph)) -> f32 {
        let mut x = 0.0;
        let mut previous = None;
        for character in text.chars() {
            if let Some(previous) = previous {
                x += TRACKING + self.kern(previous, character, font);
            }
            let glyph = self.glyph(character, font);
            visit(x, glyph);
            x += glyph.advance;
            previous = Some(character);
        }
        x
    }

    fn kern(&mut self, left: char, right: char, font: Font) -> f32 {
        let face = self.faces.entry(font).or_insert_with(|| parse(font));
        *self
            .kerning
            .entry((left, right, font))
            .or_insert_with(|| kerning(face, left, right).unwrap_or(0.0))
    }

    fn glyph(&mut self, character: char, font: Font) -> Glyph {
        if let Some(glyph) = self.glyphs.get(&(character, font)) {
            return *glyph;
        }
        let texels = texels_per_em(font);
        let face = self.faces.entry(font).or_insert_with(|| parse(font));
        let id = face.glyph_index(character).unwrap_or(GlyphId(0));
        let em = f32::from(face.units_per_em());
        let mut outline = Outline::new(texels / em);
        let advance = f32::from(face.glyph_hor_advance(id).unwrap_or(0)) / em;
        let quad = face.outline_glyph(id, &mut outline).and_then(|_| {
            let low = (outline.low - SPREAD).floor();
            let size = ((outline.high + SPREAD).ceil() - low).as_uvec2();
            let origin = self.allocate(size.x, size.y)?;
            outline.rasterize(low, size.x, size.y, |x, y, value| {
                let index = (origin[1] + y) * ATLAS_SIZE + origin[0] + x;
                self.texels[index as usize] = value;
            });
            self.dirty = true;
            let half = size.as_vec2() / 2.0;
            let start = Vec2::new(origin[0] as f32, origin[1] as f32) / ATLAS_SIZE as f32;
            let end = start + size.as_vec2() / ATLAS_SIZE as f32;
            Some((
                (low + half) / texels,
                half / texels,
                [start.x, start.y, end.x, end.y],
            ))
        });
        let glyph = Glyph { advance, quad };
        self.glyphs.insert((character, font), glyph);
        glyph
    }

    fn allocate(&mut self, width: u32, height: u32) -> Option<[u32; 2]> {
        if self.cursor[0] + width > ATLAS_SIZE {
            self.cursor = [0, self.cursor[1] + self.row_height];
            self.row_height = 0;
        }
        if self.cursor[1] + height > ATLAS_SIZE || width > ATLAS_SIZE {
            self.full = true;
            return None;
        }
        let origin = self.cursor;
        self.cursor[0] += width;
        self.row_height = self.row_height.max(height);
        Some(origin)
    }
}

fn extent() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: ATLAS_SIZE,
        height: ATLAS_SIZE,
        depth_or_array_layers: 1,
    }
}

/// Pair adjustment in ems from the font's `GPOS` table.
fn kerning(face: &ttf_parser::Face<'_>, left: char, right: char) -> Option<f32> {
    use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
    let (left, right) = (face.glyph_index(left)?, face.glyph_index(right)?);
    let gpos = face.tables().gpos?;
    let kern = Tag::from_bytes(b"kern");
    for feature in gpos.features.into_iter().filter(|f| f.tag == kern) {
        for index in feature.lookup_indices {
            let lookup = gpos.lookups.get(index)?;
            for subtable in lookup.subtables.into_iter::<PositioningSubtable<'_>>() {
                let PositioningSubtable::Pair(pair) = subtable else {
                    continue;
                };
                let Some(covered) = pair.coverage().get(left) else {
                    continue;
                };
                let adjustment = match pair {
                    PairAdjustment::Format1 { sets, .. } => {
                        sets.get(covered).and_then(|set| set.get(right))
                    }
                    PairAdjustment::Format2 {
                        classes, matrix, ..
                    } => matrix.get((classes.0.get(left), classes.1.get(right))),
                };
                if let Some((first, _)) = adjustment {
                    return Some(f32::from(first.x_advance) / f32::from(face.units_per_em()));
                }
            }
        }
    }
    None
}

/// A glyph outline flattened to short lines, in texels with Y down.
struct Outline {
    scale: f32,
    lines: Vec<[Vec2; 2]>,
    start: Vec2,
    last: Vec2,
    low: Vec2,
    high: Vec2,
}

impl Outline {
    fn new(scale: f32) -> Self {
        Self {
            scale,
            lines: Vec::new(),
            start: Vec2::ZERO,
            last: Vec2::ZERO,
            low: Vec2::MAX,
            high: Vec2::MIN,
        }
    }

    fn point(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new(x, -y) * self.scale
    }

    fn line(&mut self, to: Vec2) {
        // Short pieces, so overlapping contours can be cut out precisely.
        let pieces = (self.last.distance(to) / 1.5).ceil().max(1.0) as u32;
        let from = self.last;
        for i in 1..=pieces {
            let next = from.lerp(to, i as f32 / pieces as f32);
            self.lines.push([self.last, next]);
            self.last = next;
        }
        self.low = self.low.min(to);
        self.high = self.high.max(to);
    }

    fn curve(&mut self, length: f32, at: impl Fn(f32) -> Vec2) {
        let pieces = (length / 1.5).ceil().max(2.0) as u32;
        for i in 1..=pieces {
            self.line(at(i as f32 / pieces as f32));
        }
    }

    fn winding(&self, p: Vec2) -> i32 {
        self.lines
            .iter()
            .filter(|[a, b]| (a.y <= p.y) != (b.y <= p.y))
            .filter(|[a, b]| a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) > p.x)
            .map(|[a, b]| if b.y > a.y { 1 } else { -1 })
            .sum()
    }

    /// Writes distances as bytes, 128 on the outline and more inside.
    fn rasterize(&self, low: Vec2, width: u32, height: u32, mut write: impl FnMut(u32, u32, u8)) {
        let mut nearest = vec![SPREAD; (width * height) as usize];
        for [a, b] in &self.lines {
            let along = *b - *a;
            if along.length_squared() == 0.0 {
                continue;
            }
            // Variable fonts overlap their strokes; hide edges inside the shape.
            let middle = a.midpoint(*b);
            let out = along.perp().normalize() * 0.05;
            if self.winding(middle + out) != 0 && self.winding(middle - out) != 0 {
                continue;
            }
            let from = (a.min(*b) - low - SPREAD).max(Vec2::ZERO).as_uvec2();
            let to = (a.max(*b) - low + SPREAD).as_uvec2();
            for y in from.y..=to.y.min(height - 1) {
                for x in from.x..=to.x.min(width - 1) {
                    let p = low + Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let t = ((p - *a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                    let cell = &mut nearest[(y * width + x) as usize];
                    *cell = cell.min(p.distance(*a + along * t));
                }
            }
        }
        for y in 0..height {
            for x in 0..width {
                let p = low + Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let distance = nearest[(y * width + x) as usize] / SPREAD;
                let signed = if self.winding(p) != 0 {
                    distance
                } else {
                    -distance
                };
                write(x, y, (127.5 + 127.5 * signed) as u8);
            }
        }
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.point(x, y);
        self.last = self.start;
        self.low = self.low.min(self.start);
        self.high = self.high.max(self.start);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.line(self.point(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.last, self.point(x1, y1), self.point(x, y));
        self.curve(a.distance(b) + b.distance(c), |t| {
            a.lerp(b, t).lerp(b.lerp(c, t), t)
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (
            self.last,
            self.point(x1, y1),
            self.point(x2, y2),
            self.point(x, y),
        );
        self.curve(a.distance(b) + b.distance(c) + c.distance(d), |t| {
            let (ab, bc, cd) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
            ab.lerp(bc, t).lerp(bc.lerp(cd, t), t)
        });
    }

    fn close(&mut self) {
        self.line(self.start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_centred_and_as_tall_as_asked() {
        let mut atlas = GlyphAtlas::new();
        let mut low = Vec2::MAX;
        let mut high = Vec2::MIN;
        atlas.layout("HIH", 4.0, Font::Bold, |g| {
            // Remove the distance field's margin from the quad.
            let margin = SPREAD / texels_per_em(Font::Bold) * 4.0 / 0.7;
            low = low.min(g.center - g.half + margin);
            high = high.max(g.center + g.half - margin);
        });
        assert!((high.y - low.y - 4.0).abs() < 0.3, "{low} {high}");
        assert!((low + high).abs().max_element() < 0.3, "{low} {high}");
    }

    #[test]
    fn overlapping_strokes_leave_no_seams_inside_letters() {
        let mut atlas = GlyphAtlas::new();
        for character in ('A'..='Z').chain('a'..='z').chain('0'..='9') {
            let Some((_, _, uv)) = atlas.glyph(character, Font::Bold).quad else {
                panic!("{character} has no outline");
            };
            let texel = |v: f32| (v * ATLAS_SIZE as f32).round() as u32;
            // Inside a stroke, values rise from the edge to the middle and fall
            // again. A dip to the edge value with ink on all sides is a seam.
            for y in texel(uv[1]) + 1..texel(uv[3]) - 1 {
                for x in texel(uv[0]) + 1..texel(uv[2]) - 1 {
                    let at = |x: u32, y: u32| atlas.texels[(y * ATLAS_SIZE + x) as usize];
                    let around = [at(x - 1, y), at(x + 1, y), at(x, y - 1), at(x, y + 1)];
                    let ink = around.iter().all(|v| *v > 150);
                    assert!(!(ink && at(x, y) < 135), "{character} at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn a_full_atlas_recovers_on_the_next_frame() {
        let mut atlas = GlyphAtlas::new();
        atlas.full = true;
        atlas.cursor = [0, ATLAS_SIZE];
        atlas.begin_frame();
        assert!(atlas.glyph('A', Font::Plain).quad.is_some());
    }
}
