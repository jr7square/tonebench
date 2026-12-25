// Silver and blue cloth in a broad frame of brushed aluminium.
fn paint(p: vec2f) -> Ink {
    let f = front(p, false, 5.0, 2.0);
    let w = weave(f.p, 1.7);
    var silver = mix(hex(0x9FA8B0), hex(0xE4E9EC), w.z);
    // A check of blue threads.
    let i = floor(f.p / 1.7);
    let check = max(step(4.5, abs(i.x) % 6.0) * w.y, step(4.5, abs(i.y) % 6.0) * (1.0 - w.y));
    silver = mix(silver, hex(0x1F4C93), 0.9 * check);
    silver = mix(silver, hex(0x16181C), 0.6 * step(0.86, w.z));
    var grille = cloth(silver, w.x);
    grille.foil = 0.3 * step(0.5, w.z) * (1.0 - check);
    grille.rough = 0.35;
    var out = over(bare(), recess(grille, f), fill(f.d));
    let brushed = 0.85 + 0.15 * noise(vec2f(f.p.x * 0.5, f.p.y * 8.0));
    var frame = metal(hex(0xCDD2D7) * brushed, 0.28);
    out = over(out, frame, line(f.d - 2.0, 4.0));
    out = over(out, ink(vec3f(0.004)), line(f.d, 0.5) + line(f.d - 4.0, 0.5));
    return corners(out, p, 14.0, metal(hex(0xB9BEC4), 0.25));
}
