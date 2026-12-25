// A garden pond from above on a clear morning: koi under the surface, a lotus,
// lily pads and stepping stones.

const BLOOM: vec2f = vec2f(0.0, -23.5);

// Light that the ripples gather on the floor of the pond.
fn caustic(p: vec2f) -> f32 {
    let bend = vec2f(fbm(p * 0.09, 3), fbm(p * 0.09 + 31.0, 3)) * 9.0;
    let c = cells((p + bend) * 0.17);
    let web = 1.0 - smoothstep(0.0, 0.20, c.y - c.x);
    return web * web * (0.4 + 0.6 * fbm(p * 0.12 + 5.0, 2));
}

fn pond(p: vec2f) -> Ink {
    // Deep in the middle, shallow and green towards the upper left.
    let depth = clamp(0.62 + 0.0055 * p.y + 0.005 * p.x + 0.5 * (fbm(p * 0.035 + 3.0, 3) - 0.5), 0.0, 1.0);
    var color = mix(hex(0x3E9A86), hex(0x0B3D4A), depth);
    // Pebbles.
    let q = p * 0.42;
    let c = cells(q);
    let pebble = smoothstep(0.02, 0.35, c.y - c.x);
    let tone = 0.72 + 0.5 * noise(q * 0.8 + 9.0);
    color *= mix(1.0, mix(0.72, 1.12, pebble) * tone, 0.75 * (1.0 - 0.55 * depth));
    color += hex(0xA9F0D0) * caustic(p) * mix(0.42, 0.10, depth);
    var out = ink(color);
    out.rough = 0.05;
    out.height = 0.16;
    return out;
}

// A fish `size` long that swims along +x from the origin and bends its tail.
// `kind` picks the pattern.
fn koi(under: Ink, at: vec2f, size: f32, bend: f32, kind: f32) -> Ink {
    if length(at) > size * 0.85 {
        return under;
    }
    let p = at / size;
    // 0 at the nose, 1 at the root of the tail.
    let s = clamp(0.44 - p.x, 0.0, 1.0);
    let sway = bend * s * s + 0.05 * bend * sin(s * 5.0);
    let v = p.y - sway;
    let half = 0.118 * pow(max(sin(PI * pow(clamp(s / 0.86, 0.0, 1.0), 0.70)), 0.0), 0.92) + 0.016 * step(0.02, s);
    let body = max(abs(v) - half, p.x - 0.44) * 0.9;
    // Tail and fins are thin and let the water through.
    let t = clamp((s - 0.74) / 0.26, 0.0, 1.0);
    let fork = 0.012 + 0.155 * pow(t, 0.85) - 0.02 * sin(t * PI);
    let notch = 0.90 + 0.10 * smoothstep(0.0, 0.12, abs(v));
    let tail = max(max(abs(v) - fork, 0.74 - s), s - notch + 0.02 * sin(v * 60.0));
    let w = vec2f(p.x - 0.19, abs(v) - 0.075);
    let f = rot(-2.25) * w;
    let fin = max(length((f - vec2f(0.09, 0.0)) * vec2f(1.0, 1.75)) - 0.105, -w.y - 0.01);
    let g = rot(-2.45) * vec2f(p.x + 0.12, abs(v) - 0.055);
    let small = max(length((g - vec2f(0.05, 0.0)) * vec2f(1.0, 2.0)) - 0.058, 0.0 - abs(v) + 0.05);
    let soft = min(tail, min(fin, small));

    var out = under;
    let white = hex(0xFFF8EA);
    let red = hex(0xF04A1C);
    let gold = hex(0xFFB02E);
    var wing = ink(mix(white, gold, 0.75 * step(1.5, kind)));
    let ray = 0.75 + 0.25 * sin(atan2(w.y, w.x) * 46.0) * step(s, 0.7) + 0.13 * sin(v * 160.0) * step(0.7, s);
    wing.color *= ray;
    wing.height = 0.22;
    wing.rough = 0.1;
    out = over(out, wing, fill(soft * size) * mix(0.85, 0.62, t));

    // Colour lies in large patches along the back.
    let patch_noise = fbm(vec2f(s * 4.6 + kind * 7.3, v * 7.0 + kind), 3);
    var skin = mix(white, red, smoothstep(0.47, 0.53, patch_noise));
    if kind > 1.5 {
        skin = mix(gold, hex(0xFF7A1A), smoothstep(0.35, 0.7, patch_noise));
    } else if kind > 0.5 {
        let ink_spots = fbm(vec2f(s * 9.0 + 3.0, v * 11.0 + 8.0), 3);
        skin = mix(skin, hex(0x15171F), smoothstep(0.58, 0.62, ink_spots));
    }
    // Scales, a round back and a bright ridge.
    let u = clamp(v / max(half, 0.01), -1.0, 1.0);
    let k = vec2f(s * 34.0, v * 44.0);
    let row = floor(k.x);
    let scale = length(vec2f(fract(k.x) - 0.2, fract(k.y + 0.5 * (row - 2.0 * floor(row * 0.5))) - 0.5));
    skin *= 1.0 - 0.20 * smoothstep(0.42, 0.62, scale) * smoothstep(0.16, 0.26, s) * step(kind, 9.0);
    // The light comes from the upper left of the face, so both sides are close.
    skin *= mix(0.45, 1.06, sqrt(max(1.0 - u * u, 0.0)));
    skin = mix(skin, vec3f(1.0), 0.35 * smoothstep(0.24, 0.0, abs(u + 0.25)) * smoothstep(0.05, 0.2, s) * smoothstep(0.8, 0.5, s));
    var flesh = ink(skin);
    flesh.height = 0.24 + 0.14 * sqrt(max(1.0 - u * u, 0.0));
    flesh.rough = 0.12;
    out = over(out, flesh, fill(body * size));
    // Back fin, gill cover and eyes.
    let ridge = max(abs(v + 0.012 * sin(s * 30.0)) - 0.012, max(0.30 - s, s - 0.62));
    out = over(out, ink(skin * 0.72), 0.8 * fill(ridge * size));
    let gill = abs(length(vec2f((s - 0.05) * 1.1, v)) - 0.115) - 0.004;
    out = over(out, ink(skin * 0.6), 0.55 * fill(gill * size) * fill((abs(v) - 0.085) * size) * step(0.05, s));
    let pupil = length(vec2f(s - 0.072, abs(v) - 0.052)) - 0.0125;
    out = over(out, ink(hex(0x101418)), fill(pupil * size));
    return out;
}

