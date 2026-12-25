// A winter night so still that the lake mirrors all of it.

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

const SHORE: f32 = -7.0;

// Curtains of light. Each hangs from a winding foot and fades upwards.
fn aurora(p: vec2f) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let foot = -23.0 - 10.0 * n + (7.0 - n) * sin(p.x * (0.05 + 0.013 * n) + 1.1 + 2.3 * n)
            + 2.0 * sin(p.x * 0.13 + 4.0 * n);
        let up = foot - p.y;
        let lean = p.x + up * 0.16;
        let rays = 0.25 + 0.95 * noise(vec2f(lean * 0.55, n * 9.0)) * noise(vec2f(lean * 0.13, n * 5.0 + 3.0))
            + 0.35 * noise(vec2f(lean * 1.7, n * 3.0));
        let body = mix(0.55 * exp(min(up, 0.0) / 6.0), 1.0, smoothstep(-2.0, 4.0, up)) * exp(-max(up, 0.0) / (13.0 + 5.0 * n));
        let tint = mix(hex(0x4DFFB0), mix(hex(0x2FC6E0), hex(0x8E5CF0), smoothstep(12.0, 34.0, up)), smoothstep(2.0, 18.0, up));
        sum += tint * body * rays * (1.0 - 0.22 * n);
    }
    return sum;
}

fn crest(x: f32, seed: f32) -> f32 {
    return 0.62 * ridged(vec2f(x * 0.021 + seed, seed), 5) + 0.38 * fbm(vec2f(x * 0.05 + seed, 3.0), 5);
}

// Distance to a row of firs standing on `foot`.
fn firs(p: vec2f, foot: f32, step_x: f32, tall: f32, seed: f32) -> f32 {
    var d = p.y * 0.0 + 9.0;
    let c = floor(p.x / step_x);
    for (var i = -2; i <= 2; i++) {
        let k = c + f32(i);
        let h = hash22(vec2f(k, seed));
        let x = (k + 0.2 + 0.6 * h.x) * step_x;
        let height = tall * (0.45 + 0.55 * h.y);
        let t = (p.y - foot + height) / height;
        let tier = fract(t * 6.0);
        let wide = height * 0.2 * (0.25 * t + 0.75 * t * (0.55 + 0.45 * tier));
        d = min(d, max(max(abs(p.x - x) - wide, -t * height), p.y - foot));
    }
    return d;
}

fn above(p: vec2f) -> Ink {
    let low = smoothstep(-62.0, SHORE, p.y);
    var out = ink(mix(hex(0x050A20), hex(0x0E3A4E), low * low));
    let c = floor(p / 4.5);
    let h = hash22(c + 7.0);
    let star = distance(p / 4.5, c + 0.1 + 0.8 * h) * 4.5;
    let twinkle = fill(star - 0.07 - 0.2 * h.x * h.x * h.x) * step(0.45, h.y);
    out.color += vec3f(0.85) * twinkle;
    out.glow += vec3f(0.12) * twinkle;
    let light = aurora(p);
    out.color += light * 0.6;
    out.glow += light * 0.32;

    // Snow on the mountains, lit green from above.
    for (var i = 0; i < 2; i++) {
        let n = f32(i);
        let seed = 2.3 + 4.1 * n;
        let reach = 44.0 - 17.0 * n;
        let top = SHORE + 3.0 - reach * crest(p.x, seed);
        let below = p.y - top;
        let slope = (crest(p.x + 0.8, seed) - crest(p.x - 0.8, seed)) * reach / 1.6;
        // The lie of the mountain, without every notch in its crest.
        let broad = clamp((crest(p.x + 5.0, seed) - crest(p.x - 5.0, seed)) * reach / 10.0, -1.0, 1.0);
        let gully = ridged(vec2f(p.x * 0.1 - below * 0.1 * broad, below * 0.13 + seed), 5);
        let lit = smoothstep(-0.4, 0.5, 0.8 * broad + 1.3 * (gully - 0.45));
        let snow = smoothstep(0.28, 0.5, gully + 0.25 * exp(-below / 7.0));
        var land = ink(mix(hex(0x0C2233), mix(hex(0x2B5A78), hex(0xD8FFF2), lit), snow) * (0.95 - 0.35 * n));
        land.color = mix(land.color, hex(0x17505C), 0.75 * smoothstep(4.0, 24.0, below));
        land.height = 0.55;
        out = over(out, land, fill(-below / sqrt(1.0 + min(slope * slope, 6.0))));
    }
    // Mist over the shore, then the trees.
    let mist = exp(-abs(p.y - SHORE + 4.0) / 4.0) * (0.4 + 0.6 * fbm(p * vec2f(0.05, 0.2), 4));
    out.color = mix(out.color, hex(0x6FD3C0), 0.4 * mist);
    var far = ink(hex(0x0B2E38));
    out = over(out, far, fill(firs(p, SHORE, 2.3, 8.0, 5.0)));
    var near = ink(hex(0x03121A));
    near.height = 0.75;
    let sides = 9.0 + 15.0 * smoothstep(18.0, 62.0, abs(p.x + 6.0));
    out = over(out, near, fill(firs(p, SHORE + 0.4, 4.6, sides, 2.0)));
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out: Ink;
    if p.y < SHORE {
        out = above(p);
    } else {
        // The mirror, a little longer and darker than what it shows.
        let down = p.y - SHORE;
        let wave = (noise(vec2f(p.x * 0.05, p.y * 1.3)) - 0.5) * down * 0.05;
        out = above(vec2f(p.x + wave, SHORE - down * 0.92));
        let deep = smoothstep(0.0, 60.0, down);
        out.color = mix(out.color * 0.62, hex(0x04101C), 0.25 + 0.6 * deep);
        out.glow *= 0.6 * (1.0 - deep);
        out.height = 0.4;
        let glint = smoothstep(0.72, 0.8, noise(vec2f(p.x * 0.07, p.y * 2.2))) * exp(-down / 9.0);
        out.color += hex(0x9FF5DC) * 0.12 * glint;
    }
    // Silence: a flat line where the waves would be.
    var still = foil(hex(0xCFF7EA));
    still.glow = hex(0x7DFFD0) * 0.2;
    out = over(out, still, line(p.y - SHORE - 0.3, 0.45));

    let knobs = array(vec4f(-43.0, 12.5, 12.5, 13.0), vec4f(-9.0, 10.5, 7.0, 13.4), vec4f(14.0, 10.5, 7.0, 7.3),
        vec4f(34.0, 10.5, 7.0, 10.2), vec4f(54.0, 10.5, 7.0, 8.4));
    for (var i = 0; i < 5; i++) {
        out = well(out, p, knobs[i], hex(0x06141F), hex(0xBFEFE2));
    }
    return out;
}
