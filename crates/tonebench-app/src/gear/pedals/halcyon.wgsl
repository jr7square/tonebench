// A kingfisher stoops over still water at first light. The far bank is out of
// focus; the bird, its reflection and the reeds are sharp.

const SHORE: f32 = 11.0;
const SUN: vec2f = vec2f(-44.0, -38.5);
// The bird's own axes: x towards the beak, y towards the back.
const BIRD: vec2f = vec2f(19.0, -16.0);
const AHEAD: vec2f = vec2f(-0.8829476, 0.4694716);
const ABOVE: vec2f = vec2f(-0.4694716, -0.8829476);

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.2;
    out.height = 0.9;
    return out;
}

// Discs of light, as a lens draws what is far out of focus.
fn bokeh(p: vec2f, scale: f32, seed: f32) -> f32 {
    let q = p / scale;
    let i = floor(q);
    var sum = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2f(f32(x), f32(y));
            let h = hash22(c + seed);
            let r = 0.32 + 0.3 * h.x;
            let d = distance(q, c + 0.2 + 0.6 * h.yx);
            let disc = smoothstep(r, r - 0.05, d) * (0.65 + 0.5 * smoothstep(0.5 * r, r, d));
            sum += disc * smoothstep(0.58, 1.0, hash21(c + seed + 7.0));
        }
    }
    return sum;
}

fn bank(p: vec2f) -> vec3f {
    let up = clamp((SHORE - p.y) / (SHORE + 62.5), 0.0, 1.0);
    var color = mix(hex(0xB56A35), hex(0x147A80), smoothstep(0.0, 0.3, up));
    color = mix(color, hex(0x0A3440), smoothstep(0.25, 1.0, up));
    // Soft masses of leaves.
    let leaves = fbm(p * 0.035 + 5.0, 3);
    color *= 0.4 + 1.1 * smoothstep(0.25, 0.75, leaves);
    let warm = exp(-distance(p, SUN) / 26.0);
    color = mix(color, hex(0xF09A4A), 0.75 * warm);
    let light = mix(hex(0x5FD0C4), hex(0xFFC890), clamp(warm * 2.2 + 0.7 * smoothstep(0.35, 0.0, up), 0.0, 1.0));
    color += light * bokeh(p, 11.0, 3.0) * (0.10 + 0.35 * warm);
    color += light * bokeh(p + 4.0, 6.5, 31.0) * (0.07 + 0.22 * warm);
    // Mist where the bank meets the water.
    return mix(color, hex(0xE9B78C), 0.6 * exp(-pow((p.y - SHORE + 1.0) / 5.0, 2.0)));
}

// A feather from `a` to `b`, `wide` at its widest: distance, place along it,
// and signed place across it.
fn feather(p: vec2f, a: vec2f, b: vec2f, wide: f32) -> vec3f {
    let ab = b - a;
    let long = length(ab);
    let way = ab / long;
    let along = dot(p - a, way) / long;
    let across = (p.x - a.x) * way.y - (p.y - a.y) * way.x;
    let t = clamp(along, 0.0, 1.0);
    let w = wide * (0.45 + 0.55 * smoothstep(0.0, 0.45, t)) * sqrt(max(1.0 - pow(t, 7.0), 0.0));
    let beyond = max(max(-along, along - 1.0), 0.0) * long;
    return vec3f(max(abs(across) - w, beyond), along, across / wide);
}

fn plume(under: Ink, f: vec3f, root: vec3f, tip: vec3f, order: f32) -> Ink {
    // Fine barbs run outwards from the shaft.
    let barbs = 0.5 + 0.5 * sin((f.y * 34.0 - abs(f.z) * 3.0) * TAU);
    var top = ink(mix(root, tip, smoothstep(0.15, 0.95, f.y)));
    top.color *= (0.78 + 0.2 * barbs) * (0.68 + 0.55 * smoothstep(-1.0, 0.9, f.z));
    top.color += vec3f(0.35, 0.6, 0.6) * fill(abs(f.z) * 1.4 - 0.09) * 0.2;
    top.height = 0.6 + 0.08 * order + 0.06 * f.z;
    top.rough = 0.24;
    // Each casts a little shade on the one below.
    var out = under;
    out.color *= mix(1.0, 0.5, smoothstep(1.0, -0.2, f.x) * step(0.02, f.y));
    return over(out, top, fill(f.x));
}

