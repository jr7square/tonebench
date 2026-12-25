//! Finds which part of the picture changed since the last frame.
//!
//! Turning a knob then costs a few percent of redrawing the whole board, and
//! scrolling only what comes into view, which is what keeps integrated graphics
//! fast enough.

use glam::{IVec2, Vec2, Vec3};

use super::build::{JACK_REACH, cable_bounds, item_bounds};
use crate::scene::{Cable, Item, PartKind, Scene};

/// What to redraw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Change {
    Everything,
    /// The picture moved by whole pixels, and something may have changed between
    /// the given low and high corners on the board.
    Part {
        shift: IVec2,
        area: Option<[Vec2; 2]>,
    },
}

/// How the board is mapped to the pixels of a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Mapping {
    /// Position on the board in the middle of the picture.
    pub center: Vec2,
    /// Pixels per millimetre.
    pub scale: f32,
    pub size: [u32; 2],
}

impl Mapping {
    pub fn middle(&self) -> Vec2 {
        Vec2::new(self.size[0] as f32, self.size[1] as f32) / 2.0
    }

    /// Moves the board by less than a pixel so that its origin is on the corner
    /// of one. Any two such mappings of the same scale are whole pixels apart.
    fn snapped(self) -> Self {
        let origin = (self.middle() - self.center * self.scale).round();
        Self {
            center: (self.middle() - origin) / self.scale,
            ..self
        }
    }
}

/// The last frame.
#[derive(Default)]
pub(super) struct History {
    scene: Option<Scene>,
    mapping: Mapping,
}

impl History {
    /// Makes the next frame redraw everything.
    pub fn forget(&mut self) {
        self.scene = None;
    }

    /// Compares `scene` with the last one and remembers it. Returns the mapping
    /// to draw it with, which differs from `wanted` by a fraction of a pixel
    /// unless the board is `zooming`, when whole pixels would look unsteady.
    pub fn update(&mut self, scene: &Scene, wanted: Mapping, zooming: bool) -> (Change, Mapping) {
        let before = self.mapping;
        self.mapping = if zooming { wanted } else { wanted.snapped() };
        let Some(last) = &mut self.scene else {
            self.scene = Some(scene.clone());
            return (Change::Everything, self.mapping);
        };
        let shift = (before.center - self.mapping.center) * wanted.scale;
        let same =
            before.size == wanted.size && before.scale == wanted.scale && same_light(last, scene);
        let change = if same && shift.distance(shift.round()) < 0.02 {
            Change::Part {
                shift: shift.round().as_ivec2(),
                area: compare(last, scene),
            }
        } else {
            Change::Everything
        };
        // Reuses the buffers of the last frame.
        last.light = scene.light;
        last.items.clone_from(&scene.items);
        last.cables.clone_from(&scene.cables);
        (change, self.mapping)
    }
}

fn same_light(a: &Scene, b: &Scene) -> bool {
    a.light.direction == b.light.direction
        && a.light.color == b.light.color
        && a.light.ambient == b.light.ambient
}

/// Board area outside which two scenes look the same.
fn compare(old: &Scene, new: &Scene) -> Option<[Vec2; 2]> {
    let light = new.light.direction;
    let mut area: Option<[Vec2; 2]> = None;
    let mut add = |[low, high]: [Vec2; 2]| {
        area = Some(area.map_or([low, high], |a| [a[0].min(low), a[1].max(high)]));
    };
    let count = old.items.len().max(new.items.len());
    let moved = |i: usize| match (old.items.get(i), new.items.get(i)) {
        (Some(a), Some(b)) => !std::ptr::eq(a.face, b.face) || a.pose != b.pose,
        _ => true,
    };
    for i in 0..count {
        let (a, b) = (old.items.get(i), new.items.get(i));
        if moved(i) {
            for item in [a, b].into_iter().flatten() {
                add(item_bounds(item, light, false));
            }
        } else if let (Some(a), Some(b)) = (a, b)
            && (a.controls != b.controls || a.highlighted != b.highlighted)
        {
            add(item_bounds(b, light, true));
        }
    }
    for i in 0..old.cables.len().max(new.cables.len()) {
        let (a, b) = (old.cables.get(i), new.cables.get(i));
        let same = a.zip(b).is_some_and(|(a, b)| {
            a.points == b.points && a.radius == b.radius && a.color == b.color
        });
        // A plug follows its jack even if the cable was not updated.
        let pulled = |cable: &Cable| {
            (0..count).filter(|i| moved(*i)).any(|i| {
                [old.items.get(i), new.items.get(i)]
                    .into_iter()
                    .flatten()
                    .any(|item| plugged(cable, item))
            })
        };
        if !same || b.is_some_and(pulled) {
            for cable in [a, b].into_iter().flatten() {
                add(cable_bounds(cable, light));
            }
        }
    }
    area
}

fn plugged(cable: &Cable, item: &Item) -> bool {
    let near = |end: Option<&Vec3>, jack: Vec2| {
        end.is_some_and(|end| end.truncate().distance(jack) <= JACK_REACH)
    };
    item.face
        .parts
        .iter()
        .filter(|part| matches!(part.kind, PartKind::Jack { .. }))
        .map(|part| item.pose.center + part.center)
        .any(|jack| near(cable.points.first(), jack) || near(cable.points.last(), jack))
}
