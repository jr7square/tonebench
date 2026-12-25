// The last light behind the pass, and a road drawn by an open shutter.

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

const FAR: f32 = -10.0;

fn crest(x: f32, seed: f32) -> f32 {
    return 0.65 * ridged(vec2f(x * 0.024 + seed, seed), 5) + 0.35 * fbm(vec2f(x * 0.06 + seed, 5.0), 5);
}

// The middle of the road at `s`, from 0 at the pass to 1 at the viewer.
fn road(s: f32) -> f32 {
    let wide = 17.0 * pow(s, 0.35) * (1.0 - smoothstep(0.3, 0.78, s));
    return 7.0 * (1.0 - smoothstep(0.0, 0.5, s)) + wide * sin(15.0 * sqrt(s) - 0.6);
}

fn paint(p: vec2f) -> Ink {
    let low = smoothstep(-62.0, FAR, p.y);
    var out = ink(mix(mix(hex(0x041029), hex(0x1C5A86), smoothstep(0.0, 0.7, low)), hex(0xFF9A4A), smoothstep(0.55, 1.0, low)));
    let sun = exp(-distance(p * vec2f(0.6, 1.0), vec2f(5.0, -20.0)) / 12.0);
    out.color += hex(0xFFB25C) * 0.6 * sun;
    out.glow = hex(0xFFA04A) * 0.35 * sun;
    let c = floor(p / 5.0);
    let h = hash22(c + 3.0);
    let star = distance(p / 5.0, c + 0.1 + 0.8 * h) * 5.0;
    out.color += vec3f(0.7) * fill(star - 0.07 - 0.14 * h.x * h.x) * step(0.5, h.y) * smoothstep(-28.0, -48.0, p.y);
    // Long thin clouds that catch the light from below.
    let veil = smoothstep(0.52, 0.72, fbm(vec2f(p.x * 0.025 + 4.0, p.y * 0.16), 5)) * smoothstep(-58.0, -30.0, p.y);
    out.color = mix(out.color, hex(0xFF7A5A), 0.5 * veil);

    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let seed = 1.7 + 3.3 * n;
        let reach = 34.0 - 9.0 * n;
        let top = FAR + 1.0 + 4.0 * n - reach * crest(p.x, seed) * (0.75 + 0.35 * smoothstep(0.0, 40.0, abs(p.x - 6.0)));
        let below = p.y - top;
        let slope = (crest(p.x + 0.7, seed) - crest(p.x - 0.7, seed)) * reach / 1.4;
        // The lie of the mountain, without every notch in its crest.
        let broad = clamp((crest(p.x + 5.0, seed) - crest(p.x - 5.0, seed)) * reach / 10.0, -1.0, 1.0);
        let gully = ridged(vec2f(p.x * 0.1 - below * 0.1 * broad, below * 0.13 + seed), 5);
        let side = sign(5.0 - p.x);
        let lit = smoothstep(-0.2, 0.9, -broad * side + 1.4 * (gully - 0.45));
        var land = ink(mix(hex(0x3B6C86), hex(0x0C2438), 0.3 + 0.33 * n) * (0.55 + 0.6 * gully));
        land.color += hex(0xFF9C5A) * 0.4 * lit * exp(-below / 9.0) * (1.0 - 0.25 * n);
        land.color = mix(land.color, hex(0xD98A5E), 0.4 * smoothstep(6.0, 26.0, below) * (1.0 - 0.4 * n));
        land.height = 0.45 + 0.08 * n;
        out = over(out, land, fill(-below / sqrt(1.0 + min(slope * slope, 6.0))));
    }

    // Slopes on both sides of the road.
    let brow = FAR + 3.0 + 2.5 * (fbm(vec2f(p.x * 0.07, 8.0), 4) - 0.5) - 3.0 * smoothstep(10.0, 46.0, abs(p.x - 7.0));
    let into = p.y - brow;
    let s = clamp((p.y - brow) / (62.5 - brow), 0.0, 1.0);
    let grass = fbm(vec2f(p.x * 0.25, p.y * 0.25 / (0.25 + s)), 5);
    var slope = ink(mix(hex(0x1B4350), hex(0x061420), smoothstep(0.0, 0.7, s)) * (0.45 + grass));
    slope.height = 0.4 + 0.2 * grass;
    out = over(out, slope, fill(-into));
    // Hillsides one behind the other, with the evening on their backs.
    for (var i = 0; i < 6; i++) {
        let n = f32(i);
        let near = n / 5.0;
        let back = FAR + 5.0 + 34.0 * pow(near, 1.35) - mix(2.0, 9.0, near) * sin(p.x * mix(0.11, 0.05, near) + 2.1 * n + 0.6)
            + mix(1.0, 3.0, near) * (fbm(vec2f(p.x * 0.12, n * 4.0), 4) - 0.5);
        let under = p.y - back;
        let tuft = fbm(vec2f(p.x * 0.35, under * 0.35 + n * 7.0), 4);
        var side = ink(mix(hex(0x23606A), hex(0x0A1F2C), near) * (0.4 + 0.75 * tuft) * mix(1.0, 0.45, smoothstep(0.0, 14.0, under)));
        side.color += hex(0xFF9C5A) * mix(0.35, 0.1, near) * exp(-under / mix(0.9, 2.5, near));
        side.height = 0.42 + 0.2 * tuft;
        out = over(out, side, fill(-under));
    }
    let wide = 0.8 + 19.0 * pow(s, 1.15);
    let x = p.x - road(s);
    // How much of the slant shortens distances across the road.
    let lean = (road(min(s + 0.004, 1.0)) - road(max(s - 0.004, 0.0))) / (0.008 * (62.5 - brow));
    let across = 1.0 / sqrt(1.0 + lean * lean);
    let edge = (abs(x) - wide) * across;
    let on = fill(edge) * fill(-into);
    out.color *= mix(1.0, mix(0.5, 1.0, smoothstep(0.0, 1.0 + 4.0 * s, edge)), fill(-into));
    var tar = ink(mix(hex(0x20303E), hex(0x0B121B), s) * (0.8 + 0.4 * noise(p * 3.0)));
    tar.height = 0.35;
    out = over(out, tar, on);
    out = over(out, foil(hex(0xFFE7C4)), line(edge + 0.05 * wide, 0.05 + 0.5 * s) * fill(-into));

    // Light trails: tail lights on the way up, headlights on the way down.
    for (var i = 0; i < 14; i++) {
        let n = f32(i);
        let down = i >= 7;
        let lane = (n - select(0.0, 7.0, down)) / 6.0;
        let drift = 0.05 * sin(s * 9.0 + n * 1.9);
        let at = select(0.14 + 0.68 * lane, -0.14 - 0.68 * lane, down) + drift;
        let bright = 0.35 + 0.65 * hash1(n + 2.0);
        let d = abs(x - at * wide) * across;
        let thick = 0.05 + 0.42 * s * bright;
        let tint = select(mix(hex(0xFF3B1E), hex(0xFF8A2A), hash1(n + 9.0)), mix(hex(0xFFF3D8), hex(0xFFC777), hash1(n + 9.0)), down);
        let halo = exp(-d / (0.35 + 1.5 * s)) * bright * fill(-into);
        out.color += tint * 0.28 * halo;
        out.glow += tint * 0.17 * halo;
        var trail = ink(mix(tint, vec3f(1.0), 0.35));
        trail.glow = tint * (0.35 + 0.3 * bright);
        trail.height = 0.7;
        out = over(out, trail, fill(d - thick) * fill(-into));
    }

    let knobs = array(vec4f(-21.0, -26.5, 13.0, 7.5), vec4f(30.0, -24.5, 7.5, 6.5), vec4f(-32.0, 11.5, 7.5, 6.5),
        vec4f(32.0, 11.5, 7.5, 7.5));
    for (var i = 0; i < 4; i++) {
        out = well(out, p, knobs[i], hex(0x07131F), hex(0xFFDDB0));
    }
    return out;
}
