// Inside a great domed hall of honey-coloured stone, looking up. The sun comes in
// through the round opening at the top and lands on the coffers.

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.8;
    return out;
}

// A dark plate behind a knob and its label, with a scale around the knob.
fn dial(under: Ink, p: vec2f, at: vec2f, r: f32, half: f32, base: vec3f, trim: vec3f) -> Ink {
    var out = under;
    let w = p - at;
    let d = length(w);
    let plate = min(d - r - 2.8, box(w - vec2f(0.0, r + 4.8), vec2f(half, 2.3), 2.3));
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, plate));
    var plain = ink(base);
    plain.height = 0.3;
    out = over(out, plain, fill(plate));
    let metal = foil(trim);
    out = over(out, metal, line(plate, 0.5));
    let a = atan2(w.x, -w.y) / (PI / 6.0);
    let off = abs(a - round(a)) * (PI / 6.0) * d;
    return over(out, metal, fill(max(off - 0.2, abs(d - r - 1.4) - 0.6)) * step(abs(round(a)), 5.1));
}

const FLOOR: f32 = 35.5;
const EYE: vec3f = vec3f(0.0, -0.52, -0.80);
const PITCH: f32 = 0.70;
// Radius of the opening, where the dome is one across its middle.
const OPENING: f32 = 0.19;
const SUN: vec3f = vec3f(0.75, 0.45, -0.30);

fn stone(q: vec2f) -> vec3f {
    let vein = fbm(q * 9.0, 4);
    return mix(hex(0xBE7430), hex(0xF7C878), 0.25 + 0.75 * vein);
}

// Whether sunlight reaches a point through the opening.
fn sunlit(at: vec3f, soft: f32) -> f32 {
    let sun = normalize(SUN);
    let top = sqrt(1.0 - OPENING * OPENING);
    let up = at + sun * ((top - at.y) / sun.y);
    return smoothstep(OPENING + soft, OPENING - soft, length(up.xz));
}

