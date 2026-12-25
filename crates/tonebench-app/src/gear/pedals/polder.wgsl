// A thatched windmill on a canal, tulips in bloom and the wide sky of a low country.

const HUB: vec2f = vec2f(0.0, -21.5);
const HORIZON: f32 = 13.0;
const BANK: f32 = 29.0;
const TURN: f32 = 0.42;
const SAIL: f32 = 37.5;

fn put(under: Ink, color: vec3f, amount: f32, height: f32, rough: f32) -> Ink {
    var i = ink(color);
    i.height = height;
    i.rough = rough;
    return over(under, i, amount);
}

// Heaped clouds with bright tops, flat and grey below.
fn heaven(p: vec2f) -> vec3f {
    var c = mix(hex(0x2F78B8), hex(0xA9DAEC), smoothstep(-62.0, 4.0, p.y));
    c = mix(c, hex(0xFFE9C2), smoothstep(-16.0, HORIZON, p.y) * 0.75);
    for (var i = 0; i < 3; i++) {
        let f = f32(i);
        let base = -2.0 - 17.0 * f;
        let q = vec2f(p.x * (0.040 - 0.007 * f) + 5.3 * f + 1.2, (p.y - base) * 0.055);
        let bank = fbm(vec2f(q.x * 0.9, 3.0 * f), 3);
        let puff = fbm(q * 1.7 + 0.5 * fbm(q * 4.0, 3), 6);
        let above = (base - p.y) / 24.0;
        let shape = bank * 1.25 + (puff - 0.5) * 1.1 - abs(above - 0.18) * 1.5 - 0.26;
        let body = smoothstep(0.0, 0.13, shape) * smoothstep(-0.10, 0.03, above + 0.06 * (puff - 0.5));
        let side = puff - fbm((q + vec2f(0.05, -0.06)) * 1.7 + 0.5 * fbm(q * 4.0, 3), 6);
        var white = mix(hex(0x93A9C4), hex(0xFFFDF4), saturate(0.35 + above * 1.5 + side * 3.6));
        white = mix(white, hex(0xFFD9A6), 0.30 * smoothstep(0.35, 0.0, above));
        c = mix(c, white, body * (0.94 - 0.10 * f));
    }
    return c;
}

fn blossom(p: vec2f, near: f32) -> vec3f {
    // Rows run towards a point on the horizon.
    let depth = max(p.y - HORIZON, 0.05);
    let row = (p.x + 7.0) / depth * 1.15;
    let id = floor(row);
    var tones = array(hex(0xE8303A), hex(0xFFC224), hex(0xF46FA0), hex(0xFF7A26), hex(0xF7F0E4), hex(0xA8306E));
    let hue = tones[i32(abs(id * 5.0 + 60.0)) % 6];
    let across = abs(fract(row) - 0.5) * 2.0;
    // Single flowers, larger as they come closer.
    let far = 9.0 / depth;
    let q = vec2f(row * 4.0, far * 6.0 + 0.5 * hash1(id));
    let spot = length((fract(q) - 0.5) * vec2f(1.0, 1.15));
    let h = hash21(floor(q) + id);
    var c = hue * (0.66 + 0.42 * h);
    c = mix(c, hue * 1.25 + 0.06, smoothstep(0.34, 0.12, spot) * near);
    c = mix(c, hex(0x2C6A2E), smoothstep(0.34, 0.50, spot) * 0.75 * near);
    // Green furrows between the beds.
    c = mix(c, hex(0x3F8436) * (0.7 + 0.5 * h), smoothstep(0.76, 0.90, across));
    return c;
}

