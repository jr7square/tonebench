//! Turns a [`Scene`] into instances and an ordered list of draws. No GPU use.

use std::f32::consts::FRAC_1_SQRT_2;

use glam::{EulerRot, FloatExt, Mat3, Vec2, Vec3};

use super::dirty::Mapping;
use super::text::GlyphAtlas;
use crate::scene::{Cable, Face, Finish, Item, KnobStyle, Part, PartKind, Scene};

/// Shift towards the player per millimetre of depth.
pub(super) const LEAN: f32 = 0.2;
/// Distance of the camera from a face.
pub(super) const EYE: f32 = 700.0;
/// Height drawn exactly at its board position. Pedals are about this tall.
pub(super) const PLANE: f32 = 32.0;

/// Longest cable plug, including its strain relief.
const PLUG: f32 = 17.0;
/// Shortest plug, unless the cable itself is shorter still.
const SHORT_PLUG: f32 = 7.5;
/// Cables whose heights differ by less than this may be drawn in any order.
/// Resting cables stay below it all the way to their plugs.
const STRAND_LEVEL: f32 = 20.0;
/// How far from a jack a cable's end may be and still be drawn plugged into it.
pub(super) const JACK_REACH: f32 = 14.0;
/// Radius of a jack's washer.
const JACK_RADIUS: f32 = 6.2;
/// Items higher than this cast their shadow on other gear.
const RESTING: f32 = 0.5;

/// Five vectors whose meaning depends on the shader.
pub(super) type Instance = [[f32; 4]; 5];

/// Shaders that read [`Instance`]s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shader {
    Shadow,
    Cable,
    Body,
    /// Ink: letters and flat marks.
    Print,
    Trace,
    Glow,
    Part,
}

