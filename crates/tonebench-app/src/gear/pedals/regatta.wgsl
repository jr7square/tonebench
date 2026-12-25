// A yacht running before the wind with her spinnaker set, and her copy a few
// lengths behind.

const HORIZON: f32 = 6.0;
const NAVY: u32 = 0x17386Bu;
const RED: u32 = 0xD8402Fu;
const CREAM: u32 = 0xFFF6E4u;

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.8;
    return out;
}

// Heaped clouds: round tops over a flat foot at `y0`.
fn heap(p: vec2f, middle: vec2f, size: vec2f, seed: f32) -> vec2f {
    var d = 99.0;
    var lit = 0.0;
    for (var i = 0; i < 9; i++) {
        let t = f32(i) / 8.0;
        let bell = sin(PI * mix(0.12, 0.88, t));
        let c = middle + vec2f((t - 0.5) * size.x, -bell * size.y * mix(0.5, 1.0, hash1(seed + f32(i))));
        let r = size.y * mix(0.42, 0.62, hash1(seed + f32(i) + 20.0)) * (0.55 + 0.45 * bell);
        let puff = distance(p, c) - r + 0.9 * (noise(p * 0.9 + seed) - 0.5);
        if puff < d {
            d = puff;
            // Lit from the upper left.
            lit = 0.5 - 0.5 * dot((p - c) / r, vec2f(0.6, 0.8));
        }
    }
    return vec2f(max(d, p.y - middle.y), lit);
}

