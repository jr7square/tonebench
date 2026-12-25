// A steel sheet on eight springs in a tube frame. A driver sits in the middle and
// waves run out from it.

const MIDDLE: vec2f = vec2f(0.0, -30.0);
const SHEET: vec2f = vec2f(52.0, 20.0);

fn height(p: vec2f) -> f32 {
    let r = distance(p, MIDDLE + vec2f(-14.0, 3.0));
    let other = distance(p, MIDDLE + vec2f(84.0, -46.0));
    return sin(r * 0.95) * exp(-r * 0.030) + 0.35 * sin(other * 0.9) * exp(-other * 0.020);
}

fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    let q = p - MIDDLE;
    // The dark behind the frame.
    var back = ink(hex(0x0D161B) * (0.8 + 0.5 * fbm(p * 0.08, 4)));
    back.height = 0.1;
    out = over(out, back, fill(box(q, vec2f(64.0, 27.0), 3.0)));
    var tube = ink(hex(0x9FB0B5) * (0.5 + 0.6 * smoothstep(1.6, 0.0, abs(box(q, vec2f(62.5, 25.5), 3.0)))));
    tube.foil = 0.8;
    tube.rough = 0.35;
    tube.height = 0.85;
    out = over(out, tube, line(box(q, vec2f(62.5, 25.5), 3.0), 2.6));

    // Shadow of the sheet, then its springs.
    out.color *= 1.0 - 0.6 * smoothstep(3.0, -1.0, box(q - vec2f(1.5, 2.0), SHEET, 0.6));
    for (var k = 0; k < 8; k++) {
        let side = vec2f(select(-1.0, 1.0, k % 2 == 0), select(-1.0, 1.0, (k / 2) % 2 == 0));
        let far = k >= 4;
        let a = side * select(SHEET - 0.8, vec2f(16.0, SHEET.y - 0.8), far);
        let b = side * select(vec2f(61.0, 24.0), vec2f(20.0, 24.3), far);
        let along = clamp(dot(q - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
        let coil = 0.65 + 0.35 * sin(along * distance(a, b) * 5.5);
        var steel = ink(hex(0xDCE6E8) * coil);
        steel.foil = 0.7;
        steel.height = 0.7;
        out = over(out, steel, fill(segment(q, a, b) - 0.75));
    }

    let h = height(p);
    let slope = h - height(p + vec2f(-0.5, -0.6));
    let brushed = noise(vec2f(p.x * 0.05, p.y * 6.0)) - 0.5;
    let sheen = 0.52 + 0.16 * sin(q.x * 0.045 + q.y * 0.03 + 0.8) + 0.10 * brushed + 0.42 * slope;
    var sheet = ink(mix(hex(0x5E7580), hex(0xF3FAFA), clamp(sheen, 0.0, 1.0)));
    sheet.foil = 0.45;
    sheet.rough = 0.35;
    sheet.height = 0.62 + 0.04 * h;
    sheet.glow = hex(0x7FE8FF) * 0.10 * max(slope, 0.0);
    out = over(out, sheet, fill(box(q, SHEET, 0.6)));
    // The driver.
    let d = distance(p, MIDDLE + vec2f(-14.0, 3.0));
    var iron = ink(mix(hex(0x5B6A70), hex(0x182227), smoothstep(0.0, 3.4, d)));
    iron.height = 0.9;
    out = over(out, iron, fill(d - 3.2));
    var ring = ink(hex(0x7FE8FF));
    ring.glow = hex(0x7FE8FF) * 0.6;
    return over(out, ring, line(d - 2.1, 0.45));
}
