// The front of a pipe organ. Every bay holds the pipes of one octave, half as wide and
// twice as many each time, in a case of carved oak.

const BAY: f32 = 18.4;
const RAIL: f32 = 0.5;
const STOPS: f32 = 13.0;

fn put(under: Ink, color: vec3f, amount: f32, height: f32, rough: f32) -> Ink {
    var i = ink(color);
    i.height = height;
    i.rough = rough;
    return over(under, i, amount);
}

fn gild(under: Ink, amount: f32, height: f32, tone: f32) -> Ink {
    var i = ink(mix(hex(0x9A5E1C), hex(0xFFDB8C), saturate(tone)));
    i.foil = 0.8;
    i.height = height;
    i.rough = 0.25;
    return over(under, i, amount);
}

// Oak with its grain along y.
fn oak(p: vec2f, tone: f32) -> vec3f {
    let warp = 1.6 * fbm(vec2f(p.x * 0.10, p.y * 0.025), 4);
    let rings = 0.5 + 0.5 * sin((p.x * 0.75 + 9.0 * warp) * 2.2);
    let pores = noise(vec2f(p.x * 5.5, p.y * 0.30));
    var c = mix(hex(0x42200E), hex(0x9A5A2A), 0.30 + 0.40 * rings);
    c *= 0.76 + 0.40 * pores;
    return c * tone;
}

// Polished metal on a cylinder; `v` runs from -1 to 1 across it.
fn metal(v: f32, warm: f32) -> vec3f {
    let up = sqrt(max(1.0 - v * v, 0.0));
    let dark = mix(hex(0x2E3340), hex(0x3E1F0A), warm);
    let mid = mix(hex(0x9AA4B4), hex(0xC48A34), warm);
    let light = mix(hex(0xFFFFFF), hex(0xFFF0B8), warm);
    var c = mix(dark, mid, smoothstep(0.05, 0.85, up + 0.25 * -v));
    c = mix(c, light, 0.85 * exp(-pow((v + 0.38) * 5.5, 2.0)));
    c = mix(c, light, 0.30 * exp(-pow((v - 0.55) * 9.0, 2.0)));
    // The next pipe is seen in its flank.
    c = mix(c, hex(0x8A4A1C), 0.40 * smoothstep(0.70, 0.95, abs(v)));
    return c;
}

// One rank of pipes. `half` is half a pipe's width, `middle` where it stands.
fn pipe(under: Ink, p: vec2f, middle: f32, half: f32, top: f32, mouth: f32, warm: f32, seed: f32) -> Ink {
    var out = under;
    let x = p.x - middle;
    let cut = half * 1.05;
    // Below the mouth the foot narrows down to the rail.
    let foot = saturate((p.y - mouth) / (RAIL - mouth));
    let reach = half * mix(0.94, 0.30, pow(foot, 1.15));
    let v = x / reach;
    let body = max(abs(x) - reach, top - p.y);
    if p.y > RAIL {
        return out;
    }
    out.color *= mix(0.42, 1.0, smoothstep(-0.3, 0.45 * half + 0.6, abs(x - 0.25 * half) - reach));
    var c = metal(v, warm);
    // Faint spangle of the cast metal, and seams.
    c *= 0.93 + 0.12 * cells_(p, seed);
    c *= 0.72 + 0.40 * smoothstep(RAIL + 4.0, -45.0, p.y);
    c *= 1.0 - 0.25 * foot;
    out = put(out, c, fill(body), 0.35 + 0.45 * sqrt(max(1.0 - v * v, 0.0)), 0.16);
    // The open end.
    let ring = (length(vec2f(x / half, (p.y - top) / (0.30 * half))) - 1.0) * 0.30 * half;
    out = put(out, metal(-0.2 * v, warm), fill(ring) * step(p.y, top + 0.35 * half), 0.8, 0.2);
    out = put(out, hex(0x170B08), fill(ring + 0.10 * half + 0.05), 0.2, 0.7);
    // The mouth: a pointed upper lip pressed flat, a dark slit and a lower lip.
    let up = mouth - p.y;
    let arch = abs(x) - 0.66 * half * sqrt(saturate(1.0 - up / (2.5 * cut)));
    let lip = max(arch, max(-up + 0.42 * cut, up - 2.5 * cut));
    var flat_ = mix(mix(hex(0xE9EEF6), hex(0xFFE09A), warm), mix(hex(0x666E80), hex(0x8A5418), warm), saturate(0.5 + 0.5 * x / half));
    out = put(out, flat_, fill(lip), 0.45, 0.2);
    out = gild(out, 0.8 * line(lip, 0.05 * half + 0.05), 0.7, 0.7);
    let slit = max(abs(x) - 0.64 * half, abs(up - 0.20 * cut) - 0.24 * cut);
    out = put(out, hex(0x0C0504), fill(slit), 0.05, 0.8);
    let lower = max(abs(x) - 0.62 * half * (1.0 + 0.4 * up / cut), max(up, -up - 1.0 * cut));
    out = put(out, flat_ * 0.80, fill(lower), 0.5, 0.2);
    return out;
}