fn shadow_of_koi(at: vec2f, size: f32, bend: f32) -> f32 {
    let p = at / size;
    let s = clamp(0.44 - p.x, 0.0, 1.0);
    let v = p.y - bend * s * s;
    return smoothstep(0.16, 0.02, abs(v)) * smoothstep(0.56, 0.40, abs(p.x));
}

struct Fish {
    at: vec2f,
    turn: f32,
    size: f32,
    bend: f32,
    kind: f32,
}

fn school(under: Ink, p: vec2f) -> Ink {
    var fish = array(
        Fish(vec2f(-33.5, -16.0), -1.36, 38.0, -0.20, 0.0),
        Fish(vec2f(34.0, -25.0), 1.75, 35.0, -0.22, 1.0),
        Fish(vec2f(-26.5, 4.5), 0.32, 26.0, 0.18, 2.0),
        Fish(vec2f(32.5, 4.5), 2.75, 23.0, 0.20, 3.0),
        Fish(vec2f(3.0, 53.5), 2.95, 21.0, -0.16, 0.6),
        Fish(vec2f(-14.0, -56.0), 0.12, 24.0, 0.12, 1.0),
    );
    var out = under;
    for (var i = 0; i < 6; i++) {
        let f = fish[i];
        let away = rot(-f.turn) * (p - f.at - vec2f(3.0, 4.5));
        out.color *= 1.0 - 0.45 * shadow_of_koi(away, f.size, f.bend);
    }
    for (var i = 0; i < 6; i++) {
        let f = fish[i];
        out = koi(out, rot(-f.turn) * (p - f.at), f.size, f.bend, f.kind);
    }
    return out;
}