// One quarter of the sails: distance to wood, and to cloth.
fn sail(q: vec2f) -> vec2f {
    let u = q.x;
    let v = q.y;
    let within = max(8.0 - u, u - SAIL);
    let spar = max(abs(v) - mix(1.0, 0.5, u / SAIL), max(-u, u - SAIL));
    let frame = max(max(-v - 1.8, v - 7.4), within);
    let along = abs(fract((u - 8.0) / 2.95 + 0.5) - 0.5) * 2.95 - 0.20;
    let across = min(abs(v - 7.2), min(abs(v - 4.9), min(abs(v - 2.6), abs(v + 1.6)))) - 0.18;
    let wood = min(spar, max(min(along, across), frame));
    let cloth = max(max(max(0.3 - v, v - 7.0 + 0.35 * sin(u * 1.05)), 9.0 - u), u - SAIL + 5.0);
    return vec2f(wood, cloth);
}

fn sails(p: vec2f) -> vec3f {
    var best = vec3f(99.0, 99.0, 0.0);
    for (var i = 0; i < 4; i++) {
        let q = rot(-(TURN + f32(i) * PI * 0.5)) * (p - HUB);
        let d = sail(q);
        if min(d.x, d.y) < min(best.x, best.y) {
            best = vec3f(d, q.x);
        }
    }
    return best;
}