// A wing: primaries from the wrist, secondaries along the arm, and two rows of
// coverts over their roots.
fn wing(under: Ink, q: vec2f, shoulder: vec2f, wrist: vec2f, first: vec2f, last: vec2f, near: f32) -> Ink {
    var out = under;
    let shade = mix(0.42, 1.0, near);
    let navy = hex(0x073A5C) * shade;
    let teal = hex(0x0A84A8) * shade;
    let aqua = hex(0x38E2E6) * shade;
    let elbow = mix(shoulder, wrist, 0.5) + vec2f(1.5, 0.0);
    // Secondaries, from the body outwards.
    for (var i = 0; i < 9; i++) {
        let t = f32(i) / 9.0;
        let root = mix(shoulder, wrist, t);
        let end = mix(last, first, 0.45 * t) + (root - shoulder) * 0.12;
        let tip = root + normalize(end - root) * mix(14.5, 19.0, t);
        out = plume(out, feather(q, root, tip, 1.95), teal, navy, t);
    }
    // Primaries: the outermost is the leading edge.
    for (var i = 0; i < 10; i++) {
        let t = f32(i) / 9.0;
        let end = mix(last, first, 0.45 + 0.55 * t);
        let way = normalize(end - wrist);
        let tip = wrist + way * mix(20.0, 30.0, sin(t * 2.0));
        out = plume(out, feather(q, wrist - way * 1.0, tip, 1.75 - 0.4 * t), teal, navy * 0.75, 1.0 + t);
    }
    // Coverts: short, rounded, with a bright spot at the tip.
    for (var row = 0; row < 3; row++) {
        for (var i = 0; i < 13; i++) {
            let t = (f32(i) + 0.5 * f32(row & 1)) / 12.0;
            let root = mix(shoulder, wrist, min(t * 1.08, 1.0));
            let way = normalize(mix(last, first, min(t, 1.0) * 0.8) - root);
            let tip = root + way * (11.0 - 3.2 * f32(row)) * (0.85 + 0.15 * t);
            let f = feather(q, root, tip, 1.55);
            out = plume(out, f, teal * 1.15, mix(teal, aqua, 0.35 + 0.22 * f32(row)), 2.0 + f32(row));
            out.color = mix(out.color, aqua * 1.1, 0.8 * fill(length((q - mix(root, tip, 0.87)) * 1.0) - 0.42) * near);
        }
    }
    // The leading edge.
    // The leading edge, of small overlapping feathers.
    for (var i = 15; i >= 0; i--) {
        let t = f32(i) / 15.0;
        let root = mix(mix(shoulder, elbow, t), mix(elbow, wrist, t), t);
        let way = normalize(mix(last, first, 0.75) - root);
        let f = feather(q, root - way * 0.8, root + way * 3.6, 1.25);
        out = plume(out, f, mix(teal, aqua, 0.45), mix(teal, aqua, 0.75), 4.0);
    }
    return out;
}

fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// A capsule whose radius changes from `ra` to `rb`.
fn taper(p: vec2f, a: vec2f, b: vec2f, ra: f32, rb: f32) -> f32 {
    let ab = b - a;
    let t = clamp(dot(p - a, ab) / dot(ab, ab), 0.0, 1.0);
    return distance(p, a + ab * t) - mix(ra, rb, t);
}

