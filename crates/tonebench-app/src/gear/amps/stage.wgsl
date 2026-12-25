// Charcoal cloth with silver threads and crisp white piping.
fn paint(p: vec2f) -> Ink {
    let f = front(p, false, 3.0, 1.0);
    let w = weave(f.p, 1.8);
    let row = floor(f.p.y / 1.8);
    var gray = mix(hex(0x1C1D1F), hex(0x505357), w.z);
    gray = mix(gray, hex(0xB9BDC2), 0.8 * step(0.72, hash1(row + 3.0)) * (1.0 - w.y));
    var out = over(bare(), recess(cloth(gray, w.x), f), fill(f.d));
    let white = ink(hex(0xF4F4F0));
    out = cord(out, f.d - 1.4, 2.4, white);
    let outer = box(p, HALF - 3.4, 3.0);
    return cord(out, outer, 1.5, white);
}
