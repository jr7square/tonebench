// A plain cream box. The wave on it swells to its end, where a note begins.

const MIDDLE: f32 = -37.0;

fn size(x: f32) -> f32 {
    let t = clamp((x + 50.0) / 84.0, 0.0, 1.0);
    return 17.0 * pow(t, 2.3) + 0.35;
}

fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    // Bars, tallest last.
    let pitch = 2.8;
    let n = round((p.x + 50.0) / pitch);
    if n >= 0.0 && n <= 30.0 {
        let x = -50.0 + pitch * n;
        let wave = 0.62 + 0.38 * abs(sin(n * 1.9 + 0.7 * sin(n * 0.8)));
        let half = max(size(x) * wave, 0.7);
        var bar = ink(mix(hex(0xF0A08A), hex(0xE2452F), n / 30.0));
        bar.height = 0.68;
        bar.glow = hex(0xE2452F) * 0.18 * n / 30.0;
        out = over(out, bar, fill(box(p - vec2f(x, MIDDLE), vec2f(0.85, half), 0.8)));
    }
    // Two arrows that point back.
    for (var k = 0; k < 2; k++) {
        let q = p - vec2f(43.5 + 6.6 * f32(k), MIDDLE);
        let d = max(abs(q.y) * 0.80 - 0.60 * (q.x + 4.2), q.x - 2.6);
        var arrow = ink(hex(0x2A1E2B));
        arrow.height = 0.68;
        out = over(out, arrow, fill(d));
    }
    return out;
}
