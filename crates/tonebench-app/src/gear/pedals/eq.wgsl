// Mountains one behind the other at first light. From left to right they get
// steeper and closer together, like waves of rising frequency.

// 0 at the low end, 1 at the high end.
fn pitch(x: f32) -> f32 {
    return clamp(x / (2.0 * HALF.x) + 0.5, 0.0, 1.0);
}

// Rose for the lows, gold in the middle, blue-green for the highs.
fn hue(x: f32) -> vec3f {
    let t = pitch(x);
    return mix(mix(hex(0xF0476F), hex(0xFFB24A), smoothstep(0.2, 0.5, t)), hex(0x35C9D0), smoothstep(0.52, 0.8, t));
}

// Height of a range above its foot, 0 to 1.
fn range(x: f32, seed: f32) -> f32 {
    let t = pitch(x);
    // The integral of a frequency that rises along the way.
    let phase = 1.1 * exp(2.1 * t) + seed;
    let swell = 0.5 - 0.5 * cos(TAU * phase);
    let k = floor(phase);
    let peak = 1.0 - abs(2.0 * fract(phase) - 1.0);
    let tall = 0.55 + 0.45 * hash1(k + seed);
    let rough = fbm(vec2f(phase * 5.0, seed), 5) - 0.5;
    return mix(swell, peak, smoothstep(0.1, 0.6, t)) * tall + rough * mix(0.08, 0.42, t);
}

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.2;
    out.height = 0.9;
    return out;
}