// A leaf that floats, with its slit towards `turn`.
fn pad(under: Ink, p: vec2f, c: vec2f, r: f32, turn: f32, tone: f32) -> Ink {
    let w = rot(-turn) * (p - c);
    let l = length(w);
    if l > r * 1.6 {
        return under;
    }
    let a = atan2(w.y, w.x);
    let edge = l - r * (1.0 + 0.025 * sin(a * 7.0 + tone * 9.0));
    let slit = 0.6 * (abs(a) - 0.16) * l;
    let shape = max(edge, -slit);
    var out = under;
    out.color *= mix(0.45, 1.0, smoothstep(-0.8, 2.6, length(p - c - vec2f(1.4, 2.0)) - r));
    let vein_at = abs(fract(a / TAU * 13.0 + 0.5) - 0.5) / 13.0 * TAU * l;
    let vein = smoothstep(0.34, 0.08, vein_at) * smoothstep(r, 0.3 * r, l);
    let lit = 0.5 + 0.5 * dot(normalize(p - c + 0.001), vec2f(-0.6, -0.8)) * l / r;
    var color = mix(hex(0x1F6B43), hex(0x86BE55), clamp(0.25 + 0.6 * lit * tone + 0.35 * (fbm(p * 0.5, 3) - 0.5), 0.0, 1.0));
    color = mix(color, hex(0xC9E08A), 0.55 * vein);
    color = mix(color, hex(0x9C5A3C), 0.55 * smoothstep(-0.7, -0.05, edge));
    var leaf = ink(color);
    leaf.height = 0.5 + 0.12 * smoothstep(-1.2, 0.0, edge) - 0.08 * vein;
    leaf.rough = 0.3;
    out = over(out, leaf, fill(shape));
    // A drop of water.
    let drop = length(w - vec2f(-0.35, 0.3) * r) - 0.075 * r;
    out.color = mix(out.color, hex(0xF2FFF6), 0.6 * fill(drop + 0.035 * r) + 0.18 * fill(drop));
    return out;
}

// One petal that points along +x, `reach` long.
fn petal(under: Ink, w: vec2f, root: f32, reach: f32, wide: f32, pink: f32) -> Ink {
    let s = (w.x - root) / (reach - root);
    if s < -0.1 || s > 1.1 {
        return under;
    }
    let t = clamp(s, 0.0, 1.0);
    let half = wide * pow(max(sin(PI * pow(t * 0.94 + 0.06, 1.25)), 0.0), 0.62) * (1.0 - 0.18 * t);
    let d = max(abs(w.y) - half, max(root - w.x, w.x - reach));
    var out = under;
    out.color *= 1.0 - 0.42 * smoothstep(1.5, -0.2, d);
    let u = w.y / max(half, 0.05);
    let vein = 0.5 + 0.5 * cos(u * 13.0);
    var color = mix(hex(0xFFF3EA), hex(0xF27BA5), pink * smoothstep(0.30, 1.0, t + 0.12 * u * u));
    color = mix(color, hex(0xFFE9B4), 0.6 * smoothstep(0.35, 0.0, t));
    color = mix(color, hex(0xE05E92), pink * 0.18 * vein * smoothstep(0.2, 0.8, t));
    // Hollow, with raised edges that catch the light.
    color *= mix(0.86, 1.0, u * u);
    color = mix(color, vec3f(1.0), 0.5 * smoothstep(0.72, 0.98, abs(u)));
    var leaf = ink(color);
    leaf.height = 0.62 + 0.22 * u * u - 0.10 * t;
    leaf.rough = 0.38;
    return over(out, leaf, fill(d));
}