// The hull, sails and rig of a yacht around her mast's foot, 60 mm tall.
fn yacht(under: Ink, at: vec2f, haze: f32) -> Ink {
    var out = under;
    // She heels a little.
    let p = rot(-0.045) * at;
    let air = hex(0xCBE3F0);

    // Mainsail, to the right of the mast.
    let t = clamp((p.y + 58.0) / 54.0, 0.0, 1.0);
    let leech = 0.6 + 17.5 * pow(t, 0.92) + 3.2 * sin(PI * t);
    let main_d = max(max(0.7 - p.x, p.x - leech), max(-58.0 - p.y, p.y + 4.0 + 0.03 * p.x)) * 0.95;
    let across = clamp((p.x - 0.7) / max(leech, 0.1), 0.0, 1.0);
    var cloth = ink(mix(hex(0xFFFDF4), hex(0xB9C9DC), smoothstep(0.1, 1.0, across)));
    // Seams of the panels, and battens.
    let panel = (p.y + 0.35 * p.x) / 6.2;
    cloth.color *= 1.0 - 0.13 * line((panel - round(panel)) * 6.2, 0.28);
    cloth.color *= 1.0 - 0.07 * smoothstep(0.0, 0.5, fract(panel));
    cloth.height = 0.55 + 0.25 * sin(PI * across);
    cloth.color = mix(cloth.color, hex(NAVY), 0.9 * fill(abs(p.y + 38.0 + 0.35 * p.x) - 0.9));
    out = over(out, cloth, fill(main_d));

    // Spinnaker, to the left: narrow at the head, full below, drawn up again
    // at its foot.
    let s = clamp((p.y + 55.0) / 55.0, 0.0, 1.0);
    let belly = sin(PI * pow(s, 1.35) * 0.80);
    let luff = -1.0 - 30.0 * belly * (0.82 + 0.18 * s) - 3.0 * s;
    let inner = -1.6 - 4.5 * sin(PI * s) * s;
    let foot = -3.5 - 5.0 * sin(PI * clamp((p.x + 23.0) / 20.0, 0.0, 1.0));
    let sail = max(max(luff - p.x, p.x - inner), max(-55.0 - p.y, p.y - foot)) * 0.8;
    let u = clamp((p.x - luff) / max(inner - luff, 0.1), 0.0, 1.0);
    let head = p - vec2f(-1.2, -56.0);
    let gore = floor(u * 7.0);
    var dye = select(hex(CREAM), hex(RED), abs(gore - 2.0 * floor(gore / 2.0)) < 0.5);
    // A navy band around the belly with the same gores reversed below it.
    let band = p.y + 21.0 - 7.0 * pow(2.0 * u - 1.0, 2.0);
    if band > 0.0 { dye = select(hex(RED), hex(CREAM), abs(gore - 2.0 * floor(gore / 2.0)) < 0.5); }
    if abs(band) < 3.6 { dye = hex(NAVY); }
    if abs(band) > 3.6 && abs(band) < 4.7 { dye = hex(0xF2B441); }
    let round = 2.0 * u - 1.0;
    let light = 0.42 + 0.62 * sqrt(max(1.0 - pow(round + 0.28, 2.0) * 0.62, 0.0)) + 0.10 * sin(u * 7.0 * TAU + 1.0) * 0.5;
    var silk = ink(dye * light);
    silk.color += hex(0xFFE2B0) * 0.13 * smoothstep(0.5, 0.0, abs(u - 0.3)) * smoothstep(0.1, 0.5, s);
    silk.color *= 1.0 - 0.25 * line((u * 7.0 - round_to(u * 7.0)) * (inner - luff) / 7.0, 0.25);
    silk.height = 0.45 + 0.5 * sqrt(max(1.0 - round * round, 0.0));
    silk.rough = 0.28;
    out = over(out, silk, fill(sail));
    out = over(out, foil(hex(0xFFE9C0)), line(sail, 0.35) * 0.8 * step(length(head), 80.0) * (1.0 - haze));

    // Sheets, boom, mast and stays.
    let rope = min(segment(p, vec2f(-22.5, -4.0), vec2f(-3.0, 4.0)), segment(p, vec2f(-9.0, -5.0), vec2f(8.0, 3.5)));
    out = over(out, ink(hex(0x4B3A2C)), line(rope, 0.3));
    out = over(out, ink(hex(0x5A3B22)), fill(segment(p, vec2f(-22.0, -4.0), vec2f(0.0, -2.5)) - 0.42));
    out = over(out, foil(hex(0xE9C98E)), fill(segment(p, vec2f(0.0, -3.0), vec2f(20.5, -3.4)) - 0.6));
    out = over(out, foil(hex(0xF2DDB2)), fill(segment(p, vec2f(0.0, -60.0), vec2f(0.0, 4.0)) - mix(0.4, 0.75, t)));
    out = over(out, foil(hex(0xDDE6EE)), line(segment(p, vec2f(0.0, -59.0), vec2f(24.0, 2.5)), 0.18));

    // Hull: a long bow to the left, a counter at the stern.
    let along = (p.x + 1.0) / 25.0;
    let sheer = 2.6 - 1.7 * along * along + 0.5 * along;
    let keel = 9.4 - 5.6 * pow(abs(along - 0.12), 2.4) / pow(1.12, 2.4);
    let hull = max(max(sheer - p.y, p.y - keel) * 0.9, abs(p.x + 1.0) - 25.0);
    var wood = ink(mix(hex(0x2A5796), hex(0x0E2347), smoothstep(sheer, keel, p.y)));
    wood.color = mix(wood.color, hex(RED), fill(6.9 - p.y));
    wood.color = mix(wood.color, hex(CREAM), line(p.y - 6.7, 0.5));
    wood.rough = 0.15;
    wood.height = 0.7 - 0.3 * smoothstep(sheer, keel, p.y);
    out = over(out, wood, fill(hull));
    out = over(out, foil(hex(0xF3C46A)), line(p.y - sheer - 0.7, 0.35) * fill(hull));
    // Deckhouse and crew.
    let house = box(p - vec2f(6.0, 1.6), vec2f(5.2, 1.2), 0.6);
    out = over(out, ink(hex(0xF7EFDF)), fill(max(house, p.y - sheer)));
    for (var i = 0; i < 3; i++) {
        let c = p - vec2f(13.0 + 2.6 * f32(i), 0.6 + 0.35 * f32(i));
        out = over(out, ink(select(hex(0xF2B441), hex(0xFFF6E4), i == 1)), fill(box(c, vec2f(0.75, 1.5), 0.7)));
        out = over(out, ink(hex(0x7A4A32)), fill(length(c + vec2f(0.0, 2.1)) - 0.62));
    }
    let any = max(out.cover, 0.0);
    out.color = mix(out.color, air, haze * step(0.5, any));
    return out;
}

