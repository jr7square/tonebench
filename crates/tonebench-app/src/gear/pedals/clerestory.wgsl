// A tall window of stained glass in a stone wall: the sun over mountains, a river and
// fields. The light behind it colours the wall below.

const SUN: vec2f = vec2f(4.0, -26.0);
const SILL: f32 = 31.0;
const SPRING: f32 = -24.0;
const WIDE: f32 = 24.5;

// Distance to a pointed arch of half width `w`.
fn arch(p: vec2f, w: f32) -> f32 {
    let q = vec2f(abs(p.x), p.y - SPRING);
    let below = max(q.x - w, p.y - SILL - (w - WIDE));
    // Two circles whose middles are inside the opening.
    let c = 0.42 * WIDE;
    let above = length(q + vec2f(c, 0.0)) - w - c;
    return select(below, max(above, q.x - w), q.y < 0.0);
}

// Pieces of glass: distance to the lead around them, and a number for each.
fn shards(p: vec2f, size: vec2f, seed: f32) -> vec3f {
    let q = p / size;
    let i = floor(q);
    var best = vec2f(9.0);
    var id = vec2f(0.0);
    var at = vec2f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2f(f32(x), f32(y));
            let s = c + 0.15 + 0.7 * hash22(c + seed);
            let d = distance(q, s);
            if d < best.x {
                best = vec2f(d, best.x);
                id = c;
                at = s;
            } else if d < best.y {
                best.y = d;
            }
        }
    }
    var edge = 9.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let c = id + vec2f(f32(x), f32(y));
            let s = c + 0.15 + 0.7 * hash22(c + seed);
            let apart = s - at;
            if dot(apart, apart) > 0.0001 {
                let across = normalize(apart);
                edge = min(edge, dot(0.5 * (at + s) - q, across) / length(across / size));
            }
        }
    }
    return vec3f(edge, hash21(id + seed + 3.0), at.y * size.y);
}

struct Pane {
    color: vec3f,
    lead: f32,
}

fn landscape(p: vec2f) -> Pane {
    var out: Pane;
    // Sky: rays around the sun, cut by rings.
    let s = p - SUN;
    let r = length(s);
    let a = atan2(s.y, s.x);
    let ring = floor((r - 7.0) / 7.5);
    let inner = 7.0 + 7.5 * ring;
    let count = select(16.0, 24.0, ring > 0.5);
    let turn = a / TAU * count + 0.5 * ring;
    let ray = abs(fract(turn) - 0.5);
    let key = hash21(vec2f(floor(turn) + 60.0 * step(turn, 0.0) * 0.0, ring + 5.0));
    let far = saturate((r - 7.0) / 34.0);
    var sky = mix(hex(0xFFC23C), hex(0xFF8A3C), smoothstep(0.0, 0.22, far));
    sky = mix(sky, hex(0xE8607A), smoothstep(0.18, 0.42, far));
    sky = mix(sky, hex(0x4A72D8), smoothstep(0.40, 0.72, far));
    sky = mix(sky, hex(0x1C3FA8), smoothstep(0.70, 1.1, far));
    out.color = sky * (0.72 + 0.6 * key);
    out.lead = min((0.5 - ray) * TAU / count * r, min(r - inner, inner + 7.5 - r));
    if r < 7.0 {
        let petal = abs(fract(a / TAU * 8.0) - 0.5);
        out.color = select(hex(0xFFD85A), hex(0xFFF3B8), r < 3.4) * (0.92 + 0.16 * step(0.25, petal));
        out.lead = min(7.0 - r, abs(r - 3.4));
        if r > 3.4 {
            out.lead = min(out.lead, (0.5 - petal) * TAU / 8.0 * r);
        }
    }

    // Mountains in three planes, with snow on the highest.
    let peak1 = min(abs(p.x + 10.0) * 0.95 - 12.0, abs(p.x - 17.0) * 0.8 - 7.0);
    let far1 = p.y - peak1 - 1.5;
    if far1 > 0.0 {
        let c = shards(p, vec2f(5.0, 6.5), 4.0);
        let snow = c.z < peak1 + 9.0 && c.z < -3.0;
        let lit = step(0.0, p.x - select(17.0, -10.0, p.x < 5.0));
        let rock = mix(hex(0x43409C), hex(0x9A6AC8), 0.3 + 0.7 * lit);
        out.color = select(rock, mix(hex(0xA9C4F2), hex(0xFFF2E0), lit), snow) * (0.75 + 0.5 * c.y);
        out.lead = min(c.x, far1 * 0.72);
        out.lead = min(out.lead, abs(p.x - select(17.0, -10.0, p.x < 5.0)));
    } else {
        out.lead = min(out.lead, -far1 * 0.72);
    }
    let hills = 7.0 - 4.0 * sin(p.x * 0.10 + 0.9) + 0.05 * p.x;
    let near1 = p.y - hills;
    if near1 > 0.0 {
        let c = shards(p, vec2f(6.0, 5.0), 21.0);
        out.color = mix(hex(0x0E6A5C), hex(0x2FA86A), c.y) * 1.05;
        out.lead = min(c.x, near1 * 0.93);
    } else {
        out.lead = min(out.lead, -near1 * 0.93);
    }
    let fields = 15.0 + 3.0 * sin(p.x * 0.12 - 1.4);
    let near2 = p.y - fields;
    if near2 > 0.0 {
        let c = shards(p, vec2f(7.0, 4.6), 33.0);
        out.color = mix(hex(0x6FA82A), hex(0xE8C83A), c.y * c.y);
        out.lead = min(c.x, near2 * 0.95);
    } else {
        out.lead = min(out.lead, -near2 * 0.95);
    }
    // The river comes out of the hills and widens towards us.
    let t = saturate((p.y - 9.0) / (SILL - 9.0));
    if p.y > 9.0 {
        let middle = 5.0 - 13.0 * t + 6.0 * sin(t * 5.2);
        let half = 1.0 + 9.5 * t * t + 1.5 * t;
        let bank = abs(p.x - middle) - half;
        if bank < 0.0 {
            let c = shards(p + vec2f(1.5 * sin(p.y), 0.0), vec2f(8.5, 2.6), 51.0);
            out.color = mix(hex(0x1D74D0), hex(0x86E0F4), c.y);
            out.color = mix(out.color, hex(0xFFD27A), step(0.80, c.y));
            out.lead = min(c.x, -bank * 0.75);
        } else {
            out.lead = min(out.lead, bank * 0.75);
        }
    }
    // A cypress on the left and a round tree on the right.
    let cy = vec2f((p.x + 17.5) / 3.3, (p.y - 9.0) / 14.0);
    let slim = (length(cy) - 1.0) * length(cy) / max(length(cy / vec2f(3.3, 14.0)), 0.01);
    let tree = p - vec2f(17.0, 8.0);
    let round_ = length(tree * vec2f(1.0, 0.92)) - 6.6;
    let trunk = max(abs(p.x - 17.0) - 0.9, abs(p.y - 18.0) - 4.6);
    if trunk < 0.0 {
        out.color = hex(0x8A4A22);
        out.lead = -trunk;
    } else {
        out.lead = min(out.lead, trunk);
    }
    let crown = min(slim, round_);
    if crown < 0.0 {
        let c = shards(p, vec2f(3.6, 4.0), 71.0);
        out.color = mix(hex(0x0F7A3A), hex(0x7CCB3E), c.y);
        out.color = select(out.color, mix(hex(0xE0702A), hex(0xF7B63A), c.y), round_ < 0.0);
        out.lead = min(c.x, -crown);
    } else {
        out.lead = min(out.lead, crown);
    }
    return out;
}

