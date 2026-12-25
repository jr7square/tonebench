// A black sheet with long slots, and power tubes at work behind them.
fn paint(p: vec2f) -> Ink {
    let f = front(p, false, 1.0, 2.5);
    let q = vec2f(f.p.x, (fract(f.p.y / 6.0) - 0.5) * 6.0);
    let third = (fract(f.p.x / 68.0 + 0.5) - 0.5) * 68.0;
    let slot = box(vec2f(third, q.y), vec2f(30.0, 1.5), 1.5);
    let k = (fract(f.p.x / 34.0 + 0.5) - 0.5) * 34.0;
    let tube = exp(-pow(k / 7.0, 2.0) - pow((f.p.y - 8.0) / 22.0, 2.0));
    var inside = ink(hex(0x060304) + hex(0xFF7A24) * 0.10 * tube);
    inside.glow = hex(0xFF5E12) * 0.75 * tube;
    inside.height = 0.0;
    var sheet = ink(hex(0x151417));
    sheet.rough = 0.38;
    sheet.height = 0.7;
    var out = over(sheet, inside, fill(slot));
    out = over(out, metal(hex(0x55535C), 0.3), line(slot - 0.4, 0.5));
    out = over(bare(), recess(out, f), fill(f.d));
    out = cord(out, f.d, 1.8, metal(hex(0xD5D8DE), 0.2));
    return corners(out, p, 13.0, metal(hex(0xC6CAD1), 0.22));
}
