// Brushed steel, cut open in slanted blades and lit in blue from behind.
fn paint(p: vec2f) -> Ink {
    let f = front(p, false, 1.0, 2.0);
    let brushed = 0.82 + 0.18 * noise(vec2f(f.p.x * 0.6, f.p.y * 9.0));
    var sheet = metal(hex(0x9DA2A9) * brushed, 0.3);
    // Blades lean outwards from the middle.
    let lean = f.p.x + 0.42 * f.p.y * sign(f.p.x);
    let blade = (fract(lean / 9.0) - 0.5) * 9.0;
    let tall = f.half.y - 9.0;
    let gap = max(abs(blade) - 2.5, abs(f.p.y) - tall + 3.0 * abs(blade) / 2.5);
    let cut = max(gap, 8.0 - abs(lean));
    let light = exp(-pow(f.p.x / 78.0, 2.0)) * (0.55 + 0.45 * smoothstep(-tall, tall, f.p.y));
    var glow_ = ink(hex(0x05070B) + hex(0x3C8CFF) * 0.06 * light);
    glow_.glow = hex(0x2F86FF) * 0.50 * light;
    glow_.height = 0.0;
    let mesh = holes(f.p, 2.4, 0.8);
    glow_ = over(glow_, ink(hex(0x0B0C0F)), (1.0 - fill(mesh)) * 0.8);
    sheet = over(sheet, glow_, fill(cut));
    sheet = over(sheet, metal(hex(0xE8ECF0), 0.15), line(cut - 0.3, 0.5));
    var out = over(bare(), sheet, fill(f.d));
    out = over(out, ink(vec3f(0.004)), line(f.d, 0.8));
    return corners(out, p, 13.0, ink(hex(0x0C0D0F)));
}