fn cells_(p: vec2f, seed: f32) -> f32 {
    return noise(p * vec2f(1.6, 1.2) + seed * 7.0);
}

// An acanthus scroll: leaves along a stem that rolls up at its end.
fn scroll(q: vec2f) -> f32 {
    let r = max(length(q), 0.01);
    let a = atan2(q.y, q.x);
    let u = (log(r / 0.55) - 0.24 * a) / (TAU * 0.24);
    let arm = abs(fract(u) - 0.5) * r * 1.1;
    let leaf = 0.24 * r + 0.10 * r * abs(sin(a * 4.5 + 3.0 * r));
    return max(arm - 0.62 * leaf, r - 5.2);
}

fn mouth_line(x: f32) -> f32 {
    return -17.0 + 0.0008 * x * x + 0.045 * x;
}

fn pipes(p: vec2f) -> Ink {
    // The dark inside of the case, lit a little by lamps below.
    var out = ink(mix(hex(0x1A0B08), hex(0x51250F), smoothstep(-62.0, 0.0, p.y)));
    out.rough = 0.8;
    // A rank behind, of dull wood and lead.
    let back = floor(p.x / 4.6);
    let v = (p.x / 4.6 - back - 0.5) / 0.46;
    let tall = -57.0 + 3.0 * abs(fract(back * 0.5) * 2.0 - 0.5);
    let shade = metal(v, 0.8) * 0.30;
    out = put(out, shade, fill((abs(v) - 1.0) * 2.1) * step(tall, p.y), 0.2, 0.5);

    let bay = clamp(round(p.x / BAY), -3.0, 3.0);
    let counts = array(2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0);
    let count = counts[i32(bay) + 3];
    let wide = (BAY - 1.6) / count;
    let left = bay * BAY - 0.5 * (BAY - 1.6);
    let at = clamp(floor((p.x - left) / wide), 0.0, count - 1.0);
    let middle = left + (at + 0.5) * wide;
    let k = (at + 0.5) / count - 0.5;
    // Falling tops, highest in the middle of a bay.
    let i = bay + 3.0;
    let top = -57.0 + 4.6 * i + 16.0 * k * k + 1.0 * i * abs(k);
    let mouth = mouth_line(bay * BAY) + 7.0 * k * k;
    // Tin and brass by turns.
    let warm = select(0.0, 1.0, (i32(bay) & 1) == 0);
    out = pipe(out, p, middle, 0.5 * wide, top, mouth, warm, i * 3.0 + at);

    // Slender columns between the bays.
    let post = p.x - (round(p.x / BAY - 0.5) + 0.5) * BAY;
    let turned = 0.78 + 0.10 * cos(p.y * 2.4) * step(abs(p.y + 8.0), 5.0);
    let u = post / turned;
    let round_ = sqrt(max(1.0 - u * u, 0.0));
    out.color *= mix(0.5, 1.0, smoothstep(0.0, 1.2, abs(post - 0.3) - turned));
    out = put(out, oak(p * vec2f(1.5, 1.0), 0.55 + 0.75 * round_ - 0.25 * u), fill(abs(post) - turned), 0.65 + 0.3 * round_, 0.35);
    let band = min(abs(p.y + 15.0), min(abs(p.y + 1.5), abs(p.y + 45.0))) - 0.55;
    out = gild(out, fill(max(band, abs(post) - turned - 0.25)), 0.95, 0.5 - 0.5 * u);
    return out;
}

