// Soft suede, tan cloth with black threads and thin gold piping.
fn paint(p: vec2f) -> Ink {
    // The nap lies this way here and that way there.
    let nap = fbm(p * 0.035 + 2.0 * fbm(p * 0.02, 3), 5);
    let fluff = noise(p * 3.1) * 0.5 + noise(p * 6.3) * 0.5;
    var out = ink(mix(hex(0x4E4A47), hex(0x8D8781), smoothstep(0.3, 0.7, nap)) * mix(0.82, 1.1, fluff));
    out.rough = 0.95;
    out.height = 0.4 + 0.2 * fluff;

    let f = front(p, false, 4.0, 6.0);
    let w = weave(f.p, 2.0);
    let i = floor(f.p / 2.0);
    var tan_ = mix(hex(0xA88652), hex(0xE3C791), w.z);
    tan_ = mix(tan_, hex(0x1E1712), 0.85 * step(2.5, abs(i.x + 2.0 * i.y) % 4.0));
    out = over(out, recess(cloth(tan_, w.x), f), fill(f.d));
    let gold = metal(hex(0xDDB25C), 0.25);
    out = cord(out, f.d - 0.8, 2.0, gold);
    let low = p - vec2f(0.0, HALF.y - EDGE - 0.5 * PANEL);
    return cord(out, box(low, vec2f(HALF.x - EDGE, 0.5 * PANEL) + 1.4, 3.0), 1.2, gold);
}