fn mill(under: Ink, p: vec2f) -> Ink {
    var out = under;
    // The brick foot, with a door and windows.
    let foot = 15.6 + 0.10 * (p.y - 8.0);
    let brick_d = max(abs(p.x) - foot, max(8.0 - p.y, p.y - 25.0));
    let v = p.x / foot;
    let round_ = sqrt(max(1.0 - v * v, 0.0));
    let light = 0.40 + 0.60 * smoothstep(-1.0, 0.75, v) * (0.55 + 0.45 * round_);
    let line_ = floor(p.y / 0.95);
    let stone = vec2f(p.x / 2.1 + 0.5 * line_, p.y / 0.95);
    let joint = max(smoothstep(0.40, 0.48, abs(fract(stone.x) - 0.5)), smoothstep(0.34, 0.46, abs(fract(stone.y) - 0.5)));
    var brick = mix(hex(0x8E3E28), hex(0xC96A44), hash21(floor(stone)));
    brick = mix(brick, hex(0xD8BFA4), joint * 0.55) * light;
    out = put(out, brick, fill(brick_d), 0.55 + 0.2 * round_ - 0.06 * joint, 0.7);
    let door = max(abs(p.x) - 2.9, max(13.6 - 0.9 * sqrt(max(1.0 - p.x * p.x / 8.4, 0.0)) - p.y, p.y - 25.0));
    out = put(out, hex(0xFFF7E6), fill(door - 0.6), 0.72, 0.4);
    let plank = 0.82 + 0.18 * smoothstep(0.05, 0.12, abs(fract(p.x * 0.8) - 0.5));
    out = put(out, hex(0x1F6A46) * plank, fill(door), 0.68, 0.4);
    for (var i = -1; i <= 1; i += 2) {
        let w = box(p - vec2f(9.4 * f32(i), 17.4), vec2f(1.7, 2.3), 0.1);
        out = put(out, hex(0xFFF7E6), fill(w - 0.55), 0.70, 0.4);
        out = put(out, mix(hex(0x20384E), hex(0x9CC8E0), smoothstep(1.5, -1.5, p.x - 9.4 * f32(i) + p.y - 17.0)), fill(w), 0.6, 0.1);
        let bars = min(abs(p.x - 9.4 * f32(i)), abs(p.y - 17.4)) - 0.16;
        out = put(out, hex(0xFFF7E6), fill(max(bars, w)), 0.7, 0.4);
    }

    // The smock, eight-sided and thatched.
    let t = (p.y + 17.0) / 25.0;
    let half = mix(8.6, 14.0, t) - 0.5 * sin(t * PI);
    let smock = max(abs(p.x) - half, max(-17.0 - p.y, p.y - 8.0));
    let u = p.x / half;
    let facet = select(select(0.98, 0.78, u < 0.40), 0.46, u < -0.40);
    let edge = min(abs(u - 0.40), abs(u + 0.40)) * half;
    let straw = fbm(vec2f(p.x * 3.4 / (0.6 + 0.4 * t), p.y * 0.42), 4);
    let layer = fract(p.y / 3.3 + 0.14 * noise(vec2f(p.x * 1.5, 2.0)));
    var thatch = mix(hex(0x5C4326), hex(0xD2AB6C), straw * 0.75 + 0.22) * facet;
    thatch *= 0.80 + 0.26 * layer;
    thatch += hex(0xFFE0A0) * 0.13 * smoothstep(0.7, 0.0, edge) * step(-0.2, u);
    out = put(out, thatch, fill(smock), 0.60 + 0.14 * straw + 0.10 * layer, 0.85);
    let hatch = box(p - vec2f(0.0, 2.2), vec2f(1.5, 2.0), 0.2);
    out = put(out, hex(0xFFF7E6), fill(hatch - 0.5), 0.80, 0.4);
    out = put(out, mix(hex(0x20384E), hex(0x86B4D0), smoothstep(1.0, -1.0, p.x + p.y - 2.4)), fill(hatch), 0.6, 0.1);
    out = put(out, hex(0xFFF7E6), fill(max(min(abs(p.x), abs(p.y - 2.2)) - 0.15, hatch)), 0.75, 0.4);

    // The gallery around it, on struts.
    let strut = max(abs(abs(p.x) - 14.8 - 0.62 * (12.0 - p.y)) - 0.42, max(8.0 - p.y, p.y - 13.5));
    out = put(out, hex(0x6A4426), fill(strut), 0.7, 0.6);
    let under_floor = fill(max(abs(p.x) - 16.0, max(8.0 - p.y, p.y - 11.0)));
    out.color *= mix(1.0, 0.62, under_floor * smoothstep(11.0, 8.4, p.y));
    let rail = max(abs(p.x) - 19.5, min(abs(p.y - 4.2) - 0.30, abs(p.y - 6.0) - 0.18));
    let post = max(abs(fract(p.x / 3.0) - 0.5) * 3.0 - 0.26, max(abs(p.x) - 19.7, max(3.9 - p.y, p.y - 8.0)));
    let from_left = smoothstep(-18.0, 10.0, p.x);
    out = put(out, hex(0xFFFAEC) * (0.72 + 0.28 * from_left), fill(min(rail, post)), 0.85, 0.4);
    let floor_ = max(abs(p.x) - 19.9, abs(p.y - 8.4) - 0.6);
    out = put(out, hex(0x9A6A3C) * (0.65 + 0.35 * from_left), fill(floor_), 0.88, 0.5);

    // The cap, like an upturned boat.
    let c = p - vec2f(0.0, -15.6);
    let cap = max((length(c / vec2f(11.6, 14.5)) - 1.0) * 11.6, c.y);
    let ribs = 0.5 + 0.5 * cos(atan2(c.x, 5.0 - c.y) * 26.0);
    let tar = mix(hex(0x17402F), hex(0x4F9A6E), saturate(0.45 + 0.055 * c.x - 0.02 * c.y)) * (0.80 + 0.22 * ribs);
    out = put(out, tar, fill(cap), 0.75 + 0.05 * ribs, 0.45);
    let brim = box(c, vec2f(12.4, 0.9), 0.5);
    return put(out, hex(0xFFF7E6) * (0.70 + 0.30 * smoothstep(-12.0, 8.0, c.x)), fill(brim), 0.86, 0.4);
}