impl Shader {
    /// Length of the triangle strip it expects.
    pub fn vertices(self) -> u32 {
        if self == Self::Shadow { 10 } else { 4 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    Draw(Shader, std::ops::Range<u32>),
    /// An enclosure with artwork: the item's index in the scene, and an instance.
    Art(usize, u32),
    /// Collect the following draws in a separate layer.
    BeginLayer,
    /// Blend the layer into the picture, using an instance holding its opacity.
    EndLayer(u32),
}

/// A frame ready to draw. Reused between frames.
#[derive(Default)]
pub(super) struct DrawList {
    pub instances: Vec<Instance>,
    pub steps: Vec<Step>,
    /// Pieces of the board that no gear hides.
    pub board: std::ops::Range<u32>,
    /// Cable segments, for the shadow mask.
    pub cable_shadows: std::ops::Range<u32>,
    /// With their heights. The ones not drawn yet are kept in `waiting`.
    segments: Vec<(f32, Instance)>,
    waiting: Vec<u32>,
    path: Path,
    stations: Vec<f32>,
    /// Points of the current cable at its stations.
    placed: Vec<Vec3>,
    /// Lowest top of each item and all those drawn after it, last item first.
    ceilings: Vec<f32>,
    /// Height of the surface under each part of the current item.
    bases: Vec<f32>,
    /// Centre, half size and height of its plates.
    levels: Vec<(Vec2, Vec2, f32)>,
    /// Left, top, right and bottom edges of pieces of board.
    pieces: Vec<[f32; 4]>,
}

impl DrawList {
    pub fn build(&mut self, scene: &Scene, mapping: &Mapping, atlas: &mut GlyphAtlas) {
        self.instances.clear();
        self.steps.clear();
        self.segments.clear();
        let visible = |item: &&Item| item.pose.opacity > 0.002;

        for cable in &scene.cables {
            self.cable(cable, &scene.items);
        }
        // Higher cables go on top, but where strands at about the same height
        // cross, one has to be on top all the way.
        self.segments.sort_by(|a, b| {
            (a.0 / STRAND_LEVEL)
                .floor()
                .total_cmp(&(b.0 / STRAND_LEVEL).floor())
        });
        self.waiting.clear();
        self.waiting.extend(0..self.segments.len() as u32);
        self.instances.extend(self.segments.iter().map(|s| s.1));
        self.cable_shadows = 0..self.instances.len() as u32;
        self.board(scene, mapping);

        for item in scene.items.iter().filter(visible) {
            if item.pose.lift < RESTING && !fading(item) {
                self.board_shadow(item);
            }
        }

        // Tall gear must not pull cables below shorter gear drawn after it.
        let mut lowest = f32::INFINITY;
        self.ceilings.clear();
        self.ceilings
            .extend(scene.items.iter().rev().filter(visible).map(|item| {
                lowest = lowest.min(item.pose.lift + item.face.height);
                lowest
            }));

        let items = scene.items.iter().enumerate();
        for (index, item) in items.filter(|(_, item)| visible(item)) {
            let ceiling = self.ceilings.pop().unwrap_or(f32::INFINITY);
            self.cables_below(item.pose.lift.min(ceiling));
            let layered = fading(item);
            if layered {
                self.steps.push(Step::BeginLayer);
            }
            if layered || item.pose.lift >= RESTING {
                self.board_shadow(item);
            }
            if !layered {
                self.cables_below(ceiling);
            }
            self.item(index, item, atlas);
            if layered {
                let mut instance = Instance::default();
                instance[0][0] = item.pose.opacity;
                self.steps.push(Step::EndLayer(self.instances.len() as u32));
                self.instances.push(instance);
            }
        }
        self.cables_below(f32::INFINITY);
    }

    /// Cuts the board into rectangles around the gear that lies on it. Their
    /// edges are whole pixels, so there are neither gaps nor overlaps.
    fn board(&mut self, scene: &Scene, mapping: &Mapping) {
        let scale = mapping.scale;
        let size = mapping.middle() * 2.0;
        self.pieces.clear();
        self.pieces.push([0.0, 0.0, size.x, size.y]);
        for item in &scene.items {
            let Some(half) = hidden_half(item) else {
                continue;
            };
            let center = (item.pose.center - mapping.center) * scale + mapping.middle();
            let low = (center - half * scale).ceil();
            let high = (center + half * scale).floor();
            for i in (0..self.pieces.len()).rev() {
                let [left, top, right, bottom] = self.pieces[i];
                let (x0, x1) = (low.x.max(left), high.x.min(right));
                let (y0, y1) = (low.y.max(top), high.y.min(bottom));
                if x0 >= x1 || y0 >= y1 {
                    continue;
                }
                self.pieces.swap_remove(i);
                let around = [
                    [left, top, right, y0],
                    [left, y1, right, bottom],
                    [left, y0, x0, y1],
                    [x1, y0, right, y1],
                ];
                let real = |p: &[f32; 4]| p[0] < p[2] && p[1] < p[3];
                self.pieces.extend(around.into_iter().filter(real));
            }
        }
        let first = self.instances.len() as u32;
        self.instances.extend(self.pieces.iter().map(|piece| {
            let mut instance = Instance::default();
            instance[0] = *piece;
            instance
        }));
        self.board = first..self.instances.len() as u32;
    }

    fn push(&mut self, shader: Shader, instance: Instance) {
        let index = self.instances.len() as u32;
        self.instances.push(instance);
        if let Some(Step::Draw(last, range)) = self.steps.last_mut()
            && *last == shader
            && range.end == index
        {
            range.end += 1;
        } else {
            self.steps.push(Step::Draw(shader, index..index + 1));
        }
    }

    /// Draws the cable segments below `height` that were not drawn yet.
    fn cables_below(&mut self, height: f32) {
        let mut waiting = std::mem::take(&mut self.waiting);
        waiting.retain(|index| {
            let (top, instance) = self.segments[*index as usize];
            let below = top < height;
            if below {
                self.push(Shader::Cable, instance);
            }
            !below
        });
        self.waiting = waiting;
    }

    /// Shadow of the whole enclosure on the board.
    fn board_shadow(&mut self, item: &Item) {
        let (pose, face) = (&item.pose, item.face);
        let half = face.size / 2.0;
        // Nothing is drawn where the item itself will hide it.
        let hole = hidden_half(item).map_or(Vec2::ZERO, |half| -half);
        self.push(
            Shader::Shadow,
            [
                [pose.center.x, pose.center.y, 0.0, 0.0],
                [pose.tilt.x, pose.tilt.y, -(face.height + pose.lift), 1.0],
                [0.0, 0.0, half.x, half.y],
                [face.corner, pose.lift, face.height, 0.76],
                [hole.x, hole.y, 0.0, 0.5],
            ],
        );
    }

    fn item(&mut self, index: usize, item: &Item, atlas: &mut GlyphAtlas) {
        let (pose, face) = (&item.pose, item.face);
        let seed = seed(face);
        let place = [pose.center.x, pose.center.y, pose.lift, seed];
        let half = face.size / 2.0;
        let edge = edge_radius(face);
        let clip = [half.x, half.y, face.corner];
        let (finish, color) = finish(face.finish);

        for part in &face.parts {
            if let PartKind::Jack { output } = part.kind {
                let out = if output { 1.0 } else { -1.0 };
                let r = JACK_RADIUS;
                self.push(
                    Shader::Part,
                    [
                        place,
                        [pose.tilt.x, pose.tilt.y, -face.height / 2.0, 7.0],
                        [part.center.x, part.center.y, r * 0.8, r],
                        [-r, r, out, 0.0],
                        [0.0, 0.0, 0.0, r],
                    ],
                );
            }
        }

        let enclosure = [
            place,
            [pose.tilt.x, pose.tilt.y, 0.0, 0.0],
            [0.0, 0.0, half.x, half.y],
            [-face.height, 0.0, face.corner, edge],
            [color.x, color.y, color.z, finish],
        ];
        if face.art.is_some() {
            let mut painted = enclosure;
            // It is always centred, so the art's brightness fits here.
            painted[2][0] = item.controls.led;
            (self.steps).push(Step::Art(index, self.instances.len() as u32));
            self.instances.push(painted);
        } else {
            self.push(Shader::Body, enclosure);
        }

        self.measure_bases(face);
        // Printing and plates first, in the order given, then what stands on
        // them, so that knobs cast shadows over their own lettering.
        for (index, part) in face.parts.iter().enumerate() {
            let base = self.bases[index];
            match &part.kind {
                PartKind::Plate {
                    size,
                    corner,
                    height,
                    finish: material,
                } => self.plate(
                    item,
                    part.center,
                    *size,
                    *corner,
                    (base, *height),
                    *material,
                ),
                PartKind::Label {
                    text,
                    cap_height,
                    ink,
                    font,
                    print,
                } => atlas.layout(text, *cap_height, *font, |glyph| {
                    let at = part.center + glyph.center;
                    self.push(
                        Shader::Print,
                        [
                            [place[0], place[1], place[2], item.controls.led],
                            [pose.tilt.x, pose.tilt.y, base, 0.0],
                            [at.x, at.y, glyph.half.x, glyph.half.y],
                            glyph.uv,
                            [ink.x, ink.y, ink.z, f32::from(*print as u8)],
                        ],
                    );
                }),
                PartKind::Trace {
                    points,
                    width,
                    color,
                } => {
                    let ink = [color.x, color.y, color.z, width / 2.0];
                    self.trace(place, pose.tilt, base, part.center, points, ink);
                }
                _ => {}
            }
        }

        for (index, part) in face.parts.iter().enumerate() {
            if let Some(solid) = Solid::of(part, item) {
                let shape = [
                    solid.radius * solid.shadow.0,
                    solid.radius * solid.shadow.1,
                    self.bases[index],
                ];
                self.part_shadow(item, part.center, Vec2::splat(shape[0]), shape, clip);
            }
            if let PartKind::Toggle { param, radius } = part.kind {
                self.lever_shadow(item, part.center, (param, radius), self.bases[index], clip);
            }
        }

        let albedo = color * 1.1 + 0.05;
        for (index, part) in face.parts.iter().enumerate() {
            let base = self.bases[index];
            let level = [pose.tilt.x, pose.tilt.y, base, 0.0];
            if let PartKind::Led { radius, color } = part.kind
                && item.controls.led > 0.0
            {
                let light = color * albedo * 2.6 * item.controls.led;
                self.push(
                    Shader::Glow,
                    [
                        place,
                        level,
                        [part.center.x, part.center.y, radius * 9.0, radius * 9.0],
                        [radius, clip[0], clip[1], clip[2]],
                        [light.x, light.y, light.z, 1.0],
                    ],
                );
            }
            if item.highlighted == Some(index)
                && let Some(solid) = Solid::of(part, item)
            {
                let radius = solid.radius * solid.reach;
                self.push(
                    Shader::Glow,
                    [
                        place,
                        [pose.tilt.x, pose.tilt.y, base, 2.0],
                        [part.center.x, part.center.y, radius + 7.0, radius + 7.0],
                        [radius, clip[0], clip[1], clip[2]],
                        [1.0, 0.74, 0.40, 1.0],
                    ],
                );
            }
        }

        for (index, part) in face.parts.iter().enumerate() {
            if let Some(solid) = Solid::of(part, item) {
                let reach = solid.radius * solid.reach;
                self.push(
                    Shader::Part,
                    [
                        place,
                        [pose.tilt.x, pose.tilt.y, self.bases[index], solid.kind],
                        [part.center.x, part.center.y, reach, reach],
                        [0.0, solid.radius * solid.height, solid.turn, solid.state],
                        [solid.color.x, solid.color.y, solid.color.z, solid.radius],
                    ],
                );
            }
        }

        for (index, part) in face.parts.iter().enumerate() {
            if let PartKind::Led { radius, color } = part.kind
                && item.controls.led > 0.0
            {
                let light = color * item.controls.led;
                let top = self.bases[index] + radius * 0.8;
                self.push(
                    Shader::Glow,
                    [
                        place,
                        [pose.tilt.x, pose.tilt.y, top, 1.0],
                        [part.center.x, part.center.y, radius * 9.0, radius * 9.0],
                        [radius, 0.0, 0.0, 0.0],
                        [light.x, light.y, light.z, 1.0],
                    ],
                );
            }
        }
    }

    /// Fills `bases`. A plate's height is relative to the face, not to the plate
    /// below it. One of height zero is print and leaves the surface as it was.
    fn measure_bases(&mut self, face: &Face) {
        self.bases.clear();
        self.levels.clear();
        for part in &face.parts {
            let level = self
                .levels
                .iter()
                .rev()
                .find(|(center, half, _)| (part.center - *center).abs().cmple(*half).all());
            self.bases.push(level.map_or(0.0, |level| level.2));
            if let PartKind::Plate { size, height, .. } = part.kind
                && height != 0.0
            {
                self.levels.push((part.center, size / 2.0, height));
            }
        }
    }

    fn plate(
        &mut self,
        item: &Item,
        center: Vec2,
        size: Vec2,
        corner: f32,
        (base, height): (f32, f32),
        material: Finish,
    ) {
        let (pose, face) = (&item.pose, item.face);
        let place = [pose.center.x, pose.center.y, pose.lift, seed(face)];
        let half = size / 2.0;
        let (id, color) = finish(material);
        let (shader, level, shape) = if height == 0.0 {
            if matches!(material, Finish::PowderCoat(_)) {
                (
                    Shader::Print,
                    [pose.tilt.x, pose.tilt.y, base, 1.0],
                    [corner, 0.0, 0.0, 0.0],
                )
            } else {
                (
                    Shader::Body,
                    [pose.tilt.x, pose.tilt.y, base, 1.0],
                    [0.0, 0.0, corner, 0.0],
                )
            }
        } else if height >= base {
            let thick = height - base;
            if thick > 0.0 {
                let clip = [face.size.x / 2.0, face.size.y / 2.0, face.corner];
                self.part_shadow(item, center, half, [corner, thick, base], clip);
            }
            (
                Shader::Body,
                [pose.tilt.x, pose.tilt.y, base, 1.0],
                [0.0, thick, corner, (thick * 0.45).min(0.8)],
            )
        } else {
            (
                Shader::Body,
                [pose.tilt.x, pose.tilt.y, base, 2.0],
                [height - base, 0.0, corner, 0.0],
            )
        };
        self.push(
            shader,
            [
                place,
                level,
                [center.x, center.y, half.x, half.y],
                shape,
                [color.x, color.y, color.z, id],
            ],
        );
    }

    /// Shadow of something `shape[1]` tall standing at height `shape[2]` on a
    /// face, with corner radius `shape[0]`.
    fn part_shadow(
        &mut self,
        item: &Item,
        center: Vec2,
        half: Vec2,
        shape: [f32; 3],
        clip: [f32; 3],
    ) {
        let pose = &item.pose;
        self.push(
            Shader::Shadow,
            [
                [pose.center.x, pose.center.y, pose.lift, 0.0],
                [pose.tilt.x, pose.tilt.y, shape[2], 0.0],
                [center.x, center.y, half.x, half.y],
                [shape[0], 0.0, shape[1], 0.66],
                [clip[0], clip[1], clip[2], 0.5],
            ],
        );
    }

    /// Shadow of a toggle's lever, which leans over the face without touching.
    fn lever_shadow(
        &mut self,
        item: &Item,
        center: Vec2,
        (param, radius): (usize, f32),
        base: f32,
        clip: [f32; 3],
    ) {
        let lean = lever_lean(item.controls.travel(param));
        // Where the lever's tip is; see `on_lever` in `parts.wgsl`.
        let tip = 1.05 * (0.62 * lean - 0.15).sin();
        let half = Vec2::new(0.26, 0.26 + 0.3 * tip.abs()) * radius;
        let middle = center - Vec2::Y * 0.7 * tip * radius;
        let pose = &item.pose;
        self.push(
            Shader::Shadow,
            [
                [pose.center.x, pose.center.y, pose.lift, 0.0],
                [pose.tilt.x, pose.tilt.y, base, 0.0],
                [middle.x, middle.y, half.x, half.y],
                [half.x, 0.45 * radius, 0.9 * radius, 0.6],
                [clip[0], clip[1], clip[2], 0.0],
            ],
        );
    }

    fn trace(
        &mut self,
        place: [f32; 4],
        tilt: Vec2,
        base: f32,
        center: Vec2,
        points: &[Vec2],
        ink: [f32; 4],
    ) {
        let along = |i: usize| (points[i + 1] - points[i]).normalize_or(Vec2::X);
        for i in 0..points.len().saturating_sub(1) {
            let straight = along(i);
            let before = i.checked_sub(1).map_or(straight, along);
            let after = if i + 2 < points.len() {
                along(i + 1)
            } else {
                straight
            };
            let from = (before + straight).normalize_or(straight);
            let to = (straight + after).normalize_or(straight);
            let (a, b) = (center + points[i], center + points[i + 1]);
            self.push(
                Shader::Trace,
                [
                    place,
                    [tilt.x, tilt.y, base, 0.0],
                    [a.x, a.y, b.x, b.y],
                    [from.x, from.y, to.x, to.y],
                    ink,
                ],
            );
        }
    }

    fn cable(&mut self, cable: &Cable, items: &[Item]) {
        let [first, .., last] = cable.points.as_slice() else {
            return;
        };
        self.path.trace(&cable.points);
        let length = self.path.length();
        if length < 1.0 {
            return;
        }

        // Patch leads between neighbours have short plugs, to leave room to bend.
        let apart = first.truncate().distance(last.truncate());
        let plug = PLUG.min(length * 0.24).min((apart * 0.29).max(SHORT_PLUG));
        let barrel = plug * 0.62;
        self.stations.clear();
        self.stations
            .extend([0.0, barrel * 0.5, barrel, (barrel + plug) / 2.0, plug]);
        let middle = length - 2.0 * plug;
        let steps = (middle / 1.8).ceil().max(1.0) as usize;
        self.stations
            .extend((1..steps).map(|i| plug + middle * i as f32 / steps as f32));
        self.stations.extend(
            [plug, (barrel + plug) / 2.0, barrel, barrel * 0.5, 0.0]
                .map(|from_end| length - from_end),
        );

        let ends = [
            End::new(*first, self.path.at(plug * 1.5) - *first, items),
            End::new(*last, self.path.at(length - plug * 1.5) - *last, items),
        ];
        let place = |s: f32| {
            let mut p = self.path.at(s);
            for (end, from) in ends.iter().zip([s, length - s]) {
                p += end.correction * (1.0 - smoothstep(plug, length * 0.6, from));
            }
            for (end, from) in ends.iter().zip([s, length - s]) {
                let rigid = end.at + end.direction * from;
                let level = 1.0 - smoothstep(plug, plug * 2.2, from);
                let height = 1.0 - smoothstep(plug, plug * 3.0, from);
                p = p
                    .truncate()
                    .lerp(rigid.truncate(), level)
                    .extend(p.z.lerp(rigid.z, height));
            }
            p
        };
        let radius_at = |s: f32, zone: f32| {
            let (s, zone) = (s.min(length - s), zone.min(length - zone));
            if zone < barrel {
                (cable.radius + 1.0).max(4.1)
            } else if zone < plug {
                let t = (s - barrel) / (plug - barrel);
                (cable.radius + 0.75).max(3.6) * (1.0 - t) + (cable.radius + 0.35) * t
            } else {
                cable.radius
            }
        };

        self.placed.clear();
        self.placed.extend(self.stations.iter().map(|s| place(*s)));
        drape(self.placed.iter_mut(), items);
        drape(self.placed.iter_mut().rev(), items);

        let count = self.stations.len();
        let mut current = self.placed[0];
        let mut tangent = ends[0].direction.truncate();
        for i in 0..count - 1 {
            let (s0, s1) = (self.stations[i], self.stations[i + 1]);
            let next = self.placed[i + 1];
            let ahead = if i + 2 < count {
                self.placed[i + 2]
            } else {
                next + (next - current)
            };
            let next_tangent = (ahead - current).truncate().normalize_or(tangent);
            let middle = (s0 + s1) / 2.0;
            self.segments.push((
                current.z.max(next.z),
                [
                    [current.x, current.y, next.x, next.y],
                    [tangent.x, tangent.y, next_tangent.x, next_tangent.y],
                    [s0, s1, current.z, next.z],
                    [radius_at(s0, middle), radius_at(s1, middle), length, plug],
                    [cable.color.x, cable.color.y, cable.color.z, 0.0],
                ],
            ));
            current = next;
            tangent = next_tangent;
        }
    }
}

/// Lets a cable that starts above resting gear lie on top of it instead of
/// sinking in.
fn drape<'a>(points: impl Iterator<Item = &'a mut Vec3>, items: &[Item]) {
    /// Steepest descent off an edge.
    const FALL: f32 = 1.3;
    /// Clearance between the surface and the middle of the cable.
    const REST: f32 = 3.0;
    let mut over = None;
    let mut held: Option<Vec3> = None;
    for point in points {
        if let Some(last) = held {
            let run = last.truncate().distance(point.truncate());
            let height = last.z - FALL * run;
            held = (height > point.z).then(|| point.truncate().extend(height));
            point.z = point.z.max(height);
        }
        let under = items.iter().position(|item| {
            let offset = point.truncate() - item.pose.center;
            let inside = item.face.size / 2.0 - 1.0;
            item.pose.lift < RESTING && offset.abs().cmple(inside).all()
        });
        let top = under.map_or(0.0, |i| items[i].face.height);
        if under.is_some() && (over == under || point.z > top) {
            over = under;
            point.z = point.z.max(top + REST);
            held = Some(*point);
        } else {
            over = None;
        }
    }
}

/// A smooth line measured along its length.
#[derive(Default)]
struct Path {
    points: Vec<Vec3>,
    /// Distance from the start to each point.
    distances: Vec<f32>,
}

impl Path {
    /// Follows a Catmull-Rom spline through at least two points.
    fn trace(&mut self, through: &[Vec3]) {
        self.points.clear();
        self.distances.clear();
        self.points.push(through[0]);
        for i in 0..through.len() - 1 {
            let (a, b) = (through[i], through[i + 1]);
            let before = i.checked_sub(1).map_or(a * 2.0 - b, |i| through[i]);
            let after = through.get(i + 2).copied().unwrap_or(b * 2.0 - a);
            let pieces = (a.distance(b) / 1.5).ceil().clamp(1.0, 24.0) as usize;
            for k in 1..=pieces {
                let t = k as f32 / pieces as f32;
                self.points.push(catmull_rom([before, a, b, after], t));
            }
        }
        let mut distance = 0.0;
        self.distances.push(0.0);
        for pair in self.points.windows(2) {
            distance += pair[0].distance(pair[1]);
            self.distances.push(distance);
        }
    }

