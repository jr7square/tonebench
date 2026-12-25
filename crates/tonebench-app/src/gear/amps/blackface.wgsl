// Silver cloth with a sparkle, in a thin frame of aluminium.
fn paint(p: vec2f) -> Ink {
    let f = front(p, true, 0.0, 2.0);
    let w = weave(f.p, 1.7);
    var silver = mix(hex(0x8F979C), hex(0xDDE2E4), w.z);
    // Dark threads run down at uneven distances.
    let column = floor(f.p.x / 1.7);
    silver = mix(silver, hex(0x33383C), 0.75 * step(0.70, hash1(column)) * w.y);
    silver = mix(silver, hex(0x5E8C9A), 0.5 * step(0.9, w.z));
    silver *= 1.0 - 0.16 * speaker(f.p - vec2f(0.0, 0.0), 50.0);
    var grille = cloth(silver, w.x);
    grille.foil = 0.35 * step(0.55, w.z);
    grille.rough = 0.35;
    var out = over(bare(), recess(grille, f), fill(f.d));
    out = cord(out, f.d + 0.6, 1.8, metal(hex(0xC9CED2), 0.25));
    return corners(out, p, 13.0, metal(hex(0xB4B9BE), 0.3));
}
