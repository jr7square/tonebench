// A striped balloon rises out of a valley full of morning mist, and others follow.

const HEART: vec2f = vec2f(0.0, -26.5);
const SPAN: f32 = 29.0;

struct Balloon { d: f32, u: f32, v: f32, bend: f32 }

// An envelope of radius one: round on top, drawn in to its mouth at y = 1.22.
fn envelope(q: vec2f) -> Balloon {
    var half: f32;
    if q.y < 0.18 {
        half = sqrt(max(1.0 - q.y * q.y, 0.0));
    } else {
        // The cone below leaves the circle without a kink.
        let t = (q.y - 0.18) / 1.04;
        half = mix(0.984 - 0.19 * t, 0.20, t * t * (1.7 - 0.7 * t));
    }
    let d = max((abs(q.x) - half) * mix(1.0, 0.86, step(0.18, q.y)), q.y - 1.22);
    let top = length(q) - 1.0;
    let u = clamp(q.x / max(half, 0.001), -1.0, 1.0);
    return Balloon(select(d, max(top, -9.0), q.y < 0.18), u, half, sqrt(1.0 - u * u));
}

fn gondola(under: Ink, p: vec2f, size: f32, haze: f32, mist: vec3f) -> Ink {
    var out = under;
    let q = p / size;
    let rope = abs(abs(q.x) - mix(0.115, 0.175, saturate((1.52 - q.y) / 0.32))) - 0.008;
    var cord = ink(mix(hex(0x5B3B2A), mist, haze));
    cord.height = 0.6;
    out = over(out, cord, fill(max(rope, max(1.2 - q.y, q.y - 1.54)) * size));
    let hull = box(q - vec2f(0.0, 1.645), vec2f(0.145 - 0.02 * (q.y - 1.6), 0.125), 0.035);
    let weave = sin(p.x * 5.4 + PI * floor(p.y * 1.25)) * 0.5 + 0.5;
    let course = abs(fract(p.y * 1.25) - 0.5) * 2.0;
    var cane = ink(mix(hex(0x7A4A28), hex(0xD79B58), weave * (1.0 - 0.6 * course)) * (1.1 - 2.2 * q.x));
    cane.color = mix(cane.color, mist, haze);
    cane.height = 0.7 + 0.25 * weave;
    cane.rough = 0.7;
    out = over(out, cane, fill(hull * size));
    let brim = box(q - vec2f(0.0, 1.53), vec2f(0.165, 0.022), 0.02);
    var hide = ink(mix(hex(0x6E2A2A) * (1.1 - 2.0 * q.x), mist, haze));
    hide.height = 1.0;
    return over(out, hide, fill(brim * size));
}

fn balloon(under: Ink, p: vec2f, size: f32, count: f32, a: vec3f, b: vec3f, c: vec3f, haze: f32) -> Ink {
    let mist = hex(0xCFE3EA);
    let q = p / size;
    let s = envelope(q);
    let d = s.d * size;
    var out = gondola(under, p, size, haze, mist);
    if d > 3.0 {
        return out;
    }
    // Gores run from the crown to the mouth and swell between their seams.
    let turn = asin(s.u) / PI * count;
    let gore = floor(turn + 0.5 * count + 0.5);
    let across = fract(turn + 0.5 * count + 0.5) - 0.5;
    let swell = 1.0 - 4.0 * across * across;
    var cloth = select(a, b, gore - 2.0 * floor(gore / 2.0) > 0.5);
    // A band of points around its waist, and the crown.
    let zig = 0.42 + 0.20 * abs(across) * 2.0;
    cloth = mix(cloth, c, fill((abs(q.y - zig) - 0.075) * size * 0.8));
    cloth = mix(cloth, c, fill((q.y + 0.80 - 0.07 * swell) * size * 0.8));
    // Sun from the upper left, sky from the right, and light through the cloth.
    let up = clamp(-q.y, -0.9, 0.97);
    let normal = normalize(vec3f(s.u * sqrt(1.0 - 0.8 * up * up), q.y * 0.9, s.bend * 0.9 + 0.05) + vec3f(0.55 * across, 0.0, 0.0));
    let sun = saturate(dot(normal, normalize(vec3f(-0.62, -0.55, 0.56))));
    var col = cloth * (0.30 + 0.92 * sun);
    col += cloth * hex(0x8FC6E8) * 0.28 * smoothstep(0.2, 1.0, s.u);
    col += cloth * hex(0xFFC27A) * 0.35 * exp(-length(q - vec2f(0.0, 1.05)) * 1.9);
    col *= mix(0.60, 1.0, smoothstep(0.0, 0.32, swell));
    let panel = abs(fract(q.y * 5.0 + 0.3 * s.bend) - 0.5);
    col *= 1.0 - 0.10 * smoothstep(0.44, 0.49, panel);
    col += vec3f(1.0, 0.95, 0.85) * 0.24 * pow(sun, 14.0);
    var i = ink(mix(col, mist, haze));
    i.glow = cloth * hex(0xFFB45A) * 0.55 * exp(-length(q - vec2f(0.0, 1.15)) * 2.2) * (1.0 - haze);
    i.rough = 0.42;
    i.height = 0.35 + 0.45 * s.bend + 0.20 * swell;
    out = over(out, i, fill(d));
    // The scoop around the mouth.
    var hem = ink(mix(c * (0.9 - 0.4 * s.u), mist, haze));
    hem.height = 0.8;
    return over(out, hem, fill(max(d, (1.14 - q.y) * size)));
}

fn cloud(p: vec2f, seed: f32) -> vec2f {
    let q = p * vec2f(0.05, 0.085) + seed;
    let warp = 0.7 * fbm(q * 1.7 + 3.0, 4);
    let here = fbm(q + warp, 6);
    return vec2f(here, here - fbm(q + warp + vec2f(-0.06, -0.13), 6));
}

