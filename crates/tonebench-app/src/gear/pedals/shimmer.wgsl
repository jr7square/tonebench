// A great star over quiet hills, whose light climbs as the notes do.

const STAR: vec2f = vec2f(0.0, -26.0);

fn ridge(x: f32, seed: f32, scale: f32) -> f32 {
    return (fbm(vec2f(x * scale + seed, seed), 5) - 0.5) * 2.0;
}

fn paint(p: vec2f) -> Ink {
    let v = p - STAR;
    let r = length(v);
    let a = atan2(v.x, -v.y);

    // Night, warm where the star lights it, with a band of far stars.
    let band = p.y + 34.0 - 0.42 * p.x;
    let dust = fbm(p * 0.045 + vec2f(1.6 * fbm(p * 0.03, 3), 5.0), 6);
    let milky = exp(-pow(band / 19.0, 2.0)) * smoothstep(0.32, 0.75, dust);
    var sky = mix(hex(0x070A2A), hex(0x2B2A78), smoothstep(-62.0, 6.0, p.y));
    sky = mix(sky, hex(0x8C5C9E), smoothstep(-20.0, 10.0, p.y) * 0.75);
    sky = mix(sky, hex(0xF0A878), smoothstep(-4.0, 13.0, p.y) * 0.65);
    sky += hex(0x7F8CFF) * milky * 0.42 + hex(0xFFB8D8) * milky * milky * 0.35;
    var out = ink(sky);
    out.glow = sky * 0.22;
    for (var i = 0; i < 3; i++) {
        let scale = array(2.6, 4.4, 8.5)[i];
        let q = p / scale + 11.0 * f32(i);
        let c = floor(q);
        let h = hash22(c);
        let d = distance(q, c + 0.2 + 0.6 * h) * scale;
        let size = 0.07 + 0.09 * f32(i) + 0.16 * h.x * h.x;
        let on = step(0.35 + 0.35 * step(milky, 0.12) * f32(i == 0), hash21(c + 5.0)) * smoothstep(10.0, -6.0, p.y);
        let star = (fill(d - size) + 0.25 * exp(-d * 3.2)) * on;
        out.color += mix(hex(0xFFE0B0), hex(0xCFE0FF), h.y) * star;
        out.glow += mix(hex(0xFFD090), hex(0xB8D0FF), h.y) * star * 0.5;
    }

    // Rays: eight long ones, the one that points down the longest, and fine ones.
    let fine = pow(fbm(vec2f(a * 9.0, 4.0), 3), 2.5);
    out.color += hex(0xFFDFA0) * fine * exp(-r / 17.0) * 1.7;
    out.glow += hex(0xFFC870) * fine * exp(-r / 17.0) * 1.5;
    for (var i = 0; i < 8; i++) {
        let o = f32(i) * PI / 4.0;
        let q = rot(-o) * v;
        let long = array(62.0, 23.0, 50.0, 23.0, 86.0, 23.0, 50.0, 23.0)[i];
        // Each ray is a blade with one side in the light.
        let along = clamp(-q.y / long, 0.0, 1.0);
        let half = (1.0 - along) * (1.0 - along) * select(3.4, 5.0, i % 2 == 0);
        let blade = max(abs(q.x) - half, q.y);
        let side = select(0.40, 1.0, q.x < 0.0);
        var gold = plated(mix(hex(0xFFCF70), hex(0xFFFBEA), side) * mix(0.55, 1.0, side), 0.9 - 0.12 * abs(q.x), 0.15);
        gold.foil = 0.6;
        gold.glow = mix(hex(0xFFAE3C), hex(0xFFF0C4), side) * (0.42 + 0.35 * (1.0 - along));
        out.glow += hex(0xFFC468) * exp(-max(blade, 0.0) / 1.6) * 0.32 * (1.0 - along) * step(q.y, 0.0);
        out = over(out, gold, fill(blade));
    }
    let halo = exp(-r / 13.0);
    out.color += hex(0xFFE8B8) * halo * 0.35;
    out.glow += hex(0xFFD080) * halo * 0.65;
    let ring = r - 30.0;
    out = over(out, plated(hex(0xFFE2A0), 0.8, 0.2), fill(abs(ring) - 0.28) * 0.9);
    out = over(out, plated(hex(0xFFE2A0), 0.8, 0.2), fill(abs(fract(a / TAU * 48.0) - 0.5) * TAU * r / 48.0 - 0.28) * fill(abs(ring - 2.0) - 1.0));

    // Hills, one behind the other, with mist between them.
    for (var i = 0; i < 5; i++) {
        let f = f32(i);
        let top = 3.5 + 7.5 * f + (6.2 - 0.7 * f) * ridge(p.x, 3.0 + 9.0 * f, 0.020 + 0.004 * f) + 0.0022 * p.x * p.x * (1.0 - 0.2 * f);
        let d = top - p.y;
        let below = clamp(-d / 13.0, 0.0, 1.0);
        var hill = ink(mix(mix(hex(0xC98AA0), hex(0x0B0E33), pow((f + 1.0) / 5.0, 0.62)), mix(hex(0xE8AFA8), hex(0x232A66), (f + 0.5) / 5.0), below * 0.6));
        hill.height = 0.35 + 0.13 * f;
        // The crest catches the star.
        let rim = exp(d / 0.7) * step(d, 0.0) * exp(-abs(p.x) / (26.0 + 10.0 * f));
        hill.color += hex(0xFFD898) * rim * 0.9;
        hill.glow = hex(0xFFC060) * rim * 0.55;
        // Fir trees along the nearer ones.
        out = over(out, hill, fill(d));
        if i > 1 && i < 4 {
            let w = 2.5 + 0.5 * f;
            let c = floor(p.x / w);
            let h = hash21(vec2f(c, f));
            let x = (fract(p.x / w) - 0.5) * w;
            let foot = 3.5 + 7.5 * f + (6.2 - 0.7 * f) * ridge((c + 0.5) * w, 3.0 + 9.0 * f, 0.020 + 0.004 * f) + 0.0022 * p.x * p.x * (1.0 - 0.2 * f);
            let tall = (2.5 + 3.5 * h) * step(0.35, h);
            let up = (foot + 0.8 - p.y) / max(tall, 0.1);
            let tree = max(abs(x) - (1.0 - up) * 0.95 * (0.65 + 0.35 * fract(up * 3.0)), max(up - 1.0, -up) * tall);
            out = over(out, ink(hex(0x0A0D30)), fill(tree) * step(0.1, tall));
        }
    }
    // A small village, with lamps in its windows.
    for (var i = 0; i < 7; i++) {
        let f = f32(i);
        let h = hash22(vec2f(f, 3.0));
        let q = p - vec2f(-9.0 + 3.0 * f, 14.2 + 1.8 * h.y);
        let house = min(box(q, vec2f(1.15, 1.2), 0.0), max(abs(q.x) + q.y + 1.0 - 1.15 + 0.3, -q.y - 2.6));
        out = over(out, ink(hex(0x0A0C2C)), fill(house));
        var lamp = ink(hex(0xFFD080));
        lamp.glow = hex(0xFFB040);
        out = over(out, lamp, fill(box(q - vec2f(0.0, 0.1), vec2f(0.33, 0.45), 0.0)));
        out.glow += hex(0xFF9A30) * 0.22 * exp(-length(q) / 1.8);
    }

    let calm = smoothstep(18.0, 30.0, p.y);
    out.color *= mix(1.0, 0.42, calm);
    out.glow *= mix(1.0, 0.3, calm);
    let dark = hex(0x0A0C2C);
    let gold = hex(0xFFDF9E);
    out = over(out, ink(dark), fill(r - 13.6));
    out = over(out, plated(gold, 0.95, 0.15), line(r - 13.6, 1.0));
    let tab = box(v - vec2f(0.0, 16.0), vec2f(8.8, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(gold, 0.95, 0.2), line(tab, 0.5));
    let knobs = array(vec3f(-57.0, 8.0, 9.8), vec3f(-36.0, 17.5, 6.6), vec3f(-12.5, 23.5, 7.8), vec3f(12.5, 23.5, 5.6), vec3f(36.0, 17.5, 6.8), vec3f(57.0, 8.0, 5.4));
    for (var i = 0; i < 6; i++) {
        out = knob_well(out, p - knobs[i].xy, 6.6, knobs[i].z, dark, gold);
    }
    return out;
}
