// Brown cloth with a lattice of diamonds, a gold strip and white piping.
fn paint(p: vec2f) -> Ink {
    let f = front(p, true, 2.0, 2.0);
    let w = weave(f.p, 1.5);
    var brown = mix(hex(0x351A14), hex(0x5C2F22), w.z);
    // Diamonds are taller than wide.
    let q = f.p / vec2f(9.0, 13.0);
    let u = abs(fract(vec2f(q.x + q.y, q.x - q.y)) - 0.5);
    let lattice = min(0.5 - u.x, 0.5 - u.y) * 7.4;
    brown = mix(brown, hex(0xD2AE7E), fill(lattice - 0.55) * 0.95);
    let heart = max(u.x, u.y) * 7.4;
    brown = mix(brown, hex(0x8E5A40), fill(heart - 0.9) * 0.9);
    let two = max(speaker(f.p - vec2f(50.0, 0.0), 42.0), speaker(f.p + vec2f(50.0, 0.0), 42.0));
    brown *= 1.0 - 0.22 * two;
    var out = over(bare(), recess(cloth(brown, 0.3 + 0.7 * w.x), f), fill(f.d));
    // The strip that parts the front.
    let bar = abs(f.p.y + f.half.y * 0.62) - 1.6;
    out = over(out, metal(hex(0xE3B65A), 0.2), fill(max(bar, f.d)));
    out = over(out, ink(vec3f(0.006)), line(bar, 0.5) * fill(f.d));
    out = cord(out, f.d - 0.9, 2.0, ink(hex(0xF1EBDC)));
    return corners(out, p, 12.0, metal(hex(0xD9B05C), 0.25));
}
