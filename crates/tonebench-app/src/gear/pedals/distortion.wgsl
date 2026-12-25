// A thunderhead over a black sea. The bolt comes down on the big knob.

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

const SEA: f32 = 6.0;
const HIT: vec2f = vec2f(14.0, -17.5);

// A jagged line from 0 to 1 with a corner at every whole number.
fn jag(t: f32, seed: f32) -> f32 {
    let i = floor(t);
    return mix(hash21(vec2f(i, seed)), hash21(vec2f(i + 1.0, seed)), t - i) - 0.5;
}

fn stray(t: f32, seed: f32) -> f32 {
    let ends = smoothstep(0.0, 0.12, t) * smoothstep(1.0, 0.88, t);
    return ends * (jag(t * 5.0, seed) + 0.5 * jag(t * 12.0, seed + 1.0) + 0.22 * jag(t * 31.0, seed + 2.0));
}

// Where lightning from `a` to `b` is after the share `t` of its way.
fn along(a: vec2f, b: vec2f, t: f32, seed: f32) -> vec2f {
    let way = b - a;
    return a + way * t + vec2f(-way.y, way.x) * 0.3 * stray(t, seed);
}

// Distance to it, and how far along.
fn bolt(p: vec2f, a: vec2f, b: vec2f, seed: f32) -> vec2f {
    let way = b - a;
    let guess = clamp(dot(p - a, way) / dot(way, way), 0.0, 1.0);
    var best = vec2f(1e3, guess);
    let reach = 0.09;
    var from_point = along(a, b, clamp(guess - reach, 0.0, 1.0), seed);
    for (var i = 1; i <= 12; i++) {
        let t = clamp(guess - reach + f32(i) * reach / 6.0, 0.0, 1.0);
        let next = along(a, b, t, seed);
        if distance(next, from_point) > 1e-4 {
            let d = segment(p, from_point, next);
            if d < best.x {
                best = vec2f(d, t);
            }
        }
        from_point = next;
    }
    return best;
}

struct Strike {
    core: f32,
    halo: f32,
}

fn add(s: Strike, p: vec2f, a: vec2f, b: vec2f, seed: f32, width: f32) -> Strike {
    let d = bolt(p, a, b, seed);
    let w = width * mix(1.0, 0.25, d.y);
    return Strike(max(s.core, fill(d.x - w)), s.halo + width * (exp(-d.x / 1.3) + 0.35 * exp(-d.x / 6.0)));
}

