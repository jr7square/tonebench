// What amplifiers have in common. The panel with the controls is a part of its
// own; this paints the covering around it and the front next to it.

const EDGE: f32 = 9.0;
const PANEL: f32 = 38.0;

struct Front {
    // Distance to its outline, negative inside.
    d: f32,
    // Measured from its middle.
    p: vec2f,
    half: vec2f,
}

// The front, below or above the panel.
fn front(p: vec2f, panel_above: bool, inset: f32, corner: f32) -> Front {
    let room = PANEL + 4.0;
    let top = -HALF.y + EDGE + select(0.0, room, panel_above);
    let bottom = HALF.y - EDGE - select(room, 0.0, panel_above);
    let half = vec2f(HALF.x - EDGE, 0.5 * (bottom - top)) - inset;
    let q = p - vec2f(0.0, 0.5 * (top + bottom));
    return Front(box(q, half, corner), q, half);
}

fn bare() -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    return out;
}

fn metal(color: vec3f, rough: f32) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = rough;
    out.height = 0.8;
    return out;
}

// Threads that go over and under each other: the relief, whether the one on top
// runs up and down, and a number of its own for each.
fn weave(p: vec2f, pitch: f32) -> vec3f {
    let q = p / pitch;
    let i = floor(q);
    let f = q - i;
    let up = abs(i.x + i.y) % 2.0;
    let across = select(f.y, f.x, up > 0.5);
    let along = select(f.x, f.y, up > 0.5);
    let height = sin(PI * across) * (0.62 + 0.38 * sin(PI * along));
    return vec3f(height, up, hash21(i));
}

fn cloth(color: vec3f, height: f32) -> Ink {
    var out = ink(color * mix(0.34, 1.12, height));
    out.rough = 0.8;
    out.height = 0.15 + 0.35 * height;
    return out;
}

// Something that lies behind the frame, in its shadow. The light comes from the
// upper left.
fn recess(under: Ink, f: Front) -> Ink {
    var out = under;
    let shade = box(f.p - vec2f(2.6, 3.4), f.half, 2.0);
    let dark = 0.22 + 0.78 * smoothstep(0.5, 6.0, -shade);
    out.color *= dark * mix(0.82, 1.06, smoothstep(f.half.y, -f.half.y, f.p.y));
    out.glow *= dark;
    return out;
}

// A round cord along a line of distance `d`.
fn cord(out: Ink, d: f32, width: f32, cord_: Ink) -> Ink {
    var c = cord_;
    let r = clamp(abs(d) / (0.5 * width), 0.0, 1.0);
    c.color *= mix(1.1, 0.5, r * r);
    c.height = 0.5 + 0.5 * sqrt(1.0 - r * r);
    var seam = ink(vec3f(0.004));
    seam.height = 0.1;
    let under = over(out, seam, line(d, width + 1.1) * 0.75);
    return over(under, c, line(d, width));
}

// Metal or plastic on the corners of the box.
fn corners(out: Ink, p: vec2f, size: f32, guard_: Ink) -> Ink {
    let c = HALF - abs(p);
    let guard = max(max(c.x, c.y) - size, (c.x + c.y) - size * 1.35);
    let rivet = length(c - vec2f(size * 0.46)) - 1.3;
    var g = guard_;
    g.height = 0.75 + 0.25 * smoothstep(0.2, -0.9, rivet);
    var result = over(out, g, fill(guard));
    result = over(result, ink(vec3f(0.004)), line(rivet, 0.3) * fill(guard) * 0.8);
    return over(result, ink(vec3f(0.004)), line(guard, 0.4) * 0.8);
}

// Distance to the nearest hole of a hexagonal pattern.
fn holes(p: vec2f, pitch: f32, radius: f32) -> f32 {
    let cell = vec2f(pitch, pitch * 1.7320508);
    let a = (fract(p / cell) - 0.5) * cell;
    let b = (fract(p / cell + 0.5) - 0.5) * cell;
    return sqrt(min(dot(a, a), dot(b, b))) - radius;
}

// How much a round speaker behind cloth shows: a soft ring.
fn speaker(p: vec2f, radius: f32) -> f32 {
    let r = length(p);
    return smoothstep(radius + 2.0, radius - 3.0, r) * (0.75 + 0.25 * smoothstep(radius * 0.2, radius, r));
}