fn paint(p: vec2f) -> Ink {
    let up = saturate((22.0 - p.y) / 84.0);
    var c = mix(hex(0xFFE2BE), hex(0xA9D6E4), smoothstep(0.0, 0.38, up));
    c = mix(c, hex(0x4E9CC8), smoothstep(0.30, 1.0, up));
    c += hex(0xFFE0A8) * 0.30 * exp(-distance(p, vec2f(-38.0, -8.0)) * 0.035);
    let k = cloud(p, 4.0);
    let heap = smoothstep(0.52, 0.68, k.x + 0.05 * sin(p.y * 0.08));
    c = mix(c, mix(hex(0xA9BFD6), hex(0xFFF8EC), saturate(0.55 + 6.0 * k.y)), heap * 0.9);
    var out = ink(min(c, vec3f(1.0)));
    out.height = 0.15 + 0.2 * heap;
    out.rough = 0.5;

    // Others, far away.
    out = balloon(out, p - vec2f(-29.5, 1.0), 5.2, 9.0, hex(0x2F7F9E), hex(0xF6E8CC), hex(0xE9A53A), 0.34);
    out = balloon(out, p - vec2f(30.0, 7.5), 4.0, 8.0, hex(0xE4A034), hex(0xC6503A), hex(0xFFF0D8), 0.42);
    out = balloon(out, p - vec2f(22.0, 16.5), 2.2, 7.0, hex(0x7A4E8E), hex(0xF6D9C0), hex(0xF0C060), 0.55);

    // Hills behind hills, each standing in mist.
    let tones = array(hex(0x9FBFCB), hex(0x7BA5A6), hex(0x55896F), hex(0x3E7048), hex(0x5B8A42));
    for (var n = 0; n < 5; n++) {
        let i = f32(n);
        let crest = 18.5 + 5.6 * i - 7.0 * fbm(vec2f(p.x * (0.040 - 0.003 * i) + 7.3 * i, i * 2.0), 4) - 2.0 * sin(p.x * 0.07 + 1.9 * i);
        let into = p.y - crest;
        let woods = cells(p * (0.75 - 0.08 * i) + 3.0 * i);
        let wooded = smoothstep(0.48, 0.56, fbm(vec2f(p.x * 0.06, into * 0.13) + 5.0 * i, 4));
        // Fields in strips that follow the ground.
        let strip = floor((into + 0.12 * p.x * sin(i * 2.0 + 1.0)) / (1.3 + 0.35 * i));
        let plot = noise(vec2f(p.x * 0.07 + 0.37 * strip, 5.0 * strip + i));
        var ground = tones[n] * (0.85 + 0.32 * plot);
        ground = mix(ground, hex(0xE4C869), 0.55 * smoothstep(0.55, 0.72, plot) * smoothstep(1.0, 3.0, i));
        ground = mix(ground, tones[n] * hex(0x9AB4A0) * (1.25 - 0.95 * woods.x), wooded * 0.85);
        ground += hex(0xFFE2A0) * 0.30 * exp(-max(into, 0.0) * 0.6) * smoothstep(40.0, -30.0, p.x);
        let fog = smoothstep(1.5, 8.5, into + 5.0 * (fbm(vec2f(p.x * 0.05 + i, p.y * 0.12), 4) - 0.5));
        ground = mix(ground, hex(0xFBEBD6), fog * (0.92 - 0.10 * i));
        var hill = ink(ground);
        hill.height = 0.25 + 0.08 * i + 0.12 * wooded * (1.0 - woods.x);
        hill.rough = 0.8;
        out = over(out, hill, fill(-into - 0.35 * wooded * (1.0 - woods.x)));
    }
    // A bank of mist in front, quiet under the name.
    let bank = p.y - 39.5 + 7.0 * (fbm(vec2f(p.x * 0.06, 2.0 + p.y * 0.02), 5) - 0.5);
    let curl = cloud(p * 1.3 + 40.0, 2.0);
    var fog = ink(mix(hex(0xE3D6D6), hex(0xFFF6E6), saturate(0.55 + 3.0 * curl.y)));
    fog.color = mix(fog.color, hex(0xFFF0DC), smoothstep(41.0, 46.0, p.y) * 0.6);
    fog.height = 0.3 + 0.2 * curl.x;
    fog.rough = 0.8;
    out = over(out, fog, smoothstep(-1.5, 4.5, bank) * 0.97);

    // The balloon itself.
    let b = p - HEART;
    out = balloon(out, b, SPAN, 15.0, hex(0xD8432F), hex(0xFFF0D6), hex(0xF2A62C), 0.0);

    // The knob's patch: sailcloth with stitches.
    let r = length(b);
    let label = box(b - vec2f(0.0, 15.3), vec2f(7.4, 2.7), 2.7);
    let patch_ = min(r - 13.6, label);
    out.color *= 1.0 - 0.35 * smoothstep(1.8, 0.0, patch_);
    var sail = ink(hex(0x7E1F2B) * (0.92 + 0.12 * noise(b * 4.0)));
    sail.height = 0.75;
    sail.rough = 0.6;
    out = over(out, sail, fill(patch_));
    let turn = atan2(b.x, -b.y);
    let stitch = step(0.35, fract(select(turn * 7.0, b.x * 0.75, label < r - 13.6)));
    out = over(out, ink(hex(0xFFE2AE)), line(patch_ + 0.7, 0.32) * stitch);
    let a = turn / (PI / 6.0);
    let dot_ = length(vec2f((a - round(a)) * PI / 6.0 * r, r - 11.75)) - 0.42;
    return over(out, ink(hex(0xFFE2AE)), fill(dot_) * step(abs(round(a)), 5.1));
}
