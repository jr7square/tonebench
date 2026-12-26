// Lying on the stage of a great hall and looking up: a chandelier under a gilded
// dome, and the balconies around it.

const EYE: vec2f = vec2f(0.0, -22.5);

fn sparkle(p: vec2f, size: f32) -> f32 {
    let q = abs(p);
    return exp(-min(q.x, q.y) / 0.11) * exp(-max(q.x, q.y) / size) + exp(-length(p) / 0.45);
}

fn paint(p: vec2f) -> Ink {
    let v = p - EYE;
    let r = length(v);
    let a = atan2(v.y, v.x);

    // The dome: ribs that meet above the lamp, with sunken panels between them.
    let light = exp(-r / 34.0);
    let n = 24.0;
    let turn = a / TAU * n;
    let cell = fract(turn) - 0.5;
    let wide = TAU * r / n;
    // Rows are closer together towards the middle.
    let row = log(max(r, 1.0) / 13.0) / log(1.36);
    let q = vec2f(cell * wide, (fract(row) - 0.5) * r * 0.307);
    let half = vec2f(wide * 0.5, r * 0.1535);
    let panel = box(q, half - 0.045 * r - 0.2, 0.05 * r);
    var out = plated(mix(hex(0x5A3410), hex(0xF0C878), 0.18 + 0.82 * light), 0.85, 0.28);
    out.glow = hex(0xFF9C3A) * light * 0.18;
    // Each panel steps down twice, and holds a gilded rose.
    let toward = dot(normalize(q + vec2f(0.001)), vec2f(0.0, 1.0));
    var coffer = ink(mix(hex(0x1C0508), hex(0x8A1A22), 0.10 + 0.9 * light) * (0.72 + 0.35 * toward));
    coffer.height = 0.25;
    coffer.glow = hex(0xFF5A28) * light * 0.10;
    out = over(out, coffer, fill(panel));
    out = over(out, plated(mix(hex(0x3A1E08), hex(0xE8B860), light), 0.55, 0.3), line(panel + 0.018 * r + 0.4, 0.010 * r + 0.12));
    let petals = length(q) - (0.036 * r + 0.25) * (1.0 + 0.35 * cos(6.0 * atan2(q.y, q.x)));
    out = over(out, plated(mix(hex(0x8A5A20), hex(0xFFE2A0), light), 0.75, 0.25), fill(petals));

    // Beyond the dome: two balconies with red fronts and rows of little lamps.
    let tier = r - 56.0;
    if tier > -1.5 {
        let k = floor(max(tier, 0.0) / 13.0);
        let t = max(tier, 0.0) - 13.0 * k;
        var seats = ink(mix(hex(0x0A0204), hex(0x3A0A10), smoothstep(13.0, 5.0, t)));
        let heads = length(vec2f((fract(a * r / 3.4) - 0.5) * 3.4, (fract(t / 3.2) - 0.5) * 3.2)) - 1.05;
        seats.color = mix(seats.color, hex(0x5E121C) * smoothstep(13.0, 4.0, t), fill(heads) * step(5.0, t));
        seats.height = 0.3;
        out = over(out, seats, fill(-tier));
        var front = ink(hex(0x8E1824) * (0.55 + 0.45 * abs(cos(a * 40.0))));
        front.height = 0.8;
        front.rough = 0.6;
        out = over(out, front, fill(abs(t - 2.6) - 2.0) * fill(-tier));
        out = over(out, plated(hex(0xE9B95E), 0.95, 0.2), fill(abs(abs(t - 2.6) - 2.2) - 0.35) * fill(-tier - 0.2));
        let lamp = vec2f((fract(a * 9.0) - 0.5) * r / 9.0, t - 2.6);
        out.color += hex(0xFFE0A0) * exp(-length(lamp) / 0.7);
        out.glow += hex(0xFFB650) * (exp(-length(lamp) / 0.8) + 0.25 * exp(-length(lamp) / 3.0)) * step(0.0, tier);
    }

    // The chandelier: tiers of crystal, the widest nearest to us.
    out.color *= mix(0.72, 1.0, smoothstep(34.0, 42.0, r));
    let radii = array(18.0, 25.0, 33.0);
    let counts = array(20.0, 28.0, 36.0);
    for (var i = 0; i < 3; i++) {
        let ring = r - radii[i];
        let glint = counts[i];
        out = over(out, plated(hex(0xF3CD80), 0.9, 0.16), line(ring, 1.0));
        // Drops of cut glass hang from it.
        let c = a / TAU * glint + 0.5 * f32(i);
        let id = floor(c);
        let h = hash1(id + 31.0 * f32(i));
        let w = vec2f((fract(c) - 0.5) * TAU * r / glint, ring - 2.6);
        let drop = max(abs(w.x) * 1.45 + abs(w.y) * 0.62 - 1.75, -w.y - 2.6);
        let facet = 0.35 + 0.65 * abs(fract(w.x * 0.55 + w.y * 0.33 + h) * 2.0 - 1.0);
        var glass = ink(mix(hex(0xE8A24C), hex(0xFFFCEC), facet));
        glass.glow = mix(hex(0xFF9830), hex(0xFFF0C8), facet) * (0.40 + 0.35 * h);
        glass.height = 0.95;
        glass.rough = 0.08;
        out = over(out, glass, fill(drop));
        // Candles between the drops.
        let c2 = c + 0.5;
        let flame = vec2f((fract(c2) - 0.5) * TAU * r / glint, ring + 1.6);
        let on = step(0.5, fract(floor(c2) * 0.5));
        let bright = (exp(-length(flame) / 0.55) + 0.30 * exp(-length(flame) / 2.0)) * on;
        out.color += hex(0xFFE2A8) * bright;
        out.glow += hex(0xFFC260) * bright * 1.1;
    }
    // Chains of beads lead to the hub.
    let spoke = a / TAU * 12.0;
    let off = abs(fract(spoke) - 0.5) * TAU * r / 12.0;
    let bead = length(vec2f(off, (fract(r / 1.5) - 0.5) * 1.5)) - 0.5;
    var crystal = ink(hex(0xFFF4D8));
    crystal.glow = hex(0xFFD080) * 0.5;
    crystal.height = 0.9;
    out = over(out, crystal, fill(bead) * step(r, 32.0) * step(14.0, r));
    // The whole thing glows.
    out.glow += hex(0xFFB050) * (0.30 * exp(-abs(r - 17.0) / 6.0) + 0.10 * exp(-abs(r - 31.0) / 8.0));
    let flashes = array(vec3f(-17.0, -20.5, 3.0), vec3f(24.0, -21.0, 2.4), vec3f(29.5, 15.0, 2.8), vec3f(-31.5, 9.0, 2.2), vec3f(-8.0, 24.5, 2.0));
    for (var i = 0; i < 5; i++) {
        let s = sparkle(v - flashes[i].xy, flashes[i].z);
        out.color += hex(0xFFF6DC) * s;
        out.glow += hex(0xFFE0A0) * s * 0.8;
    }

    // Dark behind the name and the controls.
    let calm = max(smoothstep(14.0, 23.0, p.y), 0.75 * smoothstep(50.0, 57.0, abs(p.x)));
    out.color *= mix(1.0, 0.22, calm);
    out.glow *= mix(1.0, 0.25, calm);
    out.height = mix(out.height, 0.45, 0.6 * calm);

    let dark = hex(0x120507);
    let gold = hex(0xF0C878);
    out = over(out, ink(dark), fill(r - 13.6));
    out = over(out, plated(gold, 0.95, 0.16), line(r - 13.6, 1.1));
    let tab = box(v - vec2f(0.0, 16.2), vec2f(8.0, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(gold, 0.95, 0.2), line(tab, 0.5));
    let halves = array(5.6, 5.4, 9.8, 6.6, 5.6, 5.4);
    for (var i = 0; i < 6; i++) {
        let x = select(-65.0, 65.0, i > 2);
        out = knob_well(out, p - vec2f(x, -42.5 + 29.0 * f32(i % 3)), 6.6, halves[i], dark, gold);
    }
    return out;
}