    fn length(&self) -> f32 {
        self.distances.last().copied().unwrap_or(0.0)
    }

    fn at(&self, distance: f32) -> Vec3 {
        let next = self
            .distances
            .partition_point(|d| *d < distance)
            .clamp(1, self.distances.len() - 1);
        let (from, to) = (self.distances[next - 1], self.distances[next]);
        let t = ((distance - from) / (to - from).max(1e-6)).clamp(0.0, 1.0);
        self.points[next - 1].lerp(self.points[next], t)
    }
}

/// One end of a cable, moved so its plug sits exactly in the nearest jack.
struct End {
    at: Vec3,
    correction: Vec3,
    direction: Vec3,
}

impl End {
    fn new(raw: Vec3, along: Vec3, items: &[Item]) -> Self {
        let mut best = JACK_REACH;
        let mut end = Self {
            at: raw,
            correction: Vec3::ZERO,
            direction: along.normalize_or(Vec3::X),
        };
        for item in items {
            for part in &item.face.parts {
                let PartKind::Jack { output } = part.kind else {
                    continue;
                };
                let distance = (item.pose.center + part.center).distance(raw.truncate());
                if distance >= best {
                    continue;
                }
                best = distance;
                let half = item.face.height / 2.0;
                let axes = tilt_matrix(item.pose.tilt);
                let world = axes * part.center.extend(-half);
                let height = item.pose.lift + item.face.height + world.z;
                // The item has its own vanishing point; cables have none.
                let seen = item.pose.center + project(world) * (EYE / (EYE - item.pose.lift));
                end.at = Vec3::new(seen.x, seen.y - LEAN * (PLANE - height), height);
                end.correction = end.at - raw;
                end.direction = axes * Vec3::new(if output { 1.0 } else { -1.0 }, 0.0, 0.0);
            }
        }
        end
    }
}

/// Board rectangle, as low and high corners, outside which an item draws nothing.
/// `resting` leaves out what only changes when the item itself moves.
pub(super) fn item_bounds(item: &Item, light: Vec3, resting: bool) -> [Vec2; 2] {
    let top = item.face.height
        + item.pose.lift
        + item.face.size.max_element() * item.pose.tilt.abs().max_element();
    let half = item.face.size / 2.0 * (EYE / (EYE - top.min(EYE / 2.0)));
    let margin = Vec2::splat(12.0 + LEAN * top);
    if resting {
        return [
            item.pose.center - half - margin,
            item.pose.center + half + margin,
        ];
    }
    // As far as `vs_shadow` in `ground.wgsl` draws.
    let cast = -light.truncate() / light.z.max(0.05) * (top + 12.0);
    let blur = Vec2::splat(1.0 + 0.3 * (top + 12.0));
    let around = Vec2::splat(20.0 + 1.2 * item.pose.lift);
    let margin = Vec2::splat(LEAN * top + 4.0);
    [
        item.pose.center - half - margin - around.max(blur - cast),
        item.pose.center + half + margin + around.max(blur + cast),
    ]
}

/// Like [`item_bounds`], for a cable.
pub(super) fn cable_bounds(cable: &Cable, light: Vec3) -> [Vec2; 2] {
    let slope = light.truncate() / light.z.max(0.05);
    let mut low = Vec2::MAX;
    let mut high = Vec2::MIN;
    for point in &cable.points {
        for p in [point.truncate(), point.truncate() - slope * point.z] {
            let reach = JACK_REACH + LEAN * PLANE + cable.radius + 4.0 + 0.5 * point.z;
            low = low.min(p - reach);
            high = high.max(p + reach);
        }
    }
    [low, high]
}

/// Item axes in the world; matches `tilt_matrix` in `common.wgsl`.
fn tilt_matrix(tilt: Vec2) -> Mat3 {
    Mat3::from_euler(EulerRot::YXZ, tilt.x, -tilt.y, 0.0)
}

/// Offset on screen of a point near an item; matches `project` in `common.wgsl`.
fn project(p: Vec3) -> Vec2 {
    let eye = Vec2::new(0.0, LEAN * EYE);
    p.truncate() + (p.truncate() - eye) * p.z / (EYE - p.z)
}

/// How a round part is drawn. Sizes are in units of its radius and match the
/// solids in `parts.wgsl`.
struct Solid {
    kind: f32,
    radius: f32,
    reach: f32,
    height: f32,
    /// Radius and height of the cylinder that casts its shadow.
    shadow: (f32, f32),
    turn: f32,
    state: f32,
    color: Vec3,
}

impl Solid {
    fn of(part: &Part, item: &Item) -> Option<Self> {
        let solid = |kind: u8, radius, reach, height, shadow| Self {
            kind: f32::from(kind),
            radius,
            reach,
            height,
            shadow,
            turn: 0.0,
            state: 0.0,
            color: Vec3::ZERO,
        };
        match part.kind {
            PartKind::Knob {
                param,
                radius,
                style,
            } => {
                let travel = item.controls.travel(param);
                let color = match style {
                    KnobStyle::Anodized(color)
                    | KnobStyle::Jewel(color)
                    | KnobStyle::Pointer(color)
                    | KnobStyle::Capped(color) => color,
                    _ => Vec3::ZERO,
                };
                Some(Self {
                    turn: (travel * 300.0 - 150.0).to_radians(),
                    state: item.controls.led,
                    color,
                    ..match style {
                        KnobStyle::Fluted => solid(0, radius, 1.0, 1.25, (0.88, 1.2)),
                        KnobStyle::Bakelite => solid(1, radius, 1.0, 1.15, (0.76, 1.1)),
                        KnobStyle::Metal => solid(2, radius, 1.0, 1.15, (0.97, 1.12)),
                        KnobStyle::Cream => solid(3, radius, 1.0, 1.15, (0.88, 1.0)),
                        KnobStyle::Anodized(_) => solid(9, radius, 1.0, 1.15, (0.97, 1.12)),
                        KnobStyle::Jewel(_) => solid(10, radius, 1.0, 1.25, (0.92, 1.1)),
                        KnobStyle::Pointer(_) => solid(11, radius, 1.0, 1.10, (0.62, 0.9)),
                        KnobStyle::Capped(_) => solid(12, radius, 1.0, 1.2, (0.92, 1.12)),
                    }
                })
            }
            PartKind::Footswitch { radius } => Some(Self {
                state: item.controls.pressed,
                turn: 0.26,
                ..solid(
                    4,
                    radius,
                    1.8,
                    1.95,
                    (1.05, 1.7 - 0.62 * item.controls.pressed),
                )
            }),
            PartKind::Toggle { param, radius } => Some(Self {
                state: lever_lean(item.controls.travel(param)),
                ..solid(8, radius, 1.0, 1.7, (0.6, 0.35))
            }),
            PartKind::Led { radius, color } => Some(Self {
                state: item.controls.led,
                color,
                ..solid(5, radius, 1.5, 0.9, (1.4, 0.5))
            }),
            PartKind::Screw { radius, angle } => Some(Self {
                turn: angle,
                ..solid(6, radius, 1.0, 0.36, (0.98, 0.3))
            }),
            PartKind::Jack { .. }
            | PartKind::Plate { .. }
            | PartKind::Trace { .. }
            | PartKind::Label { .. } => None,
        }
    }
}

/// How far a toggle's lever leans, from -1 (down, off) to 1 (up, on).
fn lever_lean(travel: f32) -> f32 {
    2.0 * travel - 1.0
}

/// Half the size of the area around an item's centre in which nothing below it
/// can be seen, if it is certain there is one.
pub(super) fn hidden_half(item: &Item) -> Option<Vec2> {
    let flat = item.pose.lift == 0.0 && item.pose.tilt == Vec2::ZERO;
    // Where its edge starts to round off it is not quite opaque.
    let (corner, edge) = (item.face.corner, edge_radius(item.face));
    let inset = (corner - (corner - edge) * FRAC_1_SQRT_2).max(edge);
    let inside = item.face.size / 2.0 - inset - 0.3;
    (flat && !fading(item) && inside.min_element() > 0.0).then_some(inside)
}

/// How far the edge between the top and the sides is rounded.
fn edge_radius(face: &Face) -> f32 {
    (face.corner * 0.7).clamp(0.4, 2.4)
}

fn fading(item: &Item) -> bool {
    item.pose.opacity < 0.998
}

/// Material number in `common.wgsl` and colour.
fn finish(finish: Finish) -> (f32, Vec3) {
    match finish {
        Finish::PowderCoat(color) => (0.0, color),
        Finish::MetalFlake(color) => (1.0, color),
        Finish::BrushedMetal(color) => (2.0, color),
        Finish::Tolex(color) => (3.0, color),
        Finish::GrilleCloth(color) => (4.0, color),
    }
}

/// Varies wear and grain between designs without changing between frames.
fn seed(face: &Face) -> f32 {
    let (_, color) = finish(face.finish);
    (face.size.x * 0.137 + face.size.y * 0.071 + color.dot(Vec3::new(3.1, 5.7, 9.3))).fract()
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn catmull_rom([a, b, c, d]: [Vec3; 4], t: f32) -> Vec3 {
    0.5 * (2.0 * b
        + (c - a) * t
        + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
        + (3.0 * b - a - 3.0 * c + d) * t * t * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Controls, Font, Pose, Print};

    fn plate(center: Vec2, size: f32, height: f32) -> Part {
        Part {
            center,
            kind: PartKind::Plate {
                size: Vec2::splat(size),
                corner: 1.0,
                height,
                finish: Finish::PowderCoat(Vec3::ONE),
            },
        }
    }

    fn item(face: Face, x: f32, lift: f32) -> Item {
        Item {
            face: Box::leak(Box::new(face)),
            pose: Pose {
                center: Vec2::new(x, 0.0),
                lift,
                opacity: 1.0,
                ..Pose::default()
            },
            controls: Controls::default(),
            highlighted: None,
        }
    }

    fn pedal(parts: Vec<Part>) -> Face {
        Face {
            size: Vec2::new(60.0, 100.0),
            height: 32.0,
            corner: 5.0,
            finish: Finish::PowderCoat(Vec3::ONE),
            art: None,
            parts,
        }
    }

    fn mapping(size: [u32; 2]) -> Mapping {
        Mapping {
            center: Vec2::ZERO,
            scale: 1.0,
            size,
        }
    }

    fn jack(output: bool) -> Part {
        Part {
            center: Vec2::new(if output { 30.0 } else { -30.0 }, 0.0),
            kind: PartKind::Jack { output },
        }
    }

    #[test]
    fn plates_measure_height_from_the_face_and_print_adds_none() {
        let mut list = DrawList::default();
        let face = pedal(vec![
            plate(Vec2::ZERO, 40.0, 0.8),
            plate(Vec2::ZERO, 30.0, -2.0),
            plate(Vec2::ZERO, 5.0, 0.0),
            plate(Vec2::ZERO, 1.0, 1.0),
            plate(Vec2::new(18.0, 0.0), 1.0, 0.0),
            plate(Vec2::new(28.0, 0.0), 1.0, 0.0),
        ]);
        list.measure_bases(&face);
        assert_eq!(list.bases, [0.0, 0.8, -2.0, -2.0, 0.8, 0.0]);
    }

    #[test]
    fn marks_and_letters_share_one_draw() {
        let mut parts: Vec<_> = (0..50)
            .map(|i| plate(Vec2::new(i as f32 * 0.5 - 12.0, 0.0), 0.7, 0.0))
            .collect();
        parts.push(Part {
            center: Vec2::ZERO,
            kind: PartKind::Label {
                text: "GAIN".into(),
                cap_height: 2.0,
                ink: Vec3::ONE,
                font: Font::Bold,
                print: Print::Ink,
            },
        });
        let scene = Scene {
            items: vec![item(pedal(parts), 0.0, 0.0)],
            ..Scene::default()
        };
        let mut list = DrawList::default();
        list.build(&scene, &mapping([100, 100]), &mut GlyphAtlas::new());
        let prints: Vec<_> = list
            .steps
            .iter()
            .filter(|step| matches!(step, Step::Draw(Shader::Print, _)))
            .collect();
        let [Step::Draw(_, range)] = prints[..] else {
            panic!("{prints:?}");
        };
        assert_eq!(range.len(), 54);
    }

    #[test]
    fn the_board_is_drawn_once_wherever_it_can_be_seen() {
        let mut lifted = item(pedal(vec![]), 0.0, 5.0);
        lifted.pose.center.y = -60.0;
        let scene = Scene {
            items: vec![
                item(pedal(vec![]), 0.0, 0.0),
                item(pedal(vec![]), 70.0, 0.0),
                // Partly outside, and overlapping its neighbour.
                item(pedal(vec![]), -40.0, 0.0),
                lifted,
            ],
            ..Scene::default()
        };
        let mut list = DrawList::default();
        list.build(&scene, &mapping([161, 203]), &mut GlyphAtlas::new());
        for y in 0..203 {
            for x in 0..161 {
                let pixel = Vec2::new(x as f32, y as f32) + 0.5;
                let inside = |p: &&[f32; 4]| {
                    (p[0]..p[2]).contains(&pixel.x) && (p[1]..p[3]).contains(&pixel.y)
                };
                let drawn = list.pieces.iter().filter(inside).count();
                let at = pixel - Vec2::new(80.5, 101.5);
                // How far inside the outline of any resting item.
                let depth = scene.items[..3]
                    .iter()
                    .map(|i| (Vec2::new(30.0, 50.0) - (at - i.pose.center).abs()).min_element())
                    .fold(f32::MIN, f32::max);
                assert!(drawn <= 1, "{pixel} twice");
                assert!(drawn == 1 || depth > 2.0, "{pixel} missing");
                assert!(drawn == 0 || depth < 5.0, "{pixel} wasted");
            }
        }
    }

    #[test]
    fn plugs_follow_the_jack_of_lifted_gear() {
        let items = [item(pedal(vec![jack(true)]), 0.0, 30.0)];
        let raw = Vec3::new(33.0, 4.0, 10.0);
        let end = End::new(raw, Vec3::Y, &items);
        assert_eq!(end.at.z, 46.0);
        assert!(end.direction.abs_diff_eq(Vec3::X, 1e-6));
        // Perspective pushes the jack of raised gear outwards.
        assert!(end.at.x > 30.0 && end.at.x < 33.0, "{}", end.at);
        assert!((raw + end.correction).abs_diff_eq(end.at, 1e-4));
    }

    #[test]
    fn a_cable_from_lifted_gear_lies_on_its_neighbour() {
        let items = [
            item(pedal(vec![jack(false)]), 80.0, 0.0),
            item(pedal(vec![jack(true)]), 0.0, 30.0),
        ];
        let scene = Scene {
            items: items.to_vec(),
            cables: vec![Cable {
                points: vec![
                    Vec3::new(30.0, 0.0, 46.0),
                    Vec3::new(80.0, 20.0, 5.0),
                    Vec3::new(50.0, 40.0, 3.0),
                ],
                radius: 2.5,
                color: Vec3::ONE,
            }],
            ..Scene::default()
        };
        let mut list = DrawList::default();
        list.build(&scene, &mapping([100, 100]), &mut GlyphAtlas::new());
        let over: Vec<_> = list
            .placed
            .iter()
            .filter(|p| (p.x - 80.0).abs() < 28.0 && p.y.abs() < 48.0)
            .collect();
        assert!(over.len() > 5);
        assert!(over.iter().all(|p| p.z > 32.0), "{over:?}");
    }
}
