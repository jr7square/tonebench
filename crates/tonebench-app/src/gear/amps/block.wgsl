// Black steel mesh with two bright bars across.
fn paint(p: vec2f) -> Ink {
    let f = front(p, false, 1.0, 2.0);
    let cell = vec2f(5.0, 3.0);
    let q = f.p / cell;
    let u = abs(fract(vec2f(q.x + q.y, q.x - q.y) * 0.5) - 0.5);
    let wire = min(0.5 - u.x, 0.5 - u.y) * 4.6;
    let behind = 0.03 * exp(-pow((f.p.y - 14.0) / 16.0, 2.0));
    var mesh = ink(hex(0x040405) + hex(0xFF7A2A) * behind);
    mesh.glow = hex(0xFF5A14) * behind * 1.4;
    mesh.height = 0.0;
    var steel = metal(hex(0x4C4F54), 0.45);
    mesh = over(mesh, steel, fill(wire - 0.55));
    var out = over(bare(), recess(mesh, f), fill(f.d));
    for (var i = -1; i <= 1; i += 2) {
        let bar = abs(f.p.y - f32(i) * f.half.y * 0.56);
        var chrome = metal(hex(0xD8DCE1) * mix(1.1, 0.5, bar / 2.2), 0.2);
        chrome.height = 1.0;
        let inside = max(bar - 2.2, f.d);
        out.color *= 1.0 - 0.5 * fill(max(abs(f.p.y - f32(i) * f.half.y * 0.56 - 2.6) - 1.6, f.d));
        out = over(out, chrome, fill(inside));
    }
    out = cord(out, f.d, 1.6, metal(hex(0xA9ADB3), 0.3));
    return corners(out, p, 13.0, ink(hex(0x0A0A0B)));
}