fn lotus(under: Ink, p: vec2f) -> Ink {
    let w = p - BLOOM;
    let l = length(w);
    if l > 29.0 {
        return under;
    }
    var out = under;
    out.color *= mix(0.5, 1.0, smoothstep(17.0, 27.0, length(w - vec2f(1.5, 2.5))));
    // Three rings of petals, the outer ones first.
    let rings = array(vec4f(25.0, 5.4, 11.0, 0.5), vec4f(22.6, 5.3, 10.0, 0.0), vec4f(18.6, 4.4, 9.0, 0.5));
    for (var ring = 0; ring < 3; ring++) {
        let c = rings[ring];
        let n = c.z;
        let a = (atan2(w.x, w.y) / TAU) * n + c.w;
        let k = floor(a);
        // The neighbours overlap, always the same one on top.
        for (var j = -1; j <= 1; j++) {
            let id = (k + f32(j) + 0.5 - c.w) / n * TAU;
            let q = vec2f(sin(id) * w.x + cos(id) * w.y, cos(id) * w.x - sin(id) * w.y);
            out = petal(out, q, 9.0, c.x, c.y, 1.0 - 0.22 * f32(ring));
        }
    }
    // Golden stamens around the knob.
    let turn = atan2(w.y, w.x);
    for (var i = 0; i < 2; i++) {
        let n = 46.0 + 9.0 * f32(i);
        let a = turn / TAU * n;
        let k = round(a);
        let off = abs(a - k) / n * TAU * l;
        let tip = 14.6 - 1.0 * f32(i) + 0.7 * hash1(k + 60.0 * f32(i));
        let thread = max(off - 0.14, l - tip);
        let head = length(vec2f(off, l - tip)) - 0.42;
        out.color *= 1.0 - 0.18 * smoothstep(0.8, 0.0, head);
        out = over(out, ink(hex(0xE9A92B)), fill(thread));
        out = over(out, ink(hex(0xFFD84F)), fill(head));
    }
    return out;
}

fn stone(under: Ink, p: vec2f, c: vec2f, half: vec2f, turn: f32, n: f32) -> Ink {
    let w = rot(-turn) * (p - c);
    let a = atan2(w.y / half.y, w.x / half.x);
    let wobble = 1.0 + 0.055 * sin(a * 2.0 + n) + 0.04 * sin(a * 3.0 + n * 2.7) + 0.02 * sin(a * 7.0 + n);
    let d = (length(w / half) - wobble) * min(half.x, half.y);
    if d > 6.0 {
        return under;
    }
    var out = under;
    let shade = (length(rot(-turn) * (p - c - vec2f(2.0, 3.2)) / half) - wobble) * min(half.x, half.y);
    out.color *= mix(0.34, 1.0, smoothstep(-1.5, 3.5, shade));
    // Wet below the waterline, then moss, then the dry top.
    let grain = fbm(p * 1.1 + n * 5.0, 5);
    let light = clamp(0.62 - 0.026 * (p.x - c.x) - 0.034 * (p.y - c.y), 0.0, 1.0);
    var color = mix(hex(0x9FA79C), hex(0xE2DFCD), light) * (0.80 + 0.34 * grain);
    color = mix(color, hex(0x7B8781), 0.30 * smoothstep(0.55, 0.75, fbm(p * 0.35 + n, 4)));
    let speck = hash21(floor(p * 3.2));
    color *= 1.0 - 0.22 * step(0.93, speck);
    let moss = smoothstep(-3.4, -0.9, d + 3.4 * (fbm(p * 0.55 + n, 4) - 0.5));
    let green = mix(hex(0x2C5E2E), hex(0x9CBC4F), clamp(light * 0.8 + 0.7 * (noise(p * 3.0) - 0.4), 0.0, 1.0));
    color = mix(color, green, moss);
    color = mix(color, hex(0x2B3A38), 0.7 * smoothstep(-0.6, 0.0, d));
    var rock = ink(color);
    rock.height = 0.5 + 0.3 * smoothstep(0.0, -3.0, d) + 0.05 * grain + 0.05 * moss * noise(p * 3.0);
    rock.rough = 0.75;
    out = over(out, rock, fill(d));
    // Bright water at the edge.
    out.color = mix(out.color, hex(0xD8FFF4), 0.55 * line(d - 0.55 - 0.3 * noise(p * 0.8), 0.30));
    return out;
}