fn paint(p: vec2f) -> Ink {
    let top = vec2f(-24.0, -66.0);
    var s = Strike(0.0, 0.0);
    // The main bolt keeps its strength to the end.
    let main = bolt(p, top, HIT, 3.0);
    s.core = fill(main.x - 0.75);
    s.halo = 1.1 * exp(-main.x / 1.5) + 0.5 * exp(-main.x / 7.0);
    s = add(s, p, along(top, HIT, 0.28, 3.0), vec2f(-47.0, -16.0), 8.0, 0.42);
    s = add(s, p, along(top, HIT, 0.5, 3.0), vec2f(-22.0, 2.0), 12.0, 0.38);
    s = add(s, p, along(top, HIT, 0.36, 3.0), vec2f(34.0, -50.0), 17.0, 0.36);
    s = add(s, p, along(vec2f(-24.0, -66.0), HIT, 0.62, 3.0), vec2f(-8.0, -8.0), 23.0, 0.25);
    s = add(s, p, vec2f(34.0, -50.0), vec2f(51.0, -22.0), 29.0, 0.26);

    // Clouds, brightest where the bolt leaves them.
    let q = p * 0.034;
    let warp = vec2f(fbm(q + 3.0, 4), fbm(q + 9.0, 4));
    let cloud = fbm(q * vec2f(1.0, 1.5) + 1.1 * warp, 6);
    let raised = fbm(q * vec2f(1.0, 1.5) + 1.1 * warp + vec2f(0.03, 0.06), 6);
    let edge = clamp(0.5 + 9.0 * (cloud - raised), 0.0, 1.0);
    let ceiling = smoothstep(4.0, -34.0, p.y);
    let flash = exp(-distance(p * vec2f(0.75, 1.0), vec2f(-12.0, -48.0)) / 21.0);
    let slate = mix(hex(0x05070F), hex(0x2E3B5C), smoothstep(0.34, 0.7, cloud)) * (0.25 + 0.9 * edge);
    // A strip of clear sky is left at the horizon.
    var out = ink(mix(hex(0x3E8C93) * (0.35 + 0.65 * smoothstep(-22.0, SEA, p.y)), slate, clamp(ceiling * 1.9 + 0.35 * smoothstep(0.45, 0.6, cloud), 0.0, 1.0)));
    out.color += mix(hex(0x6B5CFF), hex(0xDCE4FF), flash) * flash * edge * smoothstep(0.32, 0.65, cloud) * 0.75;
    out.glow = hex(0x7C7CFF) * flash * edge * smoothstep(0.35, 0.65, cloud) * 0.24;
    out.height = 0.4;
    // Rain on the horizon.
    let slant = p.x + p.y * 0.28;
    let drop = hash21(vec2f(floor(slant / 0.8), floor(p.y / 9.0 + 7.0 * hash1(floor(slant / 0.8)))));
    out.color += hex(0x8FA0FF) * 0.12 * step(0.72, drop) * fill(abs(fract(slant / 0.8) - 0.5) * 0.8 - 0.1);

    // The sea in rows of swell that grow towards the viewer.
    for (var i = 0; i < 9; i++) {
        let n = f32(i);
        let near = n / 8.0;
        let y0 = SEA + 47.0 * pow(near, 1.5);
        let long = mix(5.0, 30.0, near);
        let tall = mix(0.7, 5.5, near);
        let u = p.x / long + 1.7 * n + 0.35 * noise(vec2f(p.x * 0.06, n));
        // Sharp crests, broad troughs.
        let shape = pow(1.0 - abs(sin(PI * u)), 1.6);
        let crest = y0 - tall * shape * (0.6 + 0.6 * hash21(vec2f(floor(u + 0.5), n)));
        let into = p.y - crest;
        let shine = exp(-abs(p.x - HIT.x + 5.0 * sin(n * 2.0)) / (11.0 + 16.0 * near)) * (1.0 - 0.55 * near);
        let streak = fbm(vec2f(p.x * 0.09 + n, into * 0.9 + p.x * 0.05), 4);
        var water = ink(mix(hex(0x0F3440), hex(0x030811), near) * (0.55 + 0.9 * streak));
        water.color += mix(hex(0x3E8C93), hex(0x8C96FF), shine) * exp(-into / mix(0.8, 2.6, near)) * (0.12 + 0.7 * shine);
        water.color += hex(0xB9C6FF) * shine * smoothstep(0.55, 0.7, streak) * 0.35;
        water.glow = hex(0x6E86FF) * shine * exp(-into / 2.0) * 0.22;
        water.height = 0.45 + 0.3 * near;
        out = over(out, water, fill(into * 0.8 * -1.0));
        out = over(out, foil(mix(hex(0x4E8E98), hex(0xF2F5FF), clamp(shine * 1.3, 0.0, 1.0))), line(into, 0.3) * (0.35 + 0.65 * shape));
    }

    let air = smoothstep(SEA + 3.0, SEA - 3.0, p.y);
    out.color += hex(0x7D7BFF) * s.halo * 0.42 * air;
    out.glow += hex(0x8088FF) * min(s.halo * 0.36, 0.6) * air;
    var hot = ink(hex(0xF4F6FF));
    hot.glow = hex(0xDDE2FF) * 0.7;
    hot.height = 0.95;
    out = over(out, hot, s.core);

    // The title and the switch lie in deep water.
    let calm = smoothstep(38.0, 44.0, p.y);
    out.color *= mix(1.0, 0.35, calm);
    out.glow *= 1.0 - calm;

    // The knob is struck: sparks leap from its rim.
    let w = p - HIT;
    let r = length(w);
    let burst = exp(-max(r - 16.5, 0.0) / 3.5);
    out.color += hex(0x8F96FF) * burst * 0.4;
    out.glow += hex(0x9AA2FF) * burst * 0.34;
    for (var i = 0; i < 9; i++) {
        let a = f32(i) * TAU / 9.0 + 0.5 * hash1(f32(i));
        let way = vec2f(cos(a), sin(a));
        let d = bolt(w, way * 16.0, way * (21.0 + 7.0 * hash1(f32(i) + 0.3)), 40.0 + f32(i));
        out.color += hex(0x8F96FF) * 0.4 * exp(-d.x / 0.8);
        out.glow += hex(0x9AA2FF) * 0.25 * exp(-d.x / 0.8);
        out = over(out, hot, fill(d.x - 0.26 * (1.1 - d.y)));
    }

    let knobs = array(vec4f(HIT, 14.0, 7.0), vec4f(-41.0, 19.5, 7.5, 7.5), vec4f(-14.0, 19.5, 7.5, 6.0),
        vec4f(14.0, 19.5, 7.5, 7.0), vec4f(41.0, 19.5, 7.5, 7.5));
    for (var i = 0; i < 5; i++) {
        out = well(out, p, knobs[i], hex(0x070B14), hex(0xC6D4FF));
    }
    return out;
}
