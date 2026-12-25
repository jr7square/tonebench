// A plain box. Its only picture is a line that trembles until it meets a gate,
// and is silent behind it.

const MIDDLE: f32 = 18.0;
const GATE: f32 = 6.0;

fn trace(x: f32) -> f32 {
    let swell = smoothstep(-43.0, -34.0, x) * smoothstep(GATE - 2.0, GATE - 7.0, x);
    let step = floor(x / 0.95);
    let part = x / 0.95 - step;
    let a = (hash1(step) - 0.5) * select(-1.0, 1.0, step % 2.0 == 0.0);
    let b = (hash1(step + 1.0) - 0.5) * select(-1.0, 1.0, (step + 1.0) % 2.0 == 0.0);
    return MIDDLE + 15.0 * swell * mix(a, b, part);
}

fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    let dark = hex(0x24282A);

    var wire = ink(dark);
    wire.height = 0.62;
    // Distance to a steep line, not just the height above it.
    var d = 9.0;
    for (var k = -6; k < 6; k++) {
        let x = p.x + 0.35 * f32(k);
        d = min(d, segment(p, vec2f(x, trace(x)), vec2f(x + 0.35, trace(x + 0.35))));
    }
    let ends = abs(p.x) - 43.0;
    out = over(out, wire, fill(max(d - 0.5, ends)));

    // The gate: a bar that has come down between two stops.
    let q = p - vec2f(GATE, MIDDLE);
    var bar = ink(hex(0x1F8A5B));
    bar.height = 0.9;
    bar.glow = hex(0x1F8A5B) * 0.25;
    out = over(out, bar, fill(box(q, vec2f(1.7, 9.5), 0.8)));
    return out;
}
