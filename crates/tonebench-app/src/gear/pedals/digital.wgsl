// A plain box with a pulse and its copies on a small screen.

const MIDDLE: vec2f = vec2f(0.0, 15.5);
const HALF_SCREEN: vec2f = vec2f(46.0, 12.5);

fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    let q = p - MIDDLE;
    let screen = box(q, HALF_SCREEN, 1.6);
    var glass = ink(hex(0x06161B));
    glass.height = 0.25;
    glass.rough = 0.12;
    out = over(out, glass, fill(screen));
    var rim = ink(hex(0x4C6A74));
    rim.height = 0.75;
    out = over(out, rim, line(screen, 0.8));
    // A faint grid.
    let grid = min(abs(fract(q.x / 5.75 + 0.5) - 0.5) * 5.75, abs(fract(q.y / 5.0 + 0.5) - 0.5) * 5.0);
    out.color += hex(0x1A4A50) * 0.6 * fill(grid - 0.08) * fill(screen + 0.8);

    // Seven thin bars make a pulse. Every copy has the same shape.
    let shape = array(0.30, 0.62, 1.0, 0.78, 0.50, 0.28, 0.14);
    for (var k = 0; k < 5; k++) {
        let level = pow(0.72, f32(k));
        for (var n = 0; n < 7; n++) {
            let x = -41.0 + 17.25 * f32(k) + 1.85 * f32(n);
            let half = max(9.6 * level * shape[n], 0.35);
            var bar = ink(mix(hex(0x0F5F5E), hex(0x54F2DC), level));
            bar.glow = hex(0x35E6D0) * 0.65 * level;
            out = over(out, bar, fill(box(q - vec2f(x, 0.0), vec2f(0.6, half), 0.5)));
        }
    }
    return out;
}