fn land(p: vec2f) -> Ink {
    var out = ink(heaven(p));
    out.glow = out.color * 0.10;
    out.height = 0.04;
    out.rough = 0.6;
    // What stands on the horizon: poplars, a village with its church, other mills.
    let grove = fbm(vec2f(p.x * 0.30, 1.0), 4);
    let trees = HORIZON - 1.0 - 5.5 * max(grove - 0.40, 0.0) * 2.4;
    out = put(out, mix(hex(0x6E9A96), hex(0x8FB6A8), noise(p * 1.4)), fill(trees - p.y), 0.08, 0.8);
    let s = p - vec2f(-36.0, HORIZON);
    var church = max(abs(s.x) - 1.3, max(-8.0 - s.y, s.y));
    church = min(church, max(abs(s.x) - 1.5 * saturate((s.y + 14.5) / 6.5), max(-14.5 - s.y, s.y + 8.0)));
    church = min(church, max(abs(s.x - 4.3) - 3.2 + max(0.0, -3.0 - s.y), max(-5.6 - s.y, s.y)));
    out = put(out, mix(hex(0x8A8898), hex(0xD4B49C), smoothstep(-1.5, 5.0, s.x)), fill(church), 0.10, 0.7);
    for (var i = 0; i < 2; i++) {
        let q = (p - vec2f(33.0 + 9.5 * f32(i), HORIZON)) / (1.0 - 0.3 * f32(i));
        var far = max(abs(q.x) - 0.9 + 0.12 * q.y, max(-6.6 - q.y, q.y));
        let k = rot(0.5 + 0.7 * f32(i)) * (q - vec2f(0.0, -6.4));
        far = min(far, max(min(abs(k.x), abs(k.y)) - 0.24, max(abs(k.x), abs(k.y)) - 4.6));
        out = put(out, hex(0x7E9AA4), fill(far), 0.10, 0.7);
    }

    let ground = p.y - HORIZON;
    let sun = smoothstep(-50.0, 40.0, p.x);
    var field = blossom(p, smoothstep(2.0, 6.0, ground));
    field = mix(field, hex(0xE8C8A0), 0.55 * exp(-max(ground, 0.0) * 0.55));
    field *= 0.78 + 0.32 * sun;
    out = put(out, field, fill(-ground), 0.14 + 0.05 * noise(p * 1.5), 0.8);
    // Grass where the mill stands, and along the bank.
    let mound = 21.5 + 0.0022 * p.x * p.x + 0.8 * fbm(vec2f(p.x * 0.4, 3.0), 3);
    let blades = fbm(vec2f(p.x * 2.6, p.y * 0.55), 4);
    var grass = mix(hex(0x2F6A26), hex(0xB6D65A), blades * 0.85 + 0.12 * sun) * (0.80 + 0.25 * sun);
    let dark = (p - vec2f(-9.0, 25.0)) / vec2f(15.0, 2.0);
    grass *= 1.0 - 0.45 * exp(-dot(dark, dark));
    out = put(out, grass, fill(mound - p.y), 0.22 + 0.10 * blades, 0.8);

    // The sails throw their shade on the mill.
    out = mill(out, p);
    let shade = sails(p - vec2f(-1.6, 2.2));
    let on_mill = fill(max(abs(p.x) - 13.0, max(-30.0 - p.y, p.y - 8.0)));
    out.color *= 1.0 - 0.38 * on_mill * smoothstep(0.5, -0.5, min(shade.x, shade.y));

    let d = sails(p);
    let weave = 0.95 + 0.05 * sin(p.x * 9.0) * sin(p.y * 9.0);
    let billow = 0.80 + 0.20 * cos(d.z * 1.05);
    out = put(out, mix(hex(0xC77A48), hex(0xFFE9CC), billow) * weave, 0.93 * fill(d.y), 0.90, 0.75);
    return put(out, mix(hex(0x5A2E16), hex(0xB87440), 0.5 + 0.5 * noise(p * vec2f(1.0, 3.0))), fill(d.x), 0.96, 0.45);
}

