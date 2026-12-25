// A sheet of polished tread plate, held by hexagon screws.
fn paint(p: vec2f) -> Ink {
    let f = front(p, false, 1.0, 2.5);
    // Lozenges, turned one way and the other in turn.
    let pitch = 8.6;
    let q = rot(PI / 4.0) * f.p / pitch;
    let i = floor(q);
    let turn = abs(i.x + i.y) % 2.0;
    let c = (q - i - 0.5) * pitch;
    let a = select(c, c.yx, turn > 0.5);
    // Two arcs that meet in points.
    let lens = length(vec2f(a.x, abs(a.y) + 6.6)) - 8.0;
    let bump = smoothstep(0.5, -1.0, lens);
    let brushed = 0.86 + 0.14 * noise(vec2f(f.p.x * 0.4, f.p.y * 9.0));
    var plate = metal(mix(hex(0x8B9097), hex(0xE6EAEE), bump) * brushed, mix(0.34, 0.16, bump));
    plate.height = 0.35 + 0.6 * bump;
    // The sheet mirrors a dim room.
    plate.color *= 0.72 + 0.4 * smoothstep(0.3, 0.7, fbm(vec2f(f.p.x * 0.012 + f.p.y * 0.02, 1.0), 3));
    var out = over(bare(), plate, fill(f.d));
    out = over(out, ink(vec3f(0.004)), line(f.d, 0.9));
    let s = abs(f.p) - f.half + 6.0;
    let screw = length(s) - 2.6;
    out = over(out, metal(hex(0x3C3F44), 0.3), fill(screw));
    let h = abs(s);
    out = over(out, ink(vec3f(0.002)), fill(max(h.x * 0.866 + h.y * 0.5, h.y) - 1.3));
    return corners(out, p, 14.0, metal(hex(0xC5CAD0), 0.2));
}
