// Dark cloth over two speakers, metal rails, and a blue line under the panel.
fn paint(p: vec2f) -> Ink {
    let f = front(p, true, 0.0, 1.5);
    let w = weave(f.p, 1.6);
    var slate = mix(hex(0x2A2E33), hex(0x59616A), w.z);
    slate = mix(slate, hex(0x90A2B2), 0.7 * step(0.8, w.z) * (1.0 - w.y));
    let two = max(speaker(f.p - vec2f(51.0, 3.0), 45.0), speaker(f.p + vec2f(51.0, -3.0), 45.0));
    slate *= 1.0 - 0.38 * two;
    var out = over(bare(), recess(cloth(slate, w.x), f), fill(f.d));
    let strip = f.p.y + f.half.y - 3.4;
    var blue = ink(hex(0x2F7FC4));
    blue.glow = hex(0x2F8FE8) * 0.10;
    out = over(out, metal(hex(0xC9D0D6), 0.2), fill(max(abs(strip) - 2.6, f.d)));
    out = over(out, blue, fill(max(abs(strip) - 1.1, f.d)));
    out = cord(out, f.d, 1.4, metal(hex(0xB9BFC5), 0.25));
    return corners(out, p, 16.0, metal(hex(0xC4C9CE), 0.25));
}
