// Lacquered tweed all over, and a dark red cloth with gold stripes.
fn paint(p: vec2f) -> Ink {
    let q = rot(PI / 4.0) * p;
    let t = weave(q, 1.5);
    let stripe = floor(q.x / 1.5);
    var thread = mix(hex(0xC9964A), hex(0xEBC884), t.z);
    thread = mix(thread, hex(0x7A4A1E), 0.85 * step(1.5, abs(stripe) % 3.0) * (1.0 - t.y));
    var out = cloth(thread, 0.35 + 0.65 * t.x);
    // Lacquer has yellowed it, more so near the edges.
    let worn = smoothstep(0.0, 26.0, min(HALF.x - abs(p.x), HALF.y - abs(p.y)));
    out.color *= mix(vec3f(0.62, 0.50, 0.36), vec3f(1.0, 0.95, 0.84), worn) * mix(0.84, 1.08, fbm(p * 0.05, 4));
    out.rough = 0.42;

    let f = front(p, true, 5.0, 13.0);
    let w = weave(f.p, 1.5);
    var red = mix(hex(0x4A1512), hex(0x7C2A20), w.z);
    let bar = abs(fract(f.p.x / 9.0) - 0.5) * 9.0;
    red = mix(red, hex(0xE0B45E), fill(bar - 0.75) * 0.9);
    let rung = abs(fract(f.p.y / 9.0) - 0.5) * 9.0;
    red = mix(red, hex(0xC08C40), fill(rung - 0.4) * 0.55);
    red *= 1.0 - 0.22 * speaker(f.p, 48.0);
    out = over(out, recess(cloth(red, w.x), f), fill(f.d));
    var lip = ink(hex(0x3A2010));
    return cord(out, f.d + 0.3, 2.2, lip);
}