// A fallen maple leaf.
fn maple(under: Ink, p: vec2f, c: vec2f, size: f32, turn: f32, color: vec3f) -> Ink {
    let w = rot(-turn) * (p - c) / size;
    let l = length(w);
    if l > 1.8 {
        return under;
    }
    let a = atan2(w.x, -w.y);
    let k = round(clamp(a / 0.72, -3.0, 3.0));
    let off = a - k * 0.72;
    let lobe = 1.0 - 0.10 * abs(k) - 0.06 * k * k * 0.5;
    let edge = l - lobe * (0.30 + 0.70 * pow(max(1.0 - abs(off) / 0.36, 0.0), 1.25) + 0.03 * sin(l * 30.0));
    let stalk = max(abs(w.x + 0.06 * sin(w.y * 3.0)) - 0.03, max(-w.y, w.y - 0.95));
    var out = under;
    out.color *= mix(0.55, 1.0, smoothstep(-0.1, 0.5, length(w - vec2f(0.15, 0.25)) - 0.6));
    let vein = smoothstep(0.05, 0.015, abs(off) * l) * step(l, 0.85 * lobe);
    var leaf = ink(mix(color * (0.8 + 0.4 * noise(p * 1.4)), hex(0xFFD08A), 0.55 * vein));
    leaf.height = 0.42;
    out = over(out, leaf, fill(min(edge, stalk) * size * 0.7));
    return out;
}

fn rings(p: vec2f, c: vec2f, reach: f32) -> f32 {
    let l = length(p - c);
    let fade = smoothstep(reach, reach * 0.2, l) * smoothstep(0.4, 1.4, l);
    return fade * pow(0.5 + 0.5 * cos(l * 2.6), 5.0);
}

fn paint(p: vec2f) -> Ink {
    var out = pond(p);
    out = school(out, p);
    // The surface: a veil of colour, the sky in it, and rings.
    let calm = smoothstep(16.0, 5.0, abs(p.y - 19.5));
    out.color = mix(out.color, hex(0x1C6A6E), 0.10);
    let sky = smoothstep(0.52, 0.78, fbm(vec2f(p.x * 0.045 + p.y * 0.03, p.y * 0.11 - p.x * 0.03) + 14.0, 4));
    out.color = mix(out.color, hex(0xCDEFF2), 0.20 * sky * (1.0 - calm));
    let ripple = rings(p, vec2f(-27.0, -47.0), 13.0) + rings(p, vec2f(39.0, 27.0), 9.0) + 0.7 * rings(p, vec2f(-41.0, 21.0), 8.0);
    out.color = mix(out.color, hex(0xE4FFFA), 0.42 * ripple);
    out.height += 0.06 * ripple;
    // Quiet deep water under the title.
    let title = box(p - vec2f(0.0, 19.5), vec2f(33.0, 4.0), 4.0);
    out.color = mix(out.color, hex(0x083640), 0.80 * smoothstep(8.0, 0.0, title));

    out = pad(out, p, vec2f(-37.0, -52.0), 8.5, 0.7, 0.8);
    out = pad(out, p, vec2f(34.0, -50.5), 9.5, 2.4, 1.0);
    out = pad(out, p, vec2f(20.5, -57.5), 5.2, 1.2, 0.6);
    out = pad(out, p, vec2f(43.0, -39.0), 5.0, 3.4, 0.7);
    out = pad(out, p, vec2f(-44.0, 10.0), 5.5, 0.2, 0.9);
    out = pad(out, p, vec2f(42.5, 56.0), 8.0, 3.9, 0.9);
    out = pad(out, p, vec2f(-4.0, 34.5), 4.2, 1.9, 0.7);
    out = pad(out, p, vec2f(15.0, 2.0), 5.0, 0.9, 0.8);
    out = pad(out, p, vec2f(-18.0, -4.5), 7.0, 2.2, 1.0);

    out = lotus(out, p);
    out = stone(out, p, vec2f(-28.5, 42.0), vec2f(14.5, 17.0), 0.12, 1.0);
    out = stone(out, p, vec2f(20.0, 43.0), vec2f(16.0, 13.2), -0.14, 4.0);
    out = maple(out, p, vec2f(38.5, 33.0), 4.0, 0.7, hex(0xD8401F));
    out = maple(out, p, vec2f(-10.0, 58.5), 3.0, -2.2, hex(0xEE8A26));
    out = maple(out, p, vec2f(-41.0, -31.0), 3.6, 2.6, hex(0xE0562A));
    return out;
}
