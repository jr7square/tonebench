// Wooden shells, one behind the other, that lead the sound from the stage.

const STAGE: vec2f = vec2f(0.0, -22.0);

fn shell(q: vec2f) -> f32 {
    // Wider than high, with a gently arched ceiling.
    let top = -21.0 + 0.0052 * q.x * q.x;
    return max(abs(q.x) - 47.0, top - q.y);
}

fn paint(p: vec2f) -> Ink {
    var out = ink(hex(0x5A2A14));
    for (var i = 0; i < 10; i++) {
        let near = f32(i) / 9.0;
        let depth = 2.3 * pow(0.79, f32(i));
        let q = (p - STAGE) / depth;
        let d = shell(q) * depth;
        let grain = fbm(vec2f(q.x * 0.06 + 9.0 * f32(i), q.y * 0.5), 5);
        let slats = 0.86 + 0.14 * smoothstep(0.1, 0.3, abs(fract(q.x / 3.0) - 0.5));
        var wood = ink(mix(hex(0x7A3A1A), hex(0xE09A4E), pow(near, 0.9)) * (0.7 + 0.6 * grain) * slats);
        wood.height = 0.75 - 0.6 * near;
        wood.glow = hex(0xFFB55E) * 0.16 * near * near;
        out = over(out, wood, fill(d));
        // The shell in front shades it, and a lamp behind the edge warms it.
        out.color *= 1.0 - mix(0.30, 0.72, near) * exp(min(d, 0.0) * 0.28 / depth) * fill(d);
        var lamp = ink(hex(0xFFD08A));
        lamp.glow = hex(0xFFB457) * (0.35 + 0.4 * near);
        out = over(out, lamp, line(d + 0.45 * depth, 0.42 * depth));
    }
    // The stage, lit from above.
    let s = p - STAGE;
    let floor_ = smoothstep(4.0, 5.0, s.y);
    let boards = 0.85 + 0.15 * step(0.08, abs(fract(s.x / (1.0 + 0.12 * s.y) * 0.5) - 0.5));
    let pool = exp(-0.012 * dot(s * vec2f(0.55, 1.4), s * vec2f(0.55, 1.4)));
    let inside = fill(max(abs(s.x) - 13.5 - 1.0 * max(s.y, 0.0), -s.y + 4.2));
    var planks = ink(hex(0xE8B06A) * boards * (0.35 + 0.9 * pool));
    planks.glow = hex(0xFFC57A) * 0.35 * pool;
    out = over(out, planks, floor_ * inside * step(s.y, 13.0));
    let light = exp(-length(s * vec2f(0.8, 1.0)) * 0.13);
    out.color += hex(0xFFDDA0) * 0.7 * light;
    out.glow += hex(0xFFCF8A) * 0.5 * light;
    // A lone guitar on its stand.
    let g = (s - vec2f(0.0, 4.6)) * vec2f(1.0, 1.0);
    let body = min(length(g - vec2f(0.0, 2.2)) - 2.0, length(g + vec2f(0.0, 0.4)) - 1.5);
    let guitar = min(body, segment(g, vec2f(0.0, 0.0), vec2f(0.0, -7.6)) - 0.35);
    out = over(out, ink(hex(0x2B0F08)), fill(min(guitar, box(g + vec2f(0.0, 8.2), vec2f(0.75, 1.1), 0.3))));

    // Rows of seats, seen from behind.
    for (var i = 0; i < 6; i++) {
        let k = f32(i);
        let size = 1.4 + 0.55 * k;
        let y = -8.5 + 2.0 * k + 0.16 * k * k + 0.0009 * p.x * p.x * (1.0 + 0.2 * k);
        let u = p.x / (size * 2.3) + 0.5 * k;
        let seat = vec2f((fract(u) - 0.5) * size * 2.3, p.y - y);
        let d = box(seat - vec2f(0.0, size), vec2f(size, size * 1.1), size * 0.55);
        var velvet = ink(mix(hex(0x9A2B22), hex(0x3A0E0C), k / 5.0) * (1.15 - 0.35 * smoothstep(-0.2, size, seat.y)));
        velvet.height = 0.55;
        velvet.rough = 0.8;
        out = over(out, ink(hex(0x120605)), fill(-seat.y) * 0.75);
        out = over(out, velvet, fill(d));
    }
    var front = ink(hex(0x1C0F0A) * (0.85 + 0.4 * fbm(vec2f(p.x * 0.04, p.y * 0.8), 5)));
    front.height = 0.6;
    out = over(out, front, smoothstep(5.0, 6.0, p.y));
    var trim = ink(hex(0xE2B05C));
    trim.foil = 1.0;
    trim.height = 0.75;
    return over(out, trim, line(p.y - 6.0, 0.8));
}
