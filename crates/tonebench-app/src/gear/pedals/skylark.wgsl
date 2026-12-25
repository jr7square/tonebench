// A lark climbing out of the meadow at sunrise. The knob is the sun, and the
// feathers are laid one by one.

const SUN: vec2f = vec2f(0.0, 3.5);
const BIRD: vec2f = vec2f(0.0, -31.0);

// Laid like a shingle: shaded along its edges, with a pale rim and a quill.
fn feather(under: Ink, p: vec2f, root: vec2f, tip: vec2f, width: f32, base: vec3f, rim: vec3f) -> Ink {
    let way = tip - root;
    let size = length(way);
    let u = way / size;
    let q = vec2f(dot(p - root, u), dot(p - root, vec2f(-u.y, u.x)));
    let t = clamp(q.x / size, 0.0, 1.0);
    // Broad towards a rounded tip.
    let half = width * (0.45 + 0.55 * sqrt(t)) * sqrt(max(1.0 - pow(t, 7.0), 0.0));
    let d = max(abs(q.y) - half, max(-q.x, q.x - size));
    if d > 1.2 {
        return under;
    }
    var out = under;
    out.color *= 1.0 - 0.45 * smoothstep(1.0, -0.2, d);
    let edge = smoothstep(-0.55, -0.05, max(abs(q.y) - half, (q.x - size) * 0.35));
    let barb = 0.90 + 0.14 * sin((q.x + 1.4 * abs(q.y)) * 9.0);
    var i = ink(mix(base * mix(0.75, 1.15, t), rim, edge) * barb);
    i.color *= mix(1.15, 0.80, smoothstep(-half, half, q.y * sign(u.x + 0.001)));
    i.color = mix(i.color, rim * 0.8, 0.6 * line(q.y, 0.16) * step(q.x, size * 0.93));
    i.height = 0.60 + 0.25 * smoothstep(0.0, -half, d);
    i.rough = 0.6;
    return over(out, i, fill(d));
}

fn wing(under: Ink, p: vec2f, side: f32) -> Ink {
    var out = under;
    let q = vec2f((p.x - BIRD.x) * side, p.y - BIRD.y) / 0.93;
    let brown = hex(0x7A4E2C);
    let dark = hex(0x4A2F22);
    let cream = hex(0xF6DDB4);
    // The long ones of the hand, from the innermost to the leading edge.
    let wrist = vec2f(12.5, -10.5);
    for (var i = 0; i < 9; i++) {
        let f = f32(i) / 8.0;
        let turn = mix(1.18, -0.62, f);
        let size = mix(12.5, 19.0, pow(f, 0.8)) - 3.5 * smoothstep(0.8, 1.0, f);
        let root = wrist + vec2f(-1.0 + 1.6 * f, 1.0 - 1.4 * f);
        out = feather(out, q, root, root + size * vec2f(cos(turn), sin(turn)), 1.75, mix(brown, dark, f), cream);
    }
    // The arm's, towards the body.
    for (var i = 0; i < 8; i++) {
        let f = f32(i) / 7.0;
        let root = mix(vec2f(2.5, 0.0), wrist + vec2f(-0.6, 1.2), f);
        let turn = mix(1.50, 1.20, f);
        out = feather(out, q, root, root + mix(11.0, 12.5, f) * vec2f(cos(turn), sin(turn)), 1.7, brown, cream);
    }
    // Two rows of short ones cover the roots.
    for (var row = 0; row < 3; row++) {
        let r = f32(row);
        for (var i = 0; i < 11; i++) {
            let f = f32(i) / 10.0;
            let bone = mix(vec2f(1.5, -1.0 - r), vec2f(14.5, -11.6 - 0.8 * r), f) + vec2f(0.0, -1.6 * sin(PI * f));
            let turn = mix(1.45, 0.75, f);
            let size = mix(6.8, 4.0, r / 2.0) * (1.0 - 0.15 * f);
            let tone = mix(hex(0x9A6A3E), hex(0xC79A64), r / 2.0) * (0.85 + 0.3 * hash21(vec2f(r, f32(i))));
            out = feather(out, q, bone, bone + size * vec2f(cos(turn), sin(turn)), 1.25, tone, cream);
        }
    }
    // The bone along the front.
    let a = segment(q, vec2f(0.5, -3.6), wrist + vec2f(1.0, -2.9)) - 1.0;
    let b = segment(q, wrist + vec2f(1.0, -2.9), wrist + vec2f(5.6, -4.4)) - 0.7;
    var front = ink(mix(hex(0x8A5C36), hex(0xE9C690), smoothstep(0.8, -0.8, q.y + 3.6 + 0.62 * q.x)));
    front.height = 0.95;
    front.rough = 0.6;
    return over(out, front, fill(min(a, b)));
}

