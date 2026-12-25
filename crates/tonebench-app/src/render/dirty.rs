//! Finds which part of the picture changed since the last frame.
//!
//! Turning a knob then costs a few percent of redrawing the whole board, which
//! is what keeps integrated graphics fast enough.

use glam::{Vec2, Vec3};

use super::build::{JACK_REACH, cable_bounds, item_bounds};
use crate::scene::{Cable, Item, PartKind, Scene};

/// What to redraw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Change {
    Nothing,
    Everything,
    /// Low and high corners on the board.
    Area([Vec2; 2]),
}

/// The last frame.
#[derive(Default)]
pub(super) struct History {
    scene: Option<Scene>,
}

impl History {
    /// Makes the next frame redraw everything.
    pub fn forget(&mut self) {
        self.scene = None;
    }

    /// Compares `scene` with the last one and remembers it.
    pub fn update(&mut self, scene: &Scene) -> Change {
        let Some(last) = &mut self.scene else {
            self.scene = Some(scene.clone());
            return Change::Everything;
        };
        let change = if same_view(last, scene) {
            compare(last, scene)
        } else {
            Change::Everything
        };
        // Reuses the buffers of the last frame.
        last.camera = scene.camera;
        last.light = scene.light;
        last.items.clone_from(&scene.items);
        last.cables.clone_from(&scene.cables);
        change
    }
}

fn same_view(a: &Scene, b: &Scene) -> bool {
    a.camera.center == b.camera.center
        && a.camera.pixels_per_mm == b.camera.pixels_per_mm
        && a.light.direction == b.light.direction
        && a.light.color == b.light.color
        && a.light.ambient == b.light.ambient
}

fn compare(old: &Scene, new: &Scene) -> Change {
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
    area.map_or(Change::Nothing, Change::Area)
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