fn paint(p: vec2f) -> Ink {
    var out: Ink;
    if p.y < BANK {
        out = land(p);
    } else {
        // The canal, almost still.
        let depth = p.y - BANK;
        let wave = fbm(vec2f(p.x * 0.055, p.y * 0.85), 5) - 0.5;
        let fine = noise(vec2f(p.x * 0.28, p.y * 2.6)) - 0.5;
        let q = vec2f(p.x + (6.0 * wave + 1.8 * fine) * (0.15 + 0.045 * depth), BANK - 0.2 - depth * 1.55);
        let seen = land(q);
        var c = seen.color * mix(vec3f(0.74, 0.82, 0.86), vec3f(0.30, 0.42, 0.52), smoothstep(0.0, 26.0, depth));
        c *= 0.86 + 0.8 * wave;
        c += hex(0xCFEAF4) * smoothstep(0.24, 0.42, wave + 0.35 * fine) * 0.28;
        out = ink(c);
        out.height = 0.12 + 0.25 * (wave + 0.5);
        out.rough = 0.15;
        out.color *= mix(0.45, 1.0, smoothstep(0.0, 1.6, depth));
    }
    // Reeds in the foreground.
    for (var i = 0; i < 26; i++) {
        let h = hash22(vec2f(f32(i), 9.0));
        let side = select(-1.0, 1.0, (i & 1) == 0);
        let foot = vec2f(side * (50.0 - 13.0 * h.x * h.x), 38.0 + 3.0 * h.y);
        let tall = 11.0 + 9.0 * hash1(f32(i) + 3.0);
        let up = (foot.y - p.y) / tall;
        if up < 0.0 || up > 1.0 {
            continue;
        }
        let bend = -side * (0.5 + 2.6 * h.y) * up * up;
        let x = p.x - foot.x - bend;
        let green = mix(hex(0x23502A), hex(0xA9B84C), up * (0.4 + 0.6 * h.x));
        out = put(out, green, fill(abs(x) - 0.42 * (1.0 - up)), 0.5, 0.6);
        if h.x > 0.45 {
            let tip = max(abs(x) - 0.62, abs(up - 0.84) * tall - 1.6);
            out = put(out, mix(hex(0x3A2010), hex(0x9A5E30), 0.5 + 0.6 * x), fill(tip), 0.62, 0.7);
        }
    }
    // Lapwings.
    for (var i = 0; i < 4; i++) {
        let h = hash22(vec2f(f32(i), 31.0));
        let q = (p - vec2f(-43.0 + 7.0 * f32(i), -12.0 + 9.0 * h.y)) / (0.5 + 0.3 * h.x);
        let wing = abs(q.y + 1.3 * sin(min(abs(q.x), 3.4) * 0.92) - 0.1 * abs(q.x)) - 0.36 * (1.0 - abs(q.x) / 3.5);
        out = put(out, hex(0x26364A), fill(wing) * step(abs(q.x), 3.4), 0.3, 0.6);
    }

    // The scale on the hub, of iron and brass.
    let s = p - HUB;
    let l = length(s);
    out.color *= mix(0.45, 1.0, smoothstep(12.5, 15.5, length(s - vec2f(-0.6, 1.2))));
    out.glow *= smoothstep(12.5, 15.5, l);
    var brass = ink(mix(hex(0xFFDF98), hex(0xA0661E), saturate(0.5 - 0.05 * (s.x - s.y))));
    brass.foil = 0.8;
    brass.height = 0.98;
    brass.rough = 0.25;
    out = over(out, brass, fill(l - 13.2));
    out = put(out, hex(0x16303F), fill(l - 12.5), 0.6, 0.45);
    let t = atan2(s.x, -s.y) / (PI / 12.0);
    let m = round(t);
    let long = select(0.38, 0.75, (i32(abs(m)) & 1) == 0);
    let tick_ = max(abs(t - m) * PI / 12.0 * l - 0.17, abs(l - 11.9 + long) - long);
    out = put(out, hex(0xFFF6E0), fill(tick_) * step(abs(m), 10.1) * step(10.0, l), 0.7, 0.4);
    let plate = box(s - vec2f(0.0, 14.3), vec2f(8.6, 2.5), 2.5);
    out = over(out, brass, fill(plate - 0.6));
    out = put(out, hex(0x16303F), fill(plate), 0.7, 0.45);

    // Deeper water under the name.
    let name = box(p - vec2f(-16.0, 45.5), vec2f(21.0, 4.0), 4.0);
    let calm = 1.0 - smoothstep(0.0, 13.0, name);
    out.color = mix(out.color, hex(0x0D3148), 0.62 * calm);
    return out;
}
