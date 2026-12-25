// Basket cloth in a cream frame, all in bright covering.
fn paint(p: vec2f) -> Ink {
    let f = front(p, false, 5.0, 3.0);
    let w = weave(f.p, 3.0);
    let q = weave(f.p, 1.0);
    let straw = mix(hex(0x8A6236), hex(0xDDB77E), 0.55 * w.y + 0.45 * w.z);
    let grille = cloth(straw * mix(0.86, 1.05, q.x), 0.2 + 0.8 * w.x);
    var out = over(bare(), recess(grille, f), fill(f.d));
    var frame = ink(hex(0xF3ECDC));
    frame.height = 0.75;
    frame.rough = 0.3;
    out = over(out, frame, line(f.d - 2.0, 3.6));
    out = over(out, ink(hex(0x3A1605)), line(f.d - 2.0, 1.1));
    out = over(out, ink(hex(0x2A1004)), line(f.d, 0.5) + line(f.d - 3.9, 0.5));
    return corners(out, p, 12.0, ink(hex(0x111113)));
}