fn kingfisher(under: Ink, p: vec2f) -> Ink {
    let w = p - BIRD;
    let q = vec2f(dot(w, AHEAD), dot(w, ABOVE));
    if q.x > 37.0 || q.x < -44.0 || q.y < -14.0 || q.y > 46.0 {
        return under;
    }
    var out = under;
    out = wing(out, q, vec2f(5.0, 2.5), vec2f(11.0, 15.0), vec2f(2.0, 46.0), vec2f(-22.0, 19.0), 0.0);

    // Tail.
    for (var i = 0; i < 5; i++) {
        let t = f32(i) / 4.0;
        out = plume(out, feather(q, vec2f(-15.0, 0.0), vec2f(-29.0 - 1.5 * sin(PI * t), -3.6 + 6.0 * t), 1.5), hex(0x0E93A6), hex(0x0A3E63), t);
    }

    // Beak: a long dagger, the lower half copper as the hen's is.
    let b = q.x - 16.0;
    let half = 2.0 * pow(clamp(1.0 - b / 18.5, 0.0, 1.0), 0.8);
    let middle = 0.35 - 0.02 * b;
    var beak = ink(mix(hex(0x1B242B), hex(0x7F929B), smoothstep(0.2, 1.4, q.y - middle) * 0.7));
    beak.color = mix(beak.color, hex(0xC4622B), smoothstep(-0.05, -0.2, q.y - middle));
    beak.color *= 1.0 - 0.75 * line(q.y - middle, 0.18);
    beak.height = 0.9;
    beak.rough = 0.15;
    out = over(out, beak, fill(max(abs(q.y - middle) - half, max(-b - 1.0, b - 18.5))));

    // Head and body in one outline.
    let head = length((q - vec2f(11.0, 1.2)) * vec2f(0.88, 1.0)) - 6.5;
    let trunk = taper(q, vec2f(3.0, -1.2), vec2f(-14.0, -0.6), 7.2, 2.9);
    let shape = smooth_min(head, trunk, 4.0);
    // Small feathers, laid like shingles from the head backwards.
    let lay = vec2f(q.x * 0.85, q.y * 1.15 + 0.35 * sin(q.x * 0.4));
    let row = floor(lay.x);
    let cell = vec2f(fract(lay.x), fract(lay.y + 0.5 * (row - 2.0 * floor(row * 0.5))) - 0.5);
    let scale = smoothstep(0.75, 0.1, length(vec2f(cell.x, cell.y * 1.2)));
    let fluff = fbm(vec2f(q.x * 0.5, q.y * 2.6), 4);

    let round = clamp(-shape / 6.0, 0.0, 1.0);
    let copper = mix(hex(0xB4501B), hex(0xFFA652), smoothstep(-8.0, 1.0, q.y) * 0.8 + 0.3 * (fluff - 0.5));
    let blue = mix(hex(0x0A5C78), hex(0x2BD3D6), clamp(0.25 + 0.75 * scale + 0.4 * (fluff - 0.5), 0.0, 1.0));
    // The back is blue, with the brightest stripe along the spine.
    let back = q.y - 1.0 + 1.6 * (fluff - 0.5) - 0.9 * smoothstep(4.0, 12.0, q.x) + 1.6 * smoothstep(-6.0, -15.0, q.x);
    var skin = mix(copper, blue, smoothstep(-0.5, 0.5, back));
    skin = mix(skin, hex(0x55F2EE), 0.55 * smoothstep(1.4, 0.3, abs(q.y - 4.6 + 0.12 * (3.0 - q.x))) * step(q.x, 5.0));
    // Head: barred crown, copper cheek, white neck and throat.
    let crown = q.y - 2.2 - 0.05 * (q.x - 11.0);
    let bars = smoothstep(0.35, 0.7, noise(vec2f(q.x * 1.6, q.y * 2.4)));
    let cap = mix(hex(0x0B4C6B), hex(0x47E3E3), bars);
    let on_head = smoothstep(4.2, 5.2, q.x + 0.5 * (fluff - 0.5));
    skin = mix(skin, mix(copper, cap, smoothstep(-0.3, 0.4, crown + 0.8 * (fluff - 0.5))), on_head);
    let cream = hex(0xFFF1DF) * (0.75 + 0.35 * fluff);
    let nape = length((q - vec2f(5.2, 0.4)) * vec2f(0.62, 0.8) * rot(0.35)) - 1.7 - 0.8 * (fluff - 0.5);
    skin = mix(skin, cream, smoothstep(0.25, -0.25, nape));
    let throat = length((q - vec2f(12.6, -4.0)) * vec2f(0.45, 1.0)) - 1.75 - 0.7 * (fluff - 0.5);
    skin = mix(skin, cream, smoothstep(0.25, -0.25, throat));
    // The dark line from the beak to the eye.
    skin = mix(skin, hex(0x0A1A22), smoothstep(0.75, 0.35, segment(q, vec2f(17.2, 1.0), vec2f(13.4, 1.8))));
    var body = ink(skin * (0.42 + 0.75 * sqrt(round)) * (0.8 + 0.3 * smoothstep(-6.0, 5.0, q.y)));
    body.height = 0.6 + 0.4 * sqrt(round);
    body.rough = 0.3;
    // Low sun on its breast and beak side.
    body.color += hex(0xFFC27A) * 0.35 * smoothstep(1.6, 0.0, -shape) * smoothstep(-2.0, 9.0, q.x);
    out = over(out, body, fill(shape + 0.5 * (fluff - 0.5)));

    let e = q - vec2f(12.8, 2.0);
    var eye = ink(hex(0x05080A));
    eye.rough = 0.05;
    eye.height = 1.0;
    out = over(out, ink(hex(0x0A1A22)), fill(length(e) - 1.55));
    out = over(out, eye, fill(length(e) - 1.3));
    out.color += hex(0x7A3C18) * 0.8 * line(length(e) - 1.0, 0.25) * step(e.y, 0.2);
    out.color = mix(out.color, vec3f(1.0), fill(length(e - vec2f(0.35, 0.5)) - 0.34));

    out = wing(out, q, vec2f(3.0, 1.0), vec2f(-1.0, 19.0), vec2f(-24.0, 42.0), vec2f(-27.0, 6.0), 1.0);
    // Shoulder feathers hide where the wing begins.
    for (var i = 0; i < 9; i++) {
        let n = f32(i);
        let row = floor(n / 3.0);
        let root = vec2f(-2.5 + 2.6 * row, 1.4 + 1.5 * (n - 3.0 * row) + 0.4 * row);
        let f = feather(q, root, root + vec2f(-6.2, 0.9 * (n - 3.0 * row) - 0.4), 1.35);
        out = plume(out, f, hex(0x0C7F95), hex(0x2CCBD2), 4.0 + 0.3 * n);
    }
    return out;
}