fn masonry(p: vec2f) -> Ink {
    let course = 9.0;
    let y = p.y + 4.0;
    let row = floor(y / course);
    let wide = 17.0;
    let x = p.x / wide + 0.5 * (row - 2.0 * floor(row * 0.5)) + 0.2 * hash1(row + 4.0);
    let h = hash21(vec2f(floor(x), row + 30.0));
    let q = vec2f((fract(x) - 0.5) * wide, (fract(y / course) - 0.5) * course);
    let edge = box(q, 0.5 * vec2f(wide, course) - 0.35, 0.8) + 0.5 * (fbm(p * 0.8, 3) - 0.5);
    let grain = fbm(p * 1.1, 5);
    let pits = smoothstep(0.62, 0.8, noise(p * 2.6));
    var i = ink(mix(hex(0x6E675E), hex(0xA0947F), 0.25 + 0.5 * h) * (0.55 + 0.75 * grain) * (1.0 - 0.3 * pits));
    i.color *= mix(0.40, 1.0, smoothstep(0.3, -0.7, edge));
    i.height = 0.30 + 0.35 * smoothstep(0.4, -1.0, edge) + 0.15 * (grain - 0.5) - 0.08 * pits;
    i.rough = 0.92;
    return i;
}

fn paint(p: vec2f) -> Ink {
    var out = masonry(p);
    let d = arch(p, WIDE);
    // Light falls from above; corners stay dark.
    out.color *= mix(1.0, 0.55, smoothstep(30.0, 78.0, length(p * vec2f(1.0, 0.85))));

    // The coloured light on the wall below: a soft, stretched picture of the window.
    let drop = p.y - SILL;
    if drop > 0.0 {
        let at = vec2f(p.x * 0.80 + 0.10 * drop, SILL - 3.0 - drop * 1.7);
        var thrown = vec3f(0.0);
        for (var k = 0; k < 12; k++) {
            let h = hash22(vec2f(f32(k), 3.0)) - 0.5;
            let q = at + h * (4.0 + 0.25 * drop);
            thrown += landscape(q).color * step(arch(q, WIDE), 0.0);
        }
        thrown /= 12.0;
        let fade = exp(-drop * 0.035) * smoothstep(0.0, 4.0, drop);
        out.color += thrown * fade * 0.16;
        out.glow = thrown * fade * 0.05;
    }

    // Moulded frame: three steps of paler stone.
    let frame = d - 5.2;
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, arch(p - vec2f(1.0, 1.8), WIDE) - 5.2));
    let a = atan2(p.x, SPRING - p.y);
    let along = select(p.y / 7.0, a * 4.2, p.y < SPRING);
    let joint = abs(fract(along) - 0.5);
    let tone = 0.80 + 0.28 * hash21(vec2f(floor(along), sign(p.x) + 3.0));
    let profile = 0.5 + 0.5 * cos((d - 0.6) * TAU / 2.3);
    var lime = ink(mix(hex(0x7D6F5A), hex(0xD8C7A2), 0.35 + 0.65 * profile) * tone * (0.7 + 0.5 * fbm(p * 1.3 + 7.0, 4)));
    lime.color *= mix(0.55, 1.0, smoothstep(0.0, 0.035, 0.5 - joint));
    lime.height = 0.55 + 0.4 * profile;
    lime.rough = 0.8;
    out = over(out, lime, fill(frame));
    // A sill that slopes outwards.
    let sill = box(p - vec2f(0.0, SILL + 3.6), vec2f(WIDE + 7.5, 2.0), 0.6);
    lime.color = hex(0xCDBB95) * (0.65 + 0.5 * fbm(p * 1.2, 4)) * mix(1.15, 0.6, smoothstep(SILL + 1.8, SILL + 5.6, p.y));
    lime.height = 0.95;
    out.color *= mix(0.5, 1.0, smoothstep(0.0, 3.0, box(p - vec2f(0.6, SILL + 5.0), vec2f(WIDE + 7.5, 2.0), 0.6)));
    out = over(out, lime, fill(sill));

    // Glass.
    if d < 0.0 {
        let pane = landscape(p);
        let wave = fbm(p * 0.7 + 3.0, 4);
        let bubbles = smoothstep(0.30, 0.12, cells(p * 0.85).x);
        let streak = fbm(vec2f(p.x * 0.5 + p.y * 0.2, p.y * 0.12) + 9.0, 4);
        var glass = ink(pane.color * (0.62 + 0.45 * wave + 0.30 * streak) + 0.10 * bubbles * pane.color);
        // Brighter in the middle, where the sun is behind it.
        let sun = exp(-length(p - SUN) * 0.045);
        glass.color *= 0.62 + 0.75 * sun;
        // Dark towards the lead.
        glass.color *= mix(0.50, 1.0, smoothstep(0.1, 1.1, pane.lead));
        glass.glow = glass.color * (0.34 + 0.30 * sun);
        glass.rough = 0.12;
        glass.height = 0.30 + 0.12 * wave + 0.1 * smoothstep(0.2, 1.4, pane.lead);
        out = glass;
        var lead = ink(hex(0x24262B));
        lead.rough = 0.35;
        lead.height = 0.62;
        out = over(out, lead, fill(min(pane.lead, -d) - 0.30));
        // Iron bars that hold the lead.
        let bar = abs(abs(p.y - 4.0) - 13.5) - 0.32;
        out = over(out, lead, fill(bar) * 0.85);
        // Shadow of the frame.
        out.color *= mix(0.45, 1.0, smoothstep(0.0, 2.6, -arch(p - vec2f(0.6, 1.2), WIDE)));
    }

    // Rings and labels for the controls.
    let places = array(vec4f(-41.0, -31.5, 8.0, 6.6), vec4f(41.0, -31.5, 8.0, 9.0), vec4f(-40.2, 3.5, 7.0, 10.9), vec4f(40.2, 3.5, 7.0, 12.7));
    for (var i = 0; i < 4; i++) {
        let c = places[i];
        let q = p - c.xy;
        let r = length(q);
        let label = box(q - vec2f(0.0, c.z + 4.8), vec2f(c.w, 2.5), 0.5);
        let disc = min(r - c.z - 2.4, label);
        out.color *= mix(0.45, 1.0, smoothstep(0.0, 3.0, min(length(q - vec2f(0.6, 1.2)) - c.z - 2.4, label)));
        var slate = ink(hex(0x1B2030) * (0.8 + 0.5 * fbm(p * 0.9, 4)));
        slate.height = 0.62;
        slate.rough = 0.4;
        out = over(out, slate, fill(disc));
        var gold = ink(hex(0xE9C77E));
        gold.foil = 1.0;
        gold.rough = 0.25;
        gold.height = 0.85;
        out = over(out, gold, line(disc, 0.5));
        let turn = atan2(q.x, -q.y) / (PI / 6.0);
        let off = abs(turn - round(turn)) * (PI / 6.0) * r;
        out = over(out, gold, fill(max(off - 0.16, abs(r - c.z - 1.3) - 0.5)) * step(abs(round(turn)), 5.1));
    }
    // A quiet place for the name.
    let name = box(p - vec2f(-15.0, 46.8), vec2f(30.0, 6.0), 6.0);
    out.color *= mix(0.30, 1.0, smoothstep(-4.0, 6.0, name));
    out.height = mix(0.3, out.height, smoothstep(-3.0, 5.0, name));
    return out;
}
