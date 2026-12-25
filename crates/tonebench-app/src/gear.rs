//! What each effect looks like.

use glam::{Vec2, Vec3};
use tonebench_dsp::Descriptor;

use crate::scene::{Face, Finish, KnobStyle, Part, PartKind};

/// Returns the design for an effect. The same effect always gives the same
/// reference.
#[must_use]
pub fn face(effect: &'static Descriptor) -> &'static Face {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex, PoisonError};
    static FACES: LazyLock<Mutex<HashMap<&'static str, &'static Face>>> =
        LazyLock::new(Mutex::default);
    FACES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(effect.id)
        .or_insert_with(|| Box::leak(Box::new(placeholder(effect))))
}

fn placeholder(effect: &Descriptor) -> Face {
    let part = |x: f32, y: f32, kind| Part {
        center: Vec2::new(x, y),
        kind,
    };
    let columns = effect.params.len().clamp(1, 3);
    let rows = effect.params.len().div_ceil(columns);
    let size = Vec2::new((columns as f32 * 22.0).max(66.0), 70.0 + rows as f32 * 24.0);
    let (top, bottom) = (-size.y / 2.0, size.y / 2.0);
    let mut parts = vec![
        part(0.0, top + 20.0, PartKind::Jack { output: false }),
        part(0.0, top + 20.0, PartKind::Jack { output: true }),
        part(0.0, bottom - 16.0, PartKind::Footswitch { radius: 6.0 }),
        part(
            0.0,
            bottom - 32.0,
            PartKind::Led {
                radius: 2.5,
                color: Vec3::new(1.0, 0.08, 0.04),
            },
        ),
        part(
            0.0,
            bottom - 42.0,
            PartKind::Label {
                text: effect.name.to_uppercase(),
                cap_height: 4.0,
                ink: Vec3::ONE,
                bold: true,
            },
        ),
    ];
    parts[0].center.x = -size.x / 2.0;
    parts[1].center.x = size.x / 2.0;
    for param in 0..effect.params.len() {
        let x = ((param % columns) as f32 - (columns - 1) as f32 / 2.0) * 22.0;
        let y = top + 16.0 + (param / columns) as f32 * 24.0;
        let radius = 7.0;
        let style = KnobStyle::Fluted;
        parts.push(part(
            x,
            y,
            PartKind::Knob {
                param,
                radius,
                style,
            },
        ));
    }
    Face {
        size,
        height: 32.0,
        corner: 5.0,
        finish: Finish::PowderCoat(Vec3::new(0.05, 0.2, 0.35)),
        parts,
    }
}
