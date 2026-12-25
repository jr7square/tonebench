// A clipper before the wind at sunset. The low sun shines through her sails and
// lays a path over the water.

const SUN: vec2f = vec2f(-43.0, -14.5);
const HORIZON: f32 = -8.5;

fn brass() -> Ink {
    var i = ink(hex(0xEDBB66));
    i.foil = 1.0;
    i.rough = 0.22;
    i.height = 0.95;
    return i;
}

fn sky(p: vec2f) -> vec3f {
    let r = length((p - SUN) * vec2f(0.75, 1.0));
    var c = mix(hex(0xFFD98A), hex(0xF28A5A), smoothstep(3.0, 26.0, r));
    c = mix(c, hex(0xA8507A), smoothstep(20.0, 52.0, r));
    c = mix(c, hex(0x39305F), smoothstep(44.0, 92.0, r));
    let w = vec2f(p.x * 0.020 + p.y * 0.014, p.y * 0.105);
    let warp = 0.6 * fbm(w * 1.9 + 2.0, 4);
    let bulk = fbm(w + warp + 5.0, 7);
    let toward = normalize(SUN - p) * vec2f(0.03, 0.10);
    let edge = saturate(0.42 + 8.0 * (bulk - fbm(w + warp + 5.0 + toward, 7)));
    let cover = smoothstep(0.46, 0.66, bulk);
    let lit = mix(mix(hex(0x8E4668), hex(0x3E2F5C), smoothstep(25.0, 80.0, r)), mix(hex(0xFFE3A6), hex(0xF08C78), smoothstep(10.0, 80.0, r)), edge);
    c = mix(c, lit, cover * 0.85);
    c += hex(0xFFDF98) * 0.6 * exp(-r * 0.10);
    return mix(c, hex(0xFFF8DC), fill(length(p - SUN) - 4.6));
}

// Canvas with the light behind it. `u` runs across from -1 to 1, `t` down.
fn canvas(u: f32, t: f32, cloths: f32, seed: f32) -> Ink {
    let belly = sin(PI * clamp(t, 0.0, 1.0));
    let normal = normalize(vec3f(u * 0.95 + 0.15, (t - 0.45) * 1.1, 0.75));
    let light = saturate(dot(normal, normalize(vec3f(-0.80, 0.05, 0.60))));
    var c = mix(hex(0x8A4E66), hex(0xFFEBC6), smoothstep(0.05, 0.95, light));
    c = mix(c, hex(0xFFB877), 0.30 * belly * smoothstep(0.7, -0.6, u));
    let seam = abs(fract(u * cloths) - 0.5);
    c *= 1.0 - 0.17 * smoothstep(0.42, 0.49, seam);
    c *= 0.93 + 0.12 * fbm(vec2f(u * 5.0 + seed, t * 3.0), 4);
    // Folds gather at the corners below.
    let fold = sin((atan2(1.05 - t, abs(u) - 1.05)) * 26.0) * smoothstep(0.75, 0.0, length(vec2f(1.0 - abs(u), 1.0 - t)));
    c *= 1.0 + 0.12 * fold;
    let reef = abs(t - 0.30) - 0.012;
    c *= 1.0 - 0.22 * smoothstep(0.02, 0.0, reef) - 0.25 * smoothstep(0.05, 0.0, reef - 0.05) * step(0.72, fract(u * cloths * 2.0));
    var i = ink(c);
    i.glow = hex(0xFFA85A) * 0.05 * belly;
    i.rough = 0.75;
    i.height = 0.55 + 0.40 * belly * sqrt(max(1.0 - u * u, 0.0));
    return i;
}

fn shade_under(under: Ink, d: f32, amount: f32) -> Ink {
    var out = under;
    out.color *= 1.0 - amount * smoothstep(1.5, -0.5, d);
    return out;
}

// One square sail between two heights, its foot cut in an arch.
fn square(p: vec2f, x: f32, high: f32, low: f32, over_: f32, under_: f32) -> vec3f {
    let t = (p.y - high) / (low - high);
    let half = mix(over_, under_, t) - 0.55 * sin(PI * clamp(t, 0.0, 1.0));
    let u = (p.x - x - 0.8 * sin(PI * clamp(t, 0.0, 1.0))) / half;
    let foot = low - 1.35 * (1.0 - u * u);
    return vec3f(max((abs(u) - 1.0) * half, max(high - p.y, p.y - foot)), u, t);
}

fn edge_of(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let e = normalize(b - a);
    return dot(p - a, vec2f(e.y, -e.x));
}