fn round_to(x: f32) -> f32 {
    return floor(x + 0.5);
}

// Crest of wave `n`, counted from the horizon.
fn crest(x: f32, n: f32) -> f32 {
    let wide = mix(0.42, 0.075, n / 9.0);
    let high = mix(0.25, 2.5, n / 9.0);
    let y0 = HORIZON + 1.0 + 0.62 * pow(n, 1.92);
    let warp = x + 5.0 * noise(vec2f(x * wide * 0.7, n * 3.7));
    let a = fract(warp * wide / 1.7 + hash1(n + 3.0));
    // Steep in front and long behind.
    let shape = select((1.0 - a) / 0.62, a / 0.38, a < 0.38);
    return y0 - high * (pow(shape, 1.6) + 0.5 * noise(vec2f(x * wide * 0.5, n)) - 0.5);
}

fn sea(under: Ink, p: vec2f, first: i32, last: i32) -> Ink {
    var out = under;
    for (var i = first; i <= last; i++) {
        let n = f32(i);
        let y = crest(p.x, n);
        let slope = (crest(p.x + 0.15, n) - y) / 0.15;
        let d = (y - p.y) / sqrt(1.0 + slope * slope);
        let into = max(p.y - y, 0.0);
        let deep = mix(2.0, 11.0, n / 9.0);
        let near = n / 9.0;
        let top = mix(hex(0x8FD0DC), hex(0x3FAFC4), near);
        let low = mix(hex(0x3C8FB6), hex(0x0C4273), near);
        var water = ink(mix(top, low, smoothstep(0.0, deep, into + 0.7 * (fbm(vec2f(p.x * 0.35, p.y * 0.9 + n), 4) - 0.5) * deep * 0.5)));
        water.rough = 0.14;
        water.height = 0.30 + 0.05 * n + 0.18 * exp(-into / deep * 2.0);
        // Light shining through the thin top, and glitter below it.
        water.color += hex(0x7FE8D8) * 0.22 * exp(-into / (0.25 * deep)) * near;
        let spark = noise(vec2f(p.x * 1.6, p.y * 5.0) + 13.0 * n);
        water.color += hex(0xFFF2CE) * 0.55 * smoothstep(0.80, 0.90, spark) * (1.0 - 0.6 * near) * step(0.4, into);
        out = over(out, water, fill(d));
        // Foam runs down from the crest.
        let lace = fbm(vec2f(p.x * mix(1.4, 0.45, near), into * mix(2.5, 0.9, near) + n * 9.0), 4);
        let foam = smoothstep(0.50, 0.60, lace + 0.30 * exp(-into / (0.18 * deep)) - 0.16 * into / deep * 3.0) * exp(-into / (0.33 * deep));
        var white = ink(hex(0xFBFDF8));
        white.height = water.height + 0.12;
        out = over(out, white, fill(d) * clamp(foam * 1.3, 0.0, 1.0) * mix(0.55, 0.95, near));
        out = over(out, white, line(d + 0.22 * mix(0.5, 1.6, near), mix(0.2, 0.75, near)) * smoothstep(0.25, 0.5, noise(vec2f(p.x * 0.3, n * 5.0))));
    }
    return out;
}

