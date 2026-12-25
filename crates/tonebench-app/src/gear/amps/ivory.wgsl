// A black punched grille behind two rails, in ivory covering.
fn paint(p: vec2f) -> Ink {
    let f = front(p, false, 1.5, 3.0);
    let hole = holes(f.p, 3.4, 1.15);
    var sheet = ink(hex(0x1A1A1D));
    sheet.rough = 0.4;
    sheet.height = 0.6;
    let deep = 0.05 * exp(-pow((f.p.y - 12.0) / 18.0, 2.0));
    var dark = ink(hex(0x020203) + hex(0x4C8DFF) * deep * 0.5);
    dark.glow = hex(0x3D7BFF) * deep * 1.6;
    dark.height = 0.0;
    var grille = over(sheet, dark, fill(hole));
    // Two slim rails across.
    let rail = abs(abs(f.p.y) - f.half.y * 0.72) - 0.9;
    var rod = metal(hex(0xC9CDD2), 0.2);
    rod.height = 1.0;
    grille.color *= 1.0 - 0.5 * fill(abs(abs(f.p.y - 1.6) - f.half.y * 0.72) - 1.2);
    grille = over(grille, rod, fill(rail));
    var out = over(bare(), recess(grille, f), fill(f.d));
    out = cord(out, f.d, 1.8, metal(hex(0xBFC3C8), 0.25));
    return corners(out, p, 13.0, ink(hex(0x101012)));
}