// Reeds in front, out of the way of the controls.
fn reeds(under: Ink, p: vec2f) -> Ink {
    var out = under;
    for (var i = 0; i < 9; i++) {
        let n = f32(i);
        let h = hash22(vec2f(n, 4.0));
        let foot = 47.0 + 2.6 * n + 1.5 * h.x;
        let top = SHORE - 6.0 - 30.0 * h.y - 1.6 * n;
        let t = clamp((SHORE + 13.0 - p.y) / (SHORE + 13.0 - top), 0.0, 1.0);
        let x = foot - (4.0 + 7.0 * h.x) * t * t;
        let d = max(abs(p.x - x) - 0.85 * (1.0 - t * t), max(top - p.y, p.y - SHORE - 13.0 - h.x * 3.0));
        var blade = ink(mix(hex(0x03161A), hex(0x1C5A50), t) * (0.7 + 0.6 * step(p.x, x)));
        blade.color += hex(0xFFB26B) * 0.5 * smoothstep(0.35, 0.0, abs(p.x - x + 0.6 * (1.0 - t * t))) * t;
        blade.height = 0.8;
        out = over(out, blade, fill(d));
    }
    return out;
}

fn scene(p: vec2f) -> Ink {
    var out = ink(bank(p));
    out.height = 0.3;
    out.rough = 0.4;
    out.glow = hex(0xFFB070) * exp(-distance(p, SUN) / 15.0) * 0.4;
    return reeds(kingfisher(out, p), p);
}

