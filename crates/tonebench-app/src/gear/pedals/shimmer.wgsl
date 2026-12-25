// Seven steps of light climb from the hills into the stars. A knob stands on each.

fn paint(p: vec2f) -> Ink {
    let up = (p.y + 62.5) / 125.0;
    var c = mix(hex(0x0B1030), hex(0x3B3A7A), smoothstep(0.0, 0.62, up));
    c = mix(c, hex(0x8C5A86), 0.55 * smoothstep(0.55, 0.80, up));
    // Haze.
    c *= 0.88 + 0.24 * fbm(p * vec2f(0.02, 0.05) + 3.0, 5);
    var out = ink(c);
    let cell = floor(p / 4.2);
    let h = hash22(cell + 11.0);
    let star = distance(p / 4.2, cell + 0.15 + 0.7 * h) * 4.2;
    let bright = step(0.45, h.y) * smoothstep(0.75, 0.25, up);
    out.color += vec3f(0.95, 0.9, 0.8) * fill(star - 0.10 - 0.24 * h.x * h.x) * bright;
    out.glow += vec3f(0.5, 0.48, 0.4) * fill(star - 0.10 - 0.24 * h.x * h.x) * bright;

    // Light falls from above the last step.
    let source = vec2f(67.0, -66.0);
    let v = p - source;
    let turn = atan2(v.x, v.y);
    let rays = 0.55 + 0.9 * fbm(vec2f(turn * 7.0, 2.0), 3);
    let fall = exp(-length(v) * 0.024) * rays;
    out.color += hex(0xFFE2A6) * 0.75 * fall;
    out.glow += hex(0xFFD890) * 0.30 * fall;

    // The steps: slabs of light with a riser that fades downwards.
    for (var k = 0; k < 7; k++) {
        let i = f32(k);
        let near = i / 6.0;
        let at = vec2f(-55.5 + 18.5 * i, 40.6 - 9.0 * i);
        let q = p - at;
        let half = 9.25;
        let within = fill(abs(q.x) - half);
        // Dimmed behind the lettering.
        let calm = smoothstep(3.0, -1.5, box(q + vec2f(0.0, 3.3), vec2f(8.0, 1.6), 1.5));
        out.color = mix(out.color, hex(0x1B1D48), 0.85 * calm);
        out.glow *= 1.0 - calm;
        let below = max(q.y, 0.0);
        let beam = exp(-below * 0.085) * step(0.0, q.y) * within;
        out.color = mix(out.color, mix(hex(0x5B5AA8), hex(0xE9C27E), near) * 0.42, 0.55 * beam);
        out.glow += mix(hex(0x5560C8), hex(0xFFD07A), near) * 0.10 * beam;
        var slab = ink(mix(hex(0xB9B7F2), hex(0xFFE9B4), near));
        slab.glow = mix(hex(0x8088F0), hex(0xFFD98A), near) * 0.75;
        slab.height = 0.8;
        out = over(out, slab, fill(box(q, vec2f(half - 0.5, 0.65), 0.6)));
    }

    // Quiet hills in front.
    let hill = 41.0 + 3.5 * sin(p.x * 0.045 + 1.0) + 3.0 * (fbm(vec2f(p.x * 0.05, 4.0), 4) - 0.5);
    var land = ink(mix(hex(0x141A40), hex(0x0A0E26), smoothstep(hill, 62.0, p.y)));
    land.height = 0.6;
    return over(out, land, fill(hill - p.y));
}
