// A dandelion clock with the sun behind it. The wind takes the first seeds.

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.9;
    return out;
}

// A sunken plate for a knob of radius `k.z` and its label, `k.w` to each side.
fn well(under: Ink, p: vec2f, k: vec4f, ground: vec3f, metal: vec3f) -> Ink {
    let w = p - k.xy;
    let r = length(w);
    let plate = min(r - k.z - 2.5, box(w - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.3), 2.3));
    var out = under;
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, plate));
    out.glow *= smoothstep(0.0, 3.0, plate);
    var base = ink(ground);
    base.height = 0.3;
    out = over(out, base, fill(plate));
    out = over(out, foil(metal), line(plate, 0.42));
    let a = atan2(w.x, -w.y) / (PI / 6.0);
    let off = abs(a - round(a)) * (PI / 6.0) * r;
    return over(out, foil(metal), fill(max(off - 0.18, abs(r - k.z - 1.35) - 0.55)) * step(abs(round(a)), 5.1));
}

const HEAD: vec2f = vec2f(-20.0, -18.5);

// The umbrella of a seed: hairs that fan out from `q` = 0 along +x.
fn tuft(q: vec2f, size: f32, spread: f32, hairs: f32) -> f32 {
    let r = length(q);
    if r > size * 1.1 {
        return 0.0;
    }
    let a = atan2(q.y, q.x) / spread;
    let k = clamp(round(a * hairs), -hairs, hairs);
    let long = size * (0.82 + 0.18 * hash1(k + 3.0));
    let off = abs(a - k / hairs) * spread * r;
    let hair = fill(max(off - 0.07, r - long)) * (0.5 + 0.5 * r / size);
    let tip = fill(length(vec2f(off, r - long)) - 0.14);
    return max(hair, tip);
}

// A seed in flight at `at`, its umbrella towards `angle`.
fn seed(p: vec2f, at: vec2f, angle: f32, size: f32) -> f32 {
    let q = (p - at) * rot(angle);
    let stalk = fill(max(abs(q.y + 0.012 * q.x * q.x) - 0.09, abs(q.x + 0.6 * size) - 0.6 * size));
    let body = fill(box(q + vec2f(1.35 * size, 0.0), vec2f(0.2 * size, 0.055 * size), 0.05 * size));
    return max(max(stalk, body), tuft(q, size, 1.25, 8.0));
}