// A sail between three corners, listed clockwise, with a hollow foot.
fn triangle(under: Ink, p: vec2f, a: vec2f, b: vec2f, c: vec2f, seed: f32) -> Ink {
    let d = max(edge_of(p, a, b) + 0.0, max(edge_of(p, b, c) + 0.7 * sin(PI * saturate(dot(p - b, c - b) / dot(c - b, c - b))), edge_of(p, c, a)));
    let t = saturate((p.y - a.y) / (max(b.y, c.y) - a.y));
    let u = saturate(-edge_of(p, a, b) / max(-edge_of(c, a, b), 0.1) * 1.0);
    var i = canvas(mix(0.75, -0.7, u), 0.15 + 0.6 * t, 3.0, seed);
    var out = shade_under(under, d, 0.25);
    return over(out, i, fill(d));
}

fn hull_top(x: f32) -> f32 {
    let t = (x + 2.0) / 38.0;
    return -2.6 - 3.4 * t * t - 0.8 * t;
}

fn water(p: vec2f) -> Ink {
    let depth = max(p.y - HORIZON, 0.0);
    let far = 12.0 * log(depth + 3.0);
    let q = vec2f(p.x * 0.072, far) + vec2f(0.0, 0.9 * sin(p.x * 0.09 + 0.12 * p.y));
    let swell = fbm(q, 6);
    let slope = swell - fbm(q + vec2f(0.06, 0.17), 6);
    var c = mix(hex(0xE98A5E), hex(0x7A3E66), smoothstep(0.0, 13.0, depth));
    c = mix(c, hex(0x241B40), smoothstep(9.0, 38.0, depth));
    c *= 0.55 + 0.9 * swell + 2.0 * slope;
    let path = exp(-pow((p.x - SUN.x - 0.12 * depth) / (4.0 + 0.42 * depth), 2.0)) * smoothstep(-0.02, 0.07, slope);
    c += hex(0xFFC070) * path * mix(1.0, 0.05, smoothstep(0.0, 36.0, depth));
    c += hex(0xFF9E78) * smoothstep(0.05, 0.13, slope) * 0.25 * exp(-depth * 0.03);
    var i = ink(max(c, vec3f(0.0)));
    i.glow = hex(0xFFB45E) * path * 0.22;
    i.rough = 0.28;
    i.height = 0.15 + 0.5 * swell;
    return i;
}

fn gull(p: vec2f, size: f32) -> f32 {
    let q = vec2f(abs(p.x), p.y) / size;
    let arc = abs(q.y + 0.34 * sin(q.x * 2.7) - 0.10 * q.x) - 0.10 * (1.0 - q.x);
    return max(arc, q.x - 1.0) * size;
}