// Collar of a knob: white enamel with a rope around it and a scale.
fn collar(under: Ink, p: vec2f, label: f32) -> Ink {
    var out = under;
    let r = length(p);
    let plate = min(r - 13.4, box(p - vec2f(0.0, 14.3), vec2f(label, 2.7), 2.7));
    out.color *= mix(0.72, 1.0, smoothstep(-0.5, 2.6, plate - 0.5));
    var enamel = ink(hex(0xFBF6EA));
    enamel.rough = 0.16;
    enamel.height = 0.62;
    out = over(out, enamel, fill(plate));
    // The rope, twisted.
    let turn = atan2(p.y, p.x) * 46.0 / TAU + (r - 12.6) * 0.55;
    let twist = abs(fract(turn) - 0.5) * 2.0;
    var rope = ink(mix(hex(0x8C6231), hex(0xF0D3A0), smoothstep(0.05, 0.7, twist)));
    rope.height = 0.6 + 0.4 * twist;
    out = over(out, rope, fill(abs(r - 13.0) - 0.85) * fill(-box(p - vec2f(0.0, 14.3), vec2f(label - 0.4, 2.3), 2.3)));
    let a = atan2(p.x, -p.y) / (PI / 6.0);
    let off = abs(a - round_to(a)) * (PI / 6.0) * r;
    out = over(out, ink(hex(NAVY)), fill(max(off - 0.22, abs(r - 11.0) - 0.55)) * step(abs(round_to(a)), 5.1));
    return out;
}

fn paint(p: vec2f) -> Ink {
    let low = smoothstep(-62.0, HORIZON, p.y);
    var out = ink(mix(mix(hex(0x2F7FBE), hex(0x9BD0E8), smoothstep(0.0, 0.72, low)), hex(0xFFEFD2), smoothstep(0.62, 1.0, low)));
    out.height = 0.25;
    // High streaks of ice cloud.
    let q = rot(-0.22) * p;
    out.color = mix(out.color, hex(0xF4FAFC), 0.55 * smoothstep(0.52, 0.8, fbm(vec2f(q.x * 0.035, q.y * 0.17 + 4.0), 5)));
    let clouds = array(vec4f(-33.0, -7.0, 34.0, 13.0), vec4f(36.0, -4.0, 40.0, 17.0), vec4f(4.0, 2.0, 60.0, 7.0));
    for (var i = 0; i < 3; i++) {
        let c = clouds[i];
        let h = heap(p, c.xy, c.zw, 7.0 * f32(i) + 1.0);
        var body = ink(mix(hex(0x8FB4D3), hex(0xFFFDF6), smoothstep(0.12, 0.72, h.y)));
        body.color = mix(body.color, hex(0xFFE9CF), smoothstep(c.y - c.w * 0.5, c.y, p.y) * 0.6);
        body.height = 0.35 + 0.35 * h.y;
        out = over(out, body, smoothstep(0.25, -0.35, h.x));
    }
    // A coast with a lighthouse, far away.
    let coast = HORIZON - 0.4 - 5.2 * smoothstep(-14.0, -44.0, p.x) * (0.75 + 0.5 * fbm(vec2f(p.x * 0.18, 1.0), 4));
    out = over(out, ink(mix(hex(0x7FA6BE), hex(0x5F8FA0), smoothstep(coast, HORIZON, p.y))), fill(coast - p.y) * step(p.x, -13.0));

    out = sea(out, p, 0, 2);
    // Her copy, then the yacht herself.
    out = yacht(out, (p - vec2f(29.5, 11.0)) / 0.38, 0.12);
    out = yacht(out, (p - vec2f(-36.5, 9.0)) / 0.12, 0.5);
    out = sea(out, p, 3, 4);
    out = yacht(out, (p - vec2f(1.2, 14.5)) / 1.06, 0.0);
    // Bow wave and wake.
    let bow = p - vec2f(-23.5, 22.5);
    let spray = fbm(p * vec2f(0.55, 0.8) + 3.0, 5);
    let splash = smoothstep(0.42, 0.6, spray + 0.55 * exp(-length(bow * vec2f(0.17, 0.30))) - 0.17);
    out = over(out, ink(hex(0xFBFDF8)), splash * smoothstep(12.0, 4.0, length(bow * vec2f(0.62, 1.4))));
    out = sea(out, p, 5, 9);
    // Calm water for the name.
    let calm = smoothstep(32.0, 41.0, p.y);
    out.color = mix(out.color, hex(0x0B3963), calm * 0.84);

    out = collar(out, p - vec2f(-26.0, -35.5), 7.4);
    out = collar(out, p - vec2f(26.0, -35.5), 9.0);
    return out;
}