fn paint(p: vec2f) -> Ink {
    // Evening: deep green above, gold towards the meadow.
    let low = smoothstep(-62.0, 34.0, p.y);
    var out = ink(mix(mix(hex(0x06262E), hex(0x1F6A66), smoothstep(0.0, 0.62, low)), hex(0xF2A03E), smoothstep(0.52, 0.98, low)));
    let w = p - HEAD;
    let r = length(w);
    let sun = exp(-max(r - 14.0, 0.0) / 9.0);
    out.color = mix(out.color, hex(0xFFB84A), 0.8 * sun);
    out.glow = hex(0xFFAA3A) * 0.42 * sun;
    out.height = 0.4;

    // Lights out of focus.
    for (var i = 0; i < 13; i++) {
        let h = hash22(vec2f(f32(i), 4.0));
        let at = vec2f(mix(-60.0, 60.0, h.x), mix(-58.0, 30.0, h.y));
        let size = 2.0 + 5.0 * hash1(f32(i) + 0.5);
        let d = distance(p, at) - size;
        let disk = smoothstep(0.5, -0.5, d) * (0.5 + 0.5 * smoothstep(-size, 0.0, d));
        out.color += hex(0xFFD68A) * 0.075 * disk;
        out.glow += hex(0xFFC46A) * 0.05 * disk;
    }

    // Hills in the haze, then the dark meadow.
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let crest = 17.0 + 7.0 * n + (4.0 - n) * sin(p.x * (0.035 + 0.012 * n) + 1.0 + 2.2 * n);
        let into = p.y - crest;
        var hill = ink(mix(hex(0xC58F4A), hex(0x1C4A3E), 0.4 + 0.28 * n) * (0.8 + 0.4 * fbm(p * vec2f(0.08, 0.3), 3)));
        hill.color += hex(0xFFD98A) * 0.35 * exp(-into / 1.8);
        hill.height = 0.42 + 0.05 * n;
        out = over(out, hill, fill(-into));
    }
    // The stalk leans with the wind.
    let bend = HEAD.x + 5.0 * pow(max((p.y - HEAD.y) / 80.0, 0.0), 1.5);
    let stalk = abs(p.x - bend);
    var green = ink(mix(hex(0x9DB86A), hex(0x284A2C), smoothstep(-1.0, 1.0, p.x - bend)));
    green.height = 0.75;
    out = over(out, green, fill(max(stalk - 1.05, HEAD.y - p.y)));
    // Blades of grass, dark against the light.
    for (var layer = 0; layer < 2; layer++) {
        let n = f32(layer);
        let wide = 2.6 - 0.8 * n;
        let c = floor(p.x / wide);
        for (var i = -3; i <= 3; i++) {
            let k = c + f32(i);
            let h = hash22(vec2f(k, 20.0 + n));
            let tall = (12.0 + 12.0 * h.x * h.x) * (1.0 - 0.2 * n);
            let up = (45.0 - p.y) / tall;
            let x = (k + h.y) * wide + (h.x - 0.35) * 9.0 * up * up;
            var blade = ink(mix(hex(0x123B33), hex(0x072322), n) + hex(0xE0A24E) * 0.05 * clamp(up, 0.0, 1.0));
            blade.height = 0.5;
            out = over(out, blade, fill(max(abs(p.x - x) - 0.75 * (1.0 - up), -up * tall)) * step(up, 1.0));
        }
    }
    var ground = ink(hex(0x072322));
    ground.height = 0.8;
    out = over(out, ground, smoothstep(33.5, 39.0, p.y));

    // The clock: seeds in rings, the farthest first.
    var silver = ink(hex(0xFFF6DF));
    silver.glow = hex(0xFFE6B8) * 0.36;
    silver.height = 0.85;
    let a = atan2(w.y, w.x);
    // The wind has already opened a gap at the upper right.
    let gap = smoothstep(0.42, 0.2, abs(a + 0.5));
    for (var i = 0; i < 4; i++) {
        let n = f32(i);
        let count = 34.0 - 5.0 * n;
        let k0 = round((a / TAU) * count - 0.5 * n);
        var mark = 0.0;
        for (var j = -2; j <= 2; j++) {
            let k = k0 + f32(j);
            let h = hash22(vec2f(k - count * floor(k / count), n + 50.0));
            let turn = (k + 0.5 * n + 0.5 * (h.x - 0.5)) * TAU / count;
            let q = w * rot(turn);
            let tip = 33.0 - 4.2 * n + 1.8 * (h.y - 0.5);
            let stem = fill(max(abs(q.y) - 0.08, abs(q.x - 0.5 * tip) - 0.5 * tip)) * 0.75;
            mark = max(mark, max(stem, tuft(q - vec2f(tip, 0.0), 6.6, 1.2, 7.0)));
        }
        out = over(out, silver, mark * (0.95 - 0.13 * n) * (1.0 - gap));
    }

    // Seeds on their way.
    let flying = array(vec4f(19.0, -35.0, -0.5, 6.0), vec4f(27.0, -51.0, -0.9, 5.0), vec4f(29.0, -15.0, -0.1, 5.4),
        vec4f(8.0, -54.0, -1.2, 4.2), vec4f(24.0, 3.0, -0.4, 4.4), vec4f(34.0, -34.0, -0.6, 3.4));
    for (var i = 0; i < 6; i++) {
        let f = flying[i];
        out = over(out, silver, seed(p, f.xy, f.z, f.w));
    }

    let knobs = array(vec4f(HEAD, 16.0, 6.5), vec4f(45.0, -48.5, 7.5, 6.5), vec4f(50.0, -23.8, 7.5, 7.2),
        vec4f(50.0, 0.9, 7.5, 7.2), vec4f(45.0, 25.6, 7.5, 7.7));
    for (var i = 0; i < 5; i++) {
        out = well(out, p, knobs[i], hex(0x0A2B2B), hex(0xFFE0A0));
    }
    return out;
}
