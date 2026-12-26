// Black covering, salt-and-pepper cloth and gold piping.
fn head(p: vec2f) -> Ink {
    let f = front(p, false, 3.5, 2.0);
    let w = weave(f.p, 2.4);
    let salt = mix(hex(0xB9B09A), hex(0xEDE5CF), w.z);
    let pepper = mix(hex(0x0D0D0E), hex(0x2B2A29), w.z);
    let grille = cloth(mix(pepper, salt, w.y), w.x);
    var out = over(bare(), recess(grille, f), fill(f.d));
    let gold = metal(hex(0xE0B254), 0.25);
    out = cord(out, f.d - 1.6, 2.4, gold);
    // A second line of it around the panel.
    out = cord(out, panel(p) - 1.5, 1.4, gold);
    return corners(out, p, 12.0, ink(hex(0x0B0B0C)));
}