fn paint(p: vec2f) -> Ink {
    let s = vec2f(p.x, -p.y - 6.0) / 60.0;
    let ahead = vec3f(0.0, sin(PITCH), cos(PITCH));
    let above = vec3f(0.0, cos(PITCH), -sin(PITCH));
    let ray = normalize(ahead + s.x * vec3f(1.0, 0.0, 0.0) + s.y * above);
    // The dome is a ball on a drum of the same radius.
    let b = dot(EYE, ray);
    var far = -b + sqrt(b * b - dot(EYE, EYE) + 1.0);
    var at = EYE + ray * far;
    let is_dome = at.y > 0.0;
    var out = ink(vec3f(0.0));
    if is_dome {
        let rise = asin(clamp(at.y, 0.0, 1.0));
        let turn = atan2(at.x, at.z);
        // Rows that keep the coffers square as they climb.
        let m = log(tan(0.25 * PI + 0.5 * rise));
        let u = turn / (TAU / 28.0);
        let v = (m - 0.15) / (TAU / 28.0);
        let q = vec2f(fract(u + 0.5) - 0.5, fract(v) - 0.5);
        let in_rows = step(0.0, v) * step(v, 7.0);
        let d = max(abs(q.x), abs(q.y));
        // Three steps down into each, lit from above.
        var depth = 0.0;
        var tone = 1.0;
        let is_side = abs(q.x) > abs(q.y);
        for (var i = 0; i < 3; i++) {
            let edge = 0.42 - 0.10 * f32(i);
            depth += smoothstep(edge + 0.006, edge - 0.006, d);
            let slope = smoothstep(0.05, 0.0, abs(d - edge + 0.022));
            let facing = select(select(1.5, 0.35, q.y > 0.0), select(0.62, 0.95, q.x < 0.0), is_side);
            tone = mix(tone, facing, slope * smoothstep(edge + 0.012, edge, d));
        }
        tone = mix(1.0, tone * (1.0 - 0.15 * depth), in_rows);
        out.color = stone(vec2f(turn, m) * 1.4) * tone;
        out.color *= 0.90 + 0.10 * noise(vec2f(u, v) * 6.0);
        out.height = 0.75 - 0.18 * depth * in_rows;
        // A gilded rosette in every one.
        let rose = length(q) - 0.055 * (1.0 + 0.25 * cos(8.0 * atan2(q.y, q.x)));
        let flower = fill(rose * 9.0) * in_rows;
        out = over(out, foil(hex(0xFFDB8A)), flower);
        // Bounced light: bright near the opening, brown towards the drum.
        out.color *= mix(0.20, 0.72, smoothstep(0.0, 1.3, rise));
        // Plain bands above the coffers, then the bronze ring and the sky.
        let away = length(at.xz);
        let ring = abs(away - 0.42);
        out.color *= 1.0 - 0.4 * smoothstep(0.012, 0.0, ring);
        if at.y > 0.5 && away < OPENING + 0.028 {
            out = over(out, foil(hex(0xF0B45A)), 1.0);
        }
        if at.y > 0.5 && away < OPENING {
            let cloud = fbm(at.xz * 7.0 + 3.0, 4);
            out = ink(mix(hex(0x4F9BDD), hex(0xF4F6F4), smoothstep(0.35, 0.7, cloud)));
            out.glow = hex(0xCFE6FF) * 0.12;
        }
        out.color += hex(0xFFE2A8) * 0.35 * exp(-max(away - OPENING, 0.0) / 0.10) * step(OPENING + 0.028, away) * step(0.5, at.y);
    } else {
        let flat = EYE.xz;
        let way = ray.xz;
        let a2 = dot(way, way);
        let b2 = dot(flat, way);
        far = (-b2 + sqrt(b2 * b2 - a2 * (dot(flat, flat) - 1.0))) / a2;
        at = EYE + ray * far;
        let turn = atan2(at.x, at.z);
        let down = -at.y;
        out.color = stone(vec2f(turn * 1.5, down * 2.0)) * 0.42;
        // The cornice, with its row of blocks.
        let block = step(0.35, fract(turn * 26.0));
        out.color *= 1.0 + 0.7 * smoothstep(0.012, 0.0, abs(down - 0.015)) - 0.45 * smoothstep(0.02, 0.0, abs(down - 0.055)) * block;
        out.color *= 1.0 + 0.5 * smoothstep(0.008, 0.0, abs(down - 0.10)) - 0.35 * smoothstep(0.03, 0.0, abs(down - 0.13));
        // Columns before dark bays, with an arch over each.
        let bay = turn / (TAU / 14.0);
        let x = (fract(bay + 0.5) - 0.5) * (TAU / 14.0);
        let below = down - 0.15;
        let arch = length(vec2f(x, max(0.13 - below, 0.0))) - 0.115;
        let niche = smoothstep(0.004, -0.004, arch) * step(0.0, below);
        out.color = mix(out.color, hex(0x2A1408) * (1.0 + 2.0 * smoothstep(0.1, -0.1, x)), niche);
        out.color *= 1.0 + 0.8 * smoothstep(0.008, 0.0, abs(arch - 0.012)) * step(0.0, below);
        let c = (fract(bay) - 0.5) * (TAU / 14.0);
        let shaft = c / 0.055;
        let is_column = smoothstep(1.03, 0.97, abs(shaft)) * step(0.0, below);
        let flute = 0.80 + 0.20 * cos(asin(clamp(shaft, -1.0, 1.0)) * 14.0);
        let round_ = sqrt(max(1.0 - shaft * shaft, 0.0));
        let lit = clamp(0.35 + 0.65 * dot(vec2f(shaft, round_), vec2f(-0.55, 0.83)), 0.1, 1.0);
        out.color = mix(out.color, hex(0xF2C88A) * 0.75 * lit * flute, is_column);
        out.color *= 1.0 + 0.5 * is_column * smoothstep(0.03, 0.0, abs(below - 0.03));
        out.height = 0.4 + 0.3 * is_column * round_;
    }
    // The patch of sun on the stone.
    let warm = sunlit(at, 0.012) * step(at.y, 0.93);
    out.color += out.color * hex(0xFFE9BE) * 2.6 * warm;
    out.glow += hex(0xFFD48A) * 0.22 * warm;
    // Dust in the beam on its way there.
    var beam = 0.0;
    for (var i = 0; i < 40; i++) {
        beam += sunlit(EYE + ray * far * (f32(i) + 0.5) / 40.0, 0.03) * far / 40.0;
    }
    let dust = 0.80 + 0.40 * fbm(p * 0.05 + 2.0, 4);
    out.color += hex(0xFFDFA0) * 3.0 * beam * dust;
    out.glow += hex(0xFFD080) * 0.10 * beam;
    out.rough = max(out.rough, 0.3);

    // A bronze-framed slab of dark marble for the name.
    let into = p.y - FLOOR;
    out.color *= mix(0.55, 1.0, smoothstep(0.0, 6.0, -into));
    let vein = ridged(p * vec2f(0.035, 0.07) + 0.6 * noise(p * 0.1), 5);
    var slab = ink(mix(hex(0x2A150A), hex(0x4A2810), fbm(p * 0.06, 4)));
    slab.color = mix(slab.color, hex(0xB07A40), 0.35 * smoothstep(0.72, 0.92, vein));
    slab.rough = 0.12;
    slab.height = 0.35;
    out = over(out, slab, fill(-into));
    let bronze = foil(hex(0xE9B265));
    out = over(out, bronze, fill(abs(into) - 0.8));
    let bead = length(vec2f((fract(p.x / 2.4) - 0.5) * 2.4, into - 2.3)) - 0.62;
    out = over(out, bronze, fill(bead));
    let trim = hex(0xF1C27A);
    out = dial(out, p, vec2f(-43.0, 11.5), 10.0, 6.6, hex(0x24120A), trim);
    return dial(out, p, vec2f(43.0, 11.5), 10.0, 8.6, hex(0x24120A), trim);
}
