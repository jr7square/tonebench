// Dark cloth, metal rails, and a blue line under the panel. The combo has two
// speakers with bright caps.
fn head(p: vec2f) -> Ink {
    return chest(p, false);
}

fn combo(p: vec2f) -> Ink {
    return chest(p, true);
}

fn chest(p: vec2f, loud: bool) -> Ink {
    let f = front(p, true, 0.0, 1.5);
    let w = weave(f.p, 1.6);
    var slate = mix(hex(0x2A2E33), hex(0x59616A), w.z);
    slate = mix(slate, hex(0x90A2B2), 0.7 * step(0.8, w.z) * (1.0 - w.y));
    var front_ = recess(cloth(slate, w.x), f);
    if loud {
        let two = rig(f, vec2f(2.0, 1.0), metal(hex(0xDCE1E6), 0.15));
        front_ = veil(f, two, cloth(slate * 1.25, w.x), w.x);
    }
    var out = over(bare(), front_, fill(f.d));
    let strip = f.p.y + f.half.y - 3.4;
    var blue = ink(hex(0x2F7FC4));
    blue.glow = hex(0x2F8FE8) * 0.10;
    out = over(out, metal(hex(0xC9D0D6), 0.2), fill(max(abs(strip) - 2.6, f.d)));
    out = over(out, blue, fill(max(abs(strip) - 1.1, f.d)));
    out = cord(out, f.d, 1.4, metal(hex(0xB9BFC5), 0.25));
    return corners(out, p, 16.0, metal(hex(0xC4C9CE), 0.25));
}