fn paint(p: vec2f) -> Ink {
    let tint = hue(p.x);
    // Night above, first light along the horizon.
    let dawn = smoothstep(-58.0, -4.0, p.y);
    var out = ink(mix(hex(0x0B0A22), hex(0x2B1F55), dawn) + tint * 0.55 * pow(dawn, 3.0));
    out.glow = tint * 0.22 * pow(dawn, 3.0);
    let c = floor(p / 5.5);
    let h = hash22(c + 21.0);
    let star = distance(p / 5.5, c + 0.1 + 0.8 * h) * 5.5;
    out.color += vec3f(0.8) * fill(star - 0.08 - 0.16 * h.x * h.x) * step(0.5, h.y) * smoothstep(-15.0, -40.0, p.y);

    // Aurora in columns, like a spectrum analyser.
    let column = floor(p.x / 2.4);
    let x = (column + 0.5) * 2.4;
    let top = -22.0 - 34.0 * smoothstep(0.25, 0.75, fbm(vec2f(x * 0.055, 2.0), 3)) * (0.7 + 0.5 * hash1(column));
    let bar = fill(abs(p.x - x) - 0.85) * smoothstep(top, top + 26.0, p.y) * smoothstep(top - 0.2, top, p.y);
    out.color += tint * 0.22 * bar;
    out.glow += tint * 0.24 * bar;
    out.color += tint * 0.8 * fill(max(abs(p.x - x) - 0.85, abs(p.y - top) - 0.25));
    out.glow += tint * 0.4 * fill(max(abs(p.x - x) - 0.85, abs(p.y - top) - 0.25));

    // Quiet behind the names of the bands.
    let band = min(abs(p.x), abs(abs(p.x) - 42.0));
    let quiet = smoothstep(0.0, 4.0, box(vec2f(band, p.y + 54.5), vec2f(5.5, 2.0), 1.0));
    out.color = mix(hex(0x0F0D29), out.color, quiet);
    out.glow *= quiet;

    // The sun comes up where the middle meets the highs.
    let sun = distance(p, vec2f(26.0, -17.0));
    let halo = exp(-max(sun - 8.0, 0.0) / 7.0);
    out.color += hex(0xFFD9A0) * halo * 0.35;
    out.glow += hex(0xFFC27A) * halo * 0.22;
    var disk = ink(hex(0xFFF0CC));
    disk.glow = hex(0xFFDFA8) * 0.32;
    out = over(out, disk, fill(sun - 8.0));

    // Mountains, the nearest last.
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let close = n / 3.0;
        let foot = 4.0 + 13.0 * n + n * n;
        let reach = 32.0 - 2.0 * n;
        let seed = n * 3.37 + 0.31;
        let crest = foot - reach * range(p.x, seed);
        let slope = (range(p.x + 0.1, seed) - range(p.x - 0.1, seed)) * reach / 0.2;
        let face = (range(p.x + 1.5, seed) - range(p.x - 1.5, seed)) * reach / 3.0;
        // Distance to the crest, not just the height below it.
        let d = (p.y - crest) / sqrt(1.0 + min(slope * slope, 9.0));
        let below = p.y - crest;
        let far = mix(hex(0x4A3A78), tint, 0.42);
        let rock = mix(far, hex(0x0D0A20), pow(close, 0.55));
        // Gullies that run down from the crest.
        let gully = ridged(vec2f(p.x * 0.16 + below * 0.07 * clamp(2.0 * face, -1.0, 1.0), below * 0.05 + seed), 5);
        let sunny = smoothstep(-0.5, 0.5, face + 0.5 * (gully - 0.5));
        var land = ink(rock * (0.5 + 0.7 * gully) * mix(0.5, 1.25, sunny));
        land.color += mix(tint, hex(0xFFE3C0), 0.4) * 0.22 * sunny * (0.4 + gully) * exp(-below / 8.0) * (1.0 - 0.6 * close);
        // Mist gathers in the valleys.
        let mist = smoothstep(6.0, 28.0, below + 7.0 * fbm(vec2f(p.x * 0.04 + seed, p.y * 0.12), 4)) * pow(1.0 - close, 1.6);
        land.color = mix(land.color, mix(tint, hex(0xFFE3D0), 0.35) * 0.55, mist * 0.75);
        land.glow = tint * 0.16 * mist;
        land.height = 0.35 + 0.08 * n + 0.12 * gully;
        out = over(out, land, fill(-d));
        var rim = foil(mix(tint, hex(0xFFE9CF), 0.45));
        rim.glow = tint * 0.25 * (1.0 - close);
        out = over(out, rim, line(d - 0.2, 0.42));
    }

    // A dark hillside in front, where the name is.
    let hill = 37.5 - 4.5 * sin(p.x * 0.028 + 0.9) + 1.6 * (fbm(vec2f(p.x * 0.09, 1.0), 4) - 0.5);
    let into = p.y - hill;
    out.color *= mix(0.35, 1.0, smoothstep(0.0, -7.0, into));
    out.glow *= smoothstep(0.0, -7.0, into);
    var ground = ink(mix(hex(0x0C0A1C), tint, 0.10 * exp(-into / 5.0)));
    ground.color *= 0.75 + 0.5 * fbm(p * vec2f(0.05, 0.25), 4);
    ground.height = 0.85;
    out = over(out, ground, fill(-into));
    out = over(out, foil(mix(tint, hex(0xFFE9CF), 0.45)), line(into, 0.5));

    // Lines that tie the knobs of a band together.
    let gold = foil(hex(0xFFE0B8));
    var ties = min(segment(p, vec2f(-42.0, -38.0), vec2f(-42.0, -10.5)), segment(p, vec2f(42.0, -38.0), vec2f(42.0, -10.5)));
    ties = min(ties, segment(p, vec2f(0.0, -38.0), vec2f(0.0, -10.5)));
    ties = min(ties, segment(p, vec2f(-11.0, -10.5), vec2f(11.0, -10.5)));
    out = over(out, ink(hex(0x0A0818)), fill(ties - 0.8));
    out = over(out, gold, fill(ties - 0.3));

    let knobs = array(vec4f(-69.0, -10.5, 6.5, 11.0), vec4f(-42.0, -38.0, 9.0, 7.5), vec4f(-42.0, -10.5, 6.5, 7.5),
        vec4f(0.0, -38.0, 9.0, 7.5), vec4f(-11.0, -10.5, 6.5, 7.5), vec4f(11.0, -10.5, 6.5, 4.0),
        vec4f(42.0, -38.0, 9.0, 7.5), vec4f(42.0, -10.5, 6.5, 7.5), vec4f(69.0, -10.5, 6.5, 11.0));
    for (var i = 0; i < 9; i++) {
        let k = knobs[i];
        let w = p - k.xy;
        let r = length(w);
        let plate = min(r - k.z - 2.5, box(w - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.3), 2.3));
        var well = ink(hex(0x0B0919));
        well.height = 0.3;
        out = over(out, well, fill(plate));
        var ring = foil(mix(hue(k.x), hex(0xFFE9CF), 0.4));
        out = over(out, ring, line(plate, 0.42));
        let a = atan2(w.x, -w.y) / (PI / 6.0);
        let near = round(a);
        let off = abs(a - near) * (PI / 6.0) * r;
        out = over(out, ring, fill(max(off - 0.18, abs(r - k.z - 1.35) - 0.55)) * step(abs(near), 5.1));
    }
    return out;
}