fn paint(p: vec2f) -> Ink {
    var out: Ink;
    let deep = p.y - SHORE;
    if deep < 0.0 {
        out = scene(p);
    } else {
        // Rings from a first drop under the beak, and a breath of wind.
        let at = (p - vec2f(-12.0, 25.0)) * vec2f(1.0, 3.0);
        let r = length(at);
        let ring = sin(r * 0.95) * exp(-r / 17.0) * smoothstep(0.5, 3.0, r);
        let wind = fbm(vec2f(p.x * 0.05, p.y * 0.8), 4) - 0.5;
        let bend = ring * 1.5 + wind * (1.0 + 0.09 * deep);
        let seen = scene(vec2f(p.x + 1.6 * bend, SHORE - deep * 0.92 - 1.5 * bend));
        out = ink(seen.color * mix(0.62, 0.2, smoothstep(0.0, 42.0, deep)) + hex(0x031A22) * 0.7);
        out.glow = seen.glow * 0.4;
        out.rough = 0.1;
        out.height = 0.4 + 0.12 * ring;
        let crest = smoothstep(0.35, 0.8, ring);
        out.color += mix(hex(0x59D6CF), hex(0xFFC890), 0.4) * crest * 0.55;
        out.color += hex(0xFFC890) * smoothstep(0.62, 0.8, wind + 0.5) * 0.25 * exp(-deep / 18.0);
        out.color += hex(0xFFD3A0) * 0.45 * exp(-deep / 0.7);
        // Darker under the name and the controls.
        out.color *= mix(1.0, 0.5, smoothstep(20.0, 34.0, p.y));
    }

    // Drops thrown up where the first one fell.
    for (var i = 0; i < 12; i++) {
        let h = hash22(vec2f(f32(i), 9.0));
        let at = vec2f(-12.0 + 13.0 * (h.x - 0.5), 23.5 - 12.0 * h.y * (1.0 - 1.4 * abs(h.x - 0.5)));
        let size = 0.3 + 0.35 * hash1(f32(i));
        let w = p - at;
        var drop = ink(mix(hex(0x0F4650), hex(0xFFE3C2), smoothstep(-size, size, w.y - w.x)));
        drop.color = mix(drop.color, vec3f(1.0), fill(length(w + 0.35 * size) - 0.25 * size));
        drop.height = 0.9;
        drop.rough = 0.05;
        out = over(out, drop, fill(length(w) - size));
    }

    let knobs = array(vec4f(SUN, 11.0, 5.6), vec4f(24.0, 34.5, 7.5, 8.8), vec4f(48.0, 34.5, 7.5, 9.2));
    for (var i = 0; i < 3; i++) {
        let w = p - knobs[i].xy;
        let r = length(w);
        let plate = min(r - knobs[i].z - 2.4, box(w - vec2f(0.0, knobs[i].z + 4.8), vec2f(knobs[i].w, 2.1), 2.1));
        var back = ink(hex(0x05171D));
        back.height = 0.3;
        out = over(out, back, fill(plate));
        out = over(out, foil(hex(0xF0B283)), line(plate, 0.4));
        let t = atan2(w.x, -w.y) / (PI / 6.0);
        let k = floor(t + 0.5);
        let off = abs(t - k) * (PI / 6.0) * r;
        out = over(out, foil(hex(0xF0B283)), fill(max(off - 0.18, abs(r - knobs[i].z - 1.25) - 0.55)) * step(abs(k), 5.1));
    }
    return out;
}