fn hills(p: vec2f, i: f32) -> f32 {
    return 13.0 + 3.6 * i + 0.5 * i * i - 5.5 * fbm(vec2f(p.x * (0.045 - 0.006 * i) + 5.3 * i, i), 3) - 1.5 * sin(p.x * 0.06 + 2.0 * i);
}

fn paint(p: vec2f) -> Ink {
    let s = p - SUN;
    let r = length(s);
    // Morning.
    var c = mix(hex(0xFFE3A0), hex(0xFFB98A), smoothstep(10.0, 26.0, r));
    c = mix(c, hex(0x9CC3DE), smoothstep(20.0, 44.0, r));
    c = mix(c, hex(0x3F80BC), smoothstep(40.0, 78.0, r));
    let w = vec2f(p.x * 0.035, p.y * 0.095);
    let bulk = fbm(w + 0.5 * fbm(w * 2.0 + 1.0, 4) + 8.0, 6);
    let toward = fbm(w - normalize(s) * vec2f(0.05, 0.14) + 0.5 * fbm(w * 2.0 + 1.0, 4) + 8.0, 6);
    let cloud = smoothstep(0.50, 0.70, bulk);
    c = mix(c, mix(hex(0xC79AA2), hex(0xFFF3DC), saturate(0.5 + 8.0 * (bulk - toward))), cloud * 0.8);
    // Rays, broader the farther they reach.
    let angle = atan2(s.y, s.x);
    let ray = smoothstep(0.35, 0.75, noise(vec2f(angle * 7.0, 1.0))) * smoothstep(10.0, 18.0, r) * exp(-r * 0.022);
    c = mix(c, hex(0xFFF3CC), ray * 0.40 * (1.0 - 0.5 * cloud));
    var out = ink(min(c, vec3f(1.0)));
    out.glow = hex(0xFFD27A) * (0.30 * exp(-max(r - 10.0, 0.0) * 0.12) + 0.10 * ray);
    out.height = 0.15;
    out.rough = 0.5;

    // Hills in the haze, then the meadow.
    let tones = array(hex(0xD9B18E), hex(0x8FA37C), hex(0x4F7C52), hex(0x23492F));
    for (var i = 0; i < 4; i++) {
        let f = f32(i);
        let crest = hills(p, f);
        let into = p.y - crest;
        let bush = 0.9 * f * (fbm(vec2f(p.x * 0.6, f * 9.0), 3) - 0.4);
        let field = fbm(vec2f(p.x * 0.10 + 0.25 * into, into * 0.30) + f * 3.0, 5);
        var hill = ink(tones[i] * (0.70 + 0.6 * field));
        hill.color += hex(0xFFCE7E) * exp(-max(into, 0.0) * 0.55) * (0.42 - 0.07 * f);
        hill.color = mix(hill.color, hex(0xFFDCAC), 0.40 * smoothstep(3.0, 9.0, into) * (1.0 - f / 3.0));
        hill.height = 0.2 + 0.1 * f;
        hill.rough = 0.8;
        out = over(out, hill, fill(-into - bush));
    }
    // Grass blades and flowers in front, rooted below and bent by the wind.
    for (var layer = 0; layer < 3; layer++) {
        let l = f32(layer);
        let pitch = 1.15 + 0.35 * l;
        let ground = 52.0 + 5.5 * l;
        for (var n = -2; n <= 2; n++) {
            let cell = floor(p.x / pitch) + f32(n);
            let h = hash22(vec2f(cell, 31.0 + l));
            let tall = (8.0 + 7.5 * h.x) * (0.8 + 0.12 * l);
            let up = clamp((ground - p.y) / tall, 0.0, 1.0);
            let lean = (h.y - 0.35) * 4.5 * up * up;
            let stem = (cell + 0.5 + 0.5 * (h.y - 0.5)) * pitch + lean;
            let d = max(abs(p.x - stem) - 0.42 * (1.0 - up * 0.85), ground - tall - p.y);
            var blade = ink(mix(hex(0x12331F), mix(hex(0x5E8A3C), hex(0xD9C566), h.x), up * up) * (1.0 - 0.22 * (2.0 - l)));
            blade.height = 0.4 + 0.15 * l;
            blade.rough = 0.7;
            out = over(out, blade, fill(d));
            if h.x > 0.72 {
                let head = p - vec2f((cell + 0.5 + 0.5 * (h.y - 0.5)) * pitch + (h.y - 0.35) * 4.5, ground - tall);
                let petal = length(head) - 0.95 - 0.28 * cos(atan2(head.y, head.x) * 5.0);
                var bloom = ink(mix(hex(0xE9503A), hex(0xFFF1E0), step(0.5, h.y)) * (1.05 - 0.25 * length(head)));
                bloom.height = 0.8;
                out = over(out, bloom, fill(petal));
                out = over(out, ink(hex(0xF7C33C)), fill(length(head) - 0.38));
            }
        }
    }
    // Quiet ground for the name.
    let name = length((p - vec2f(0.0, 29.5)) / vec2f(36.0, 9.0));
    out.color = mix(out.color, hex(0x173A28), 0.85 * smoothstep(1.35, 0.55, name));

    // The sun around the knob.
    let corona = r - 13.4 - 0.9 * cos(angle * 24.0);
    var gold = ink(hex(0xFFD36E));
    gold.foil = 1.0;
    gold.rough = 0.2;
    gold.height = 0.9;
    gold.glow = hex(0xFFC04A) * 0.3;
    let label = box(s - vec2f(0.0, 15.3), vec2f(7.8, 2.6), 2.6);
    out = over(out, gold, fill(corona));
    var disc = ink(hex(0x5A2E18));
    disc.height = 0.4;
    out = over(out, disc, fill(r - 11.7));
    out = over(out, gold, fill(label - 0.5));
    out = over(out, disc, fill(label));

    // The bird: a shadow of air below it, tail, wings, body and head.
    let b = (p - BIRD) / 0.93;
    for (var i = 0; i < 7; i++) {
        let f = (f32(i) - 3.0) / 3.0;
        let turn = PI / 2.0 + 0.36 * f;
        let edge = mix(hex(0x5A3A26), hex(0xFFF6E6), step(0.9, abs(f)));
        out = feather(out, b, vec2f(0.7 * -f, 6.0), vec2f(0.7 * -f, 6.0) + 13.0 * vec2f(cos(turn), sin(turn)), 1.5, edge, hex(0xF6DDB4));
    }
    out = wing(out, p, 1.0);
    out = wing(out, p, -1.0);
    let trunk = length(vec2f(b.x / (3.7 - 0.10 * b.y), (b.y - 1.0) / 9.0)) - 1.0;
    let skull = length((b - vec2f(0.0, -9.2)) / vec2f(2.7, 3.0)) - 1.0;
    // A pointed crest, and the beak open in song.
    let bill = max(abs(b.x) - 0.55 * saturate((b.y + 15.4) / 3.0), max(-15.4 - b.y, b.y + 11.5));
    var beak = ink(hex(0x4A3A34));
    beak.height = 0.9;
    out = over(out, beak, fill(bill));
    let shape = min(trunk * 3.4, skull * 2.7);
    out.color *= 1.0 - 0.5 * smoothstep(1.6, 0.0, shape);
    let plume = cells(vec2f(b.x * 0.95, b.y * 0.62));
    let streak = smoothstep(0.42, 0.18, plume.x);
    var down = ink(mix(hex(0xE2B77E), hex(0x6B4128), streak * 0.85));
    down.color = mix(down.color, hex(0xFFF0D2), smoothstep(-3.0, 0.5, -abs(b.x) - 1.6) * 0.35);
    let bulge = saturate(1.0 - shape * -0.0 - length(vec2f(b.x / 3.9, 0.0)));
    down.color *= 0.55 + 0.65 * sqrt(bulge) + 0.12 * smoothstep(4.0, -4.0, b.x);
    down.height = 0.75 + 0.25 * sqrt(bulge);
    down.rough = 0.7;
    out = over(out, down, fill(shape));
    // Pale brow stripes and dark cheeks.
    let brow = abs(length((vec2f(abs(b.x), b.y) - vec2f(0.0, -9.0)) / vec2f(1.9, 2.6)) - 1.0) * 1.9 - 0.28;
    out = over(out, ink(hex(0xFFEFD0)), fill(max(brow, b.y + 7.4)) * step(0.5, abs(b.x)));
    return out;
}