// Carved shades hang from the top of every bay.
fn shades(under: Ink, p: vec2f) -> Ink {
    let bay = clamp(round(p.x / BAY), -3.0, 3.0);
    let x = p.x - bay * BAY;
    var out = under;
    let i = bay + 3.0;
    let hang = -51.0 + 4.4 * i - 0.055 * x * x * (1.0 + 0.3 * i);
    let q = vec2f(abs(x) - 4.4, p.y - hang + 7.6 + 1.0 * i);
    var d = scroll(q);
    // More of them where the pipes are short.
    for (var k = 1; k < 4; k++) {
        let up = vec2f(abs(x) - 4.4, p.y - hang + 7.6 + 1.0 * i + 8.6 * f32(k));
        d = min(d, scroll(vec2f(up.x * f32(1 - 2 * (k & 1)), up.y)));
    }
    let stem = abs(x) - 0.55;
    d = min(d, max(stem, p.y - hang + 5.5));
    let there = step(p.y, hang + 2.0) * smoothstep(-0.2, 0.2, i - 1.2);
    let shift = d - 0.35;
    out.color *= mix(1.0, 0.55, there * smoothstep(1.2, -0.4, shift));
    out = gild(out, there * fill(d), 0.75, 0.62 + 0.30 * sin(d * 3.0) - 0.012 * (p.y + 40.0));
    return out;
}

fn moulding(under: Ink, y: f32, half: f32, x: f32) -> Ink {
    let v = y / half;
    let bead = 0.5 + 0.5 * cos(x * 3.4);
    var out = under;
    out.color *= mix(0.5, 1.0, smoothstep(0.0, 2.2, y - half) + step(y, 0.0));
    let shape = 0.58 + 0.42 * cos(v * 4.2 + 0.9);
    out = put(out, oak(vec2f(y * 2.0, x * 0.6), 0.70 + 0.85 * shape), fill(abs(y) - half), 0.55 + 0.4 * shape, 0.35);
    return gild(out, fill(abs(y) - 0.24 * half - 0.10 * half * bead), 0.95, 0.35 + 0.6 * bead);
}