fn vessel(under: Ink, p: vec2f) -> Ink {
    var out = under;
    let masts = array(vec3f(-23.0, -47.0, 8.4), vec3f(-1.5, -56.0, 10.4), vec3f(20.0, -50.5, 9.6));
    var spar = ink(hex(0x4A2A28));
    spar.height = 0.9;
    spar.rough = 0.4;
    // Standing rigging, behind everything.
    var rope = ink(hex(0x3A2136));
    rope.height = 0.4;
    for (var m = 0; m < 3; m++) {
        let mast = masts[m];
        let deck = hull_top(mast.x);
        let top = vec2f(mast.x, mast.y + 12.0);
        var lines = segment(p, vec2f(mast.x, mast.y + 1.0), vec2f(mast.x - 13.0, deck));
        if m < 2 {
            lines = min(lines, segment(p, vec2f(mast.x, mast.y + 6.0), vec2f(mast.x + 19.0, deck - 14.0)));
        }
        out = over(out, rope, fill(lines - 0.08) * 0.8);
    }
    let bow = vec2f(33.5, -7.2);
    let boom = vec2f(52.0, -13.5);
    out = over(out, rope, fill(segment(p, vec2f(20.0, -50.0), boom) - 0.08) * 0.8);

    // Head sails, from the farthest forward.
    out = triangle(out, p, vec2f(24.0, -40.0), vec2f(51.0, -13.8), vec2f(37.5, -13.0), 1.0);
    out = triangle(out, p, vec2f(22.5, -33.5), vec2f(45.5, -11.8), vec2f(31.5, -10.8), 2.0);
    // The spanker over the stern.
    out = triangle(out, p, vec2f(-24.0, -26.0), vec2f(-24.0, -8.0), vec2f(-43.0, -9.5), 4.0);
    out = over(out, spar, fill(min(segment(p, vec2f(-23.5, -7.4), vec2f(-43.5, -8.9)) - 0.35, segment(p, bow, boom) - 0.45)));

    // Three masts, each with five sails. Those behind first.
    for (var m = 0; m < 3; m++) {
        let mast = masts[m];
        let deck = hull_top(mast.x) + 1.0;
        let pole = max(abs(p.x - mast.x) - mix(0.25, 0.65, saturate((p.y - mast.y) / 40.0)), max(mast.y - 1.6 - p.y, p.y - deck));
        out = over(out, spar, fill(pole));
        let low = deck - 4.2;
        let tall = low - mast.y;
        let cuts = array(0.0, 0.15, 0.33, 0.535, 0.755, 1.0);
        for (var n = 0; n < 5; n++) {
            let high_t = cuts[n];
            let low_t = cuts[n + 1];
            let s = square(p, mast.x, mast.y + tall * high_t + 0.35, mast.y + tall * low_t - 0.25,
                mast.z * mix(0.40, 1.0, pow(high_t, 0.8)), mast.z * mix(0.40, 1.0, pow(low_t, 0.8)) + 0.3);
            let below = square(p - vec2f(0.8, 0.9), mast.x, mast.y + tall * high_t + 0.35, mast.y + tall * low_t - 0.25,
                mast.z * mix(0.40, 1.0, pow(high_t, 0.8)), mast.z * mix(0.40, 1.0, pow(low_t, 0.8)) + 0.3);
            out = shade_under(out, below.x, 0.35);
            out = over(out, canvas(s.y, s.z, 3.0 + 2.0 * low_t, f32(n + 5 * m)), fill(s.x));
            let yard = segment(p, vec2f(mast.x - mast.z * mix(0.44, 1.05, pow(high_t, 0.8)), mast.y + tall * high_t), vec2f(mast.x + mast.z * mix(0.44, 1.05, pow(high_t, 0.8)), mast.y + tall * high_t));
            out = over(out, spar, fill(yard - 0.32));
        }
        // A pennant.
        let flag = p - vec2f(mast.x, mast.y - 2.0);
        let flap = max(abs(flag.y - 0.35 * sin(flag.x * 1.3)) - 0.75 * (1.0 - flag.x / 6.0), max(-flag.x, flag.x - 6.0));
        out = over(out, ink(hex(0xD23B3A) * (0.8 + 0.3 * sin(flag.x * 1.3))), fill(flap));
    }

    // The hull: black, with a white strake and copper at the waterline.
    let top = hull_top(p.x);
    let line_ = 4.6 + 0.35 * sin(p.x * 0.35);
    let stem = 27.5 + 6.2 * pow(saturate((4.6 - p.y) / 11.0), 1.5);
    let stern = -34.5 - 5.0 * pow(saturate((3.2 - p.y) / 7.0), 0.6);
    let hull = max(max(top - p.y, p.y - line_), max(p.x - stem, stern - p.x));
    let across = (p.y - top) / (line_ - top);
    var timber = ink(mix(hex(0x54304A), hex(0x120E1E), smoothstep(0.0, 0.8, across)));
    timber.color += hex(0xFF9A5C) * 0.42 * smoothstep(-8.0, -38.0, p.x) * (1.0 - 0.6 * across);
    timber.color = mix(timber.color, hex(0xF6DCC0), fill(abs(p.y - top - 1.9) - 0.42) * 0.92);
    let port = max(abs(fract(p.x / 3.4) - 0.5) * 3.4 - 0.45, abs(p.y - top - 1.9) - 0.32);
    timber.color = mix(timber.color, hex(0x1B1224), fill(port) * step(abs(p.x + 3.0), 27.0));
    timber.color = mix(timber.color, hex(0xB8573A), smoothstep(0.80, 0.86, across));
    let plank = abs(fract((p.y - top) * 1.5) - 0.5);
    timber.color *= 1.0 - 0.18 * smoothstep(0.42, 0.49, plank);
    timber.height = 0.60 + 0.35 * sin(PI * saturate(across));
    timber.rough = 0.35;
    out = shade_under(out, box(p - vec2f(-3.0, 6.0), vec2f(33.0, 1.0), 1.0), 0.6);
    out = over(out, timber, fill(hull));
    out = over(out, brass(), fill(max(abs(p.y - top) - 0.32, max(p.x - stem - 0.2, stern - 0.4 - p.x))));
    // A gilded scroll at the bow and a lit cabin aft.
    out = over(out, brass(), fill(length((p - vec2f(33.8, -6.4)) * vec2f(0.7, 1.0)) - 0.9));
    let house = box(p - vec2f(-29.0, -6.4), vec2f(4.2, 1.4), 0.3);
    out = over(out, spar, fill(house));
    var pane = ink(hex(0xFFD27A));
    pane.glow = hex(0xFFB84E) * 0.7;
    out = over(out, pane, fill(max(abs(fract((p.x + 29.0) / 2.0) - 0.5) * 2.0 - 0.55, box(p - vec2f(-29.0, -6.4), vec2f(3.4, 0.6), 0.1))));

    // Foam at the bow, along the side and in the wake.
    let wash = p.y - line_;
    let lace = fbm(vec2f(p.x * 0.26 - 0.2 * p.y, p.y * 0.8) + 0.9 * fbm(p * 0.45, 3), 6);
    let bone = exp(-pow((p.x - 27.0) / 8.0, 2.0));
    let wake = smoothstep(-32.0, -40.0, p.x);
    let reach = smoothstep(-1.4 - 3.8 * bone, 0.4, wash) * smoothstep(3.4 + 3.5 * bone + 2.5 * wake, 0.4, wash) * smoothstep(38.0, 31.0, p.x);
    var foam = ink(mix(hex(0xA7688C), hex(0xFFEBD8), saturate(1.6 * lace)));
    foam.height = 0.85;
    foam.rough = 0.8;
    out = over(out, foam, smoothstep(0.62, 0.78, lace + 0.38 * reach) * step(0.02, reach));
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out = ink(sky(p));
    out.height = 0.12;
    out.rough = 0.5;
    out.glow = hex(0xFFCE7C) * 0.35 * exp(-length(p - SUN) * 0.10);
    // An island on the horizon.
    let isle = HORIZON - 6.5 * smoothstep(26.0, 50.0, p.x) * fbm(vec2f(p.x * 0.07, 3.0), 5) - 0.2;
    out = over(out, ink(mix(hex(0x6C3E66), hex(0xD07C70), smoothstep(isle, HORIZON, p.y))), fill(isle - p.y));
    out = over(out, water(p), fill(HORIZON - p.y));
    let flock = min(min(gull(p - vec2f(-46.0, -44.0), 3.2), gull(p - vec2f(-39.0, -48.5), 2.3)), gull(p - vec2f(-52.0, -50.5), 1.9));
    out = over(out, ink(hex(0x3C2348)), fill(flock));

    // The ship is drawn a little larger than she is shown.
    let ship = (p - vec2f(-1.0, -57.5)) / 0.925 + vec2f(-1.0, -57.5);
    out = vessel(out, ship);

    // Calmer and darker under the controls.
    let calm = smoothstep(10.0, 34.0, p.y);
    out.color *= 1.0 - 0.45 * calm;

    for (var k = -1; k < 2; k++) {
        let v = p - vec2f(38.0 * f32(k), 16.5);
        let r = length(v);
        let label = box(v - vec2f(0.0, 13.3), vec2f(8.4, 2.6), 0.9);
        let ring = r - 13.0;
        out = shade_under(out, min(length(v - vec2f(0.7, 1.2)) - 14.6, label), 0.55);
        var dark = ink(hex(0x21142A));
        dark.height = 0.35;
        out = over(out, dark, fill(ring));
        // Laid rope: strands that run around at a slant.
        let turn = atan2(v.x, -v.y);
        let twist = fract(turn / TAU * 34.0 + 0.33 * ring);
        let strand = sin(PI * twist);
        let bulge = sqrt(max(1.0 - pow(ring / 1.35, 2.0), 0.0));
        var hemp = ink(mix(hex(0x5A3520), hex(0xEBC48A), strand * bulge) * (0.85 + 0.25 * noise(v * 5.0)));
        hemp.height = 0.45 + 0.5 * strand * bulge;
        hemp.rough = 0.8;
        out = over(out, hemp, fill(abs(ring) - 1.35));
        out = over(out, dark, fill(label));
        out = over(out, brass(), line(label, 0.5));
        let a = turn / (PI / 6.0);
        let tick = max(abs(a - round(a)) * PI / 6.0 * r - 0.2, abs(r - 10.4) - 0.6);
        out = over(out, brass(), fill(tick) * step(abs(round(a)), 5.1));
    }
    return out;
}