fn paint(p: vec2f) -> Ink {
    var out = ink(oak(p.yx * vec2f(1.0, 1.0), 0.80));
    out.rough = 0.42;
    out.height = 0.3;
    if p.y < RAIL + 1.0 {
        out = shades(pipes(p), p);
        // A shaft of light from a high window, with dust in it.
        let beam = p.x * 0.80 + p.y * 0.60 + 22.0;
        let soft = smoothstep(15.0, 2.0, abs(beam)) * (0.75 + 0.25 * noise(vec2f(beam * 0.5, 1.0)));
        let dust = step(0.985, hash21(floor(p * 2.4))) * smoothstep(0.35, 0.1, length(fract(p * 2.4) - 0.5));
        out.color += hex(0xFFE2A8) * soft * (0.10 + 0.30 * dust) + out.color * 0.42 * soft;
        out.glow += hex(0xFFDCA0) * soft * 0.045;
    } else {
        // Panels of the console.
        let desk = box(p - vec2f(0.0, STOPS + 3.0), vec2f(69.0, 11.5), 1.5);
        out = put(out, oak(p + 30.0, 0.52), fill(desk), 0.18, 0.4);
        out = gild(out, line(desk, 0.55), 0.7, 0.75 - 0.02 * (p.y - STOPS));
        let low = box(p - vec2f(0.0, 45.0), vec2f(69.0, 13.0), 1.5);
        out = put(out, oak(p.yx * vec2f(1.0, 0.8) + 9.0, 0.60), fill(low), 0.2, 0.4);
        out = gild(out, line(low, 0.45), 0.6, 0.70);
    }
    out = moulding(out, p.y - RAIL - 0.6, 2.2, p.x);
    out = moulding(out, p.y - 30.0, 1.4, p.x);
    out = moulding(out, p.y + 60.5, 2.0, p.x);
    // Pillars at both ends of the case.
    let side = abs(p.x) - 71.0;
    let flute = 0.5 + 0.5 * cos(side * 4.6);
    if side > -4.2 {
        out.color *= mix(0.55, 1.0, step(-3.0, side) + smoothstep(-3.0, -4.2, side));
        let tone = 0.55 + 0.65 * flute;
        out = put(out, oak(p * vec2f(1.4, 1.0) + 50.0, tone), fill(-side - 3.0), 0.5 + 0.4 * flute, 0.35);
        let cap = min(abs(p.y + 55.0), min(abs(p.y - RAIL - 0.6), min(abs(p.y - 30.0), abs(p.y - 57.5)))) - 1.7;
        out = gild(out, fill(max(cap, -side - 3.4)), 0.9, 0.55 + 0.35 * sin(p.y * 3.0));
    }

    // Stops: brass collars, a scale of ivory points and name plates.
    for (var i = -3; i <= 3; i++) {
        let s = p - vec2f(BAY * f32(i), STOPS);
        let r = length(s);
        out.color *= mix(0.45, 1.0, smoothstep(7.6, 11.0, length(s - vec2f(0.5, 1.2))));
        out = gild(out, fill(r - 8.6), 0.8, 0.55 - 0.05 * (s.x + s.y));
        out = put(out, hex(0x1C0D08), fill(r - 7.9), 0.3, 0.4);
        let t = atan2(s.x, -s.y) / (PI / 6.0);
        let m = round(t);
        let thick = select(0.16, 0.32, abs(m) < 0.5);
        out = put(out, hex(0xFFF0CC), fill(max(abs(t - m) * PI / 6.0 * r - thick, abs(r - 7.1) - 0.48)) * step(abs(m), 5.1), 0.4, 0.4);
        let plate = box(s - vec2f(0.0, 10.8), vec2f(6.0, 2.3), 0.7);
        out = gild(out, fill(plate - 0.45), 0.7, 0.60 - 0.12 * (s.y - 10.8));
        out = put(out, hex(0x1C0D08), fill(plate), 0.4, 0.4);
    }
    let level = p - vec2f(27.0, 40.0);
    let r = length(level);
    out.color *= mix(0.45, 1.0, smoothstep(9.5, 13.0, r));
    out = gild(out, fill(r - 9.9), 0.8, 0.55 - 0.045 * (level.x + level.y));
    out = put(out, hex(0x1C0D08), fill(r - 9.2), 0.3, 0.4);
    let t = atan2(level.x, -level.y) / (PI / 6.0);
    let m = round(t);
    out = put(out, hex(0xFFF0CC), fill(max(abs(t - m) * PI / 6.0 * r - 0.2, abs(r - 8.4) - 0.5)) * step(abs(m), 5.1), 0.4, 0.4);
    let plate = box(level - vec2f(0.0, 12.0), vec2f(8.2, 2.3), 0.7);
    out = gild(out, fill(plate - 0.45), 0.7, 0.6);
    out = put(out, hex(0x1C0D08), fill(plate), 0.4, 0.4);
    // Smoother wood under the name.
    let name = box(p - vec2f(-31.0, 44.5), vec2f(33.0, 4.0), 3.0);
    out.color *= mix(0.55, 1.0, smoothstep(0.0, 7.0, name));
    return out;
}
