// A suspension bridge at nightfall, strung with lamps. Fog drifts in from the sea
// around its towers, and the city's lights lie on the water.

const TOWER: f32 = 34.0;
const TOP: f32 = -47.0;
const DECK: f32 = -4.5;
const WATER: f32 = 7.0;

fn sky(p: vec2f) -> vec3f {
    let up = WATER - p.y;
    var c = mix(hex(0xF49A62), hex(0xB65E78), smoothstep(2.0, 16.0, up));
    c = mix(c, hex(0x3E4A86), smoothstep(12.0, 34.0, up));
    c = mix(c, hex(0x0E1C42), smoothstep(28.0, 70.0, up));
    let w = vec2f(p.x * 0.017, p.y * 0.11 + p.x * 0.006);
    let warp = 0.7 * fbm(w * 2.1 + 6.0, 4);
    let bulk = fbm(w + warp + 1.0, 6);
    let glow = saturate(0.4 + 8.0 * (bulk - fbm(w + warp + vec2f(1.0, 1.1), 6)));
    c = mix(c, mix(hex(0x2B2F5E), hex(0xF2936E), glow * exp(-up * 0.022)), 0.62 * smoothstep(0.48, 0.68, bulk));
    let q = p / 5.5 + 3.0;
    let h = hash22(floor(q));
    let d = distance(fract(q), 0.2 + 0.6 * h) * 5.5;
    let star = step(0.5, hash21(floor(q) + 8.0)) * (fill(d - 0.07 - 0.16 * h.x * h.x) + 0.15 * exp(-d * 4.0));
    return c + hex(0xE2EAFF) * star * smoothstep(34.0, 52.0, up) * (1.0 - smoothstep(0.45, 0.6, bulk));
}

// The city on the far shore: the height of its roofs and its lit windows.
fn city(p: vec2f, row: f32) -> vec4f {
    let pitch = 3.2 - 0.5 * row;
    let cell = floor(p.x / pitch + 0.37 * row);
    let h = hash22(vec2f(cell, 3.0 + 9.0 * row));
    let crowd = exp(-pow((p.x - 4.0) / 30.0, 2.0)) + 0.25;
    let tall = (2.5 + 13.0 * h.x * h.x) * crowd * (1.0 - 0.25 * row);
    let x = (fract(p.x / pitch + 0.37 * row) - 0.5) * pitch;
    let step_ = 0.35 * tall * step(0.6, h.y) * step(0.25 * pitch, abs(x));
    let roof = WATER - 2.0 - tall + step_;
    let spire = max(abs(x) - 0.10, roof - 2.6 - p.y) + 9.0 * step(h.x, 0.75);
    let d = min(max(abs(x) - 0.47 * pitch, roof - p.y), spire);
    let pane = floor(vec2f(x / 0.42, p.y / 0.62));
    let inside = max(abs(fract(x / 0.42) - 0.5) - 0.30, abs(fract(p.y / 0.62) - 0.5) - 0.28);
    let lit = step(0.58, hash21(pane + cell * 13.0)) * step(inside, 0.0) * step(d, -0.25);
    return vec4f(d, lit, h.y, tall);
}

fn cable(x: f32) -> f32 {
    let a = abs(x);
    let middle = DECK - 4.0;
    if a < TOWER {
        let t = a / TOWER;
        return mix(middle, TOP + 1.2, t * t);
    }
    let t = (a - TOWER) / 33.0;
    return mix(TOP + 1.2, DECK - 3.5, t * (1.55 - 0.55 * t));
}

fn steel(tone: vec3f) -> Ink {
    var i = ink(tone);
    i.rough = 0.4;
    i.height = 0.7;
    return i;
}

// A lamp of radius `size` at distance `d`, and its halo.
fn lamp(under: Ink, d: f32, size: f32, tone: vec3f) -> Ink {
    var out = under;
    out.color += tone * 0.22 * exp(-max(d, 0.0) * 1.3);
    out.glow += tone * 0.28 * exp(-max(d, 0.0) * 1.0);
    var bulb = ink(mix(tone, vec3f(1.0), 0.55));
    bulb.glow = tone * 0.9;
    return over(out, bulb, fill(d - size));
}

fn fog(p: vec2f, seed: f32) -> vec2f {
    let q = vec2f(p.x * 0.030, p.y * 0.10) + seed;
    let warp = 0.8 * fbm(q * 1.6 + 4.0, 4);
    let here = fbm(q + warp, 6);
    return vec2f(here, saturate(0.5 + 5.0 * (here - fbm(q + warp + vec2f(0.02, -0.12), 6))));
}

fn paint(p: vec2f) -> Ink {
    var out = ink(sky(p));
    out.height = 0.1;
    out.rough = 0.45;
    let gold = hex(0xFFC26A);

    // Hills beyond, then the city in two rows.
    let hill = WATER - 4.0 - 15.0 * fbm(vec2f(p.x * 0.022 + 2.0, 1.0), 5) * smoothstep(6.0, 60.0, abs(p.x + 4.0));
    out = over(out, ink(mix(hex(0x3B355F), hex(0xA45E70), smoothstep(hill, WATER, p.y))), fill(hill - p.y));
    for (var n = 0; n < 2; n++) {
        let c = city(p, f32(n));
        var block = ink(mix(mix(hex(0x5D4470), hex(0x2A2A50), f32(n)), hex(0xC87468), 0.35 * smoothstep(WATER - 9.0, WATER, p.y)) * (0.85 + 0.3 * c.z));
        block.color = mix(block.color, gold, c.y * 0.85);
        block.glow = gold * c.y * 0.55;
        block.height = 0.15 + 0.1 * f32(n);
        out = over(out, block, fill(c.x));
    }

    // Water with every light drawn out into a trembling streak.
    let depth = p.y - WATER;
    if depth > -0.5 {
        let far = 12.0 * log(max(depth, 0.0) + 3.0);
        let q = vec2f(p.x * 0.080, far) + vec2f(0.0, 0.5 * sin(p.x * 0.10));
        let swell = fbm(q, 6);
        let slope = swell - fbm(q + vec2f(0.05, 0.17), 6);
        var c = mix(hex(0xA9606E), hex(0x2B3568), smoothstep(0.0, 13.0, depth));
        c = mix(c, hex(0x0A1430), smoothstep(9.0, 36.0, depth));
        c *= 0.60 + 0.8 * swell + 1.6 * slope;
        let wobble = p.x + 1.8 * (swell - 0.5) * (0.4 + 0.06 * depth) * 3.0;
        let column = floor(wobble / 1.5);
        let which = hash21(vec2f(column, 5.0));
        let across = abs(fract(wobble / 1.5) - 0.5) * 2.0;
        let streak = step(0.52, which) * smoothstep(1.0, 0.2, across) * smoothstep(-0.03, 0.05, slope) * exp(-max(depth, 0.0) * (0.045 + 0.10 * hash1(column)));
        let tone = mix(gold, mix(hex(0xFF7A5A), hex(0x8FD0FF), step(0.5, hash1(column + 9.0))), step(0.86, which));
        c += tone * streak * 0.85;
        var sea = ink(max(c, vec3f(0.0)));
        sea.glow = tone * streak * 0.30;
        sea.rough = 0.22;
        sea.height = 0.15 + 0.45 * swell;
        out = over(out, sea, fill(-depth));
        out = over(out, ink(hex(0x231F40)), fill(abs(depth) - 0.35) * 0.8);
    }

    // A first bank of fog behind the bridge.
    let back = fog(p, 3.0);
    let veil = smoothstep(0.46, 0.66, back.x) * exp(-pow((p.y - 1.0) / 8.0, 2.0));
    out = over(out, ink(mix(hex(0x6E5C86), hex(0xFFC9A8), back.y)), veil * 0.70);

    // Suspenders and the two great cables.
    let hang = cable(p.x);
    let pitch = TOWER / 11.0;
    let rod = abs(fract(p.x / pitch) - 0.5) * pitch;
    let wire = steel(hex(0xE48A64));
    out = over(out, wire, fill(max(0.5 * pitch - rod - 0.10, max(hang - p.y, p.y - DECK))) * 0.85);
    let slope = (cable(p.x + 0.05) - cable(p.x - 0.05)) / 0.1;
    let string_ = abs(p.y - hang) / sqrt(1.0 + slope * slope);
    var rope = steel(mix(hex(0x7E2E34), hex(0xFFAA78), smoothstep(0.55, -0.55, p.y - hang)));
    rope.height = 0.95;
    out = over(out, rope, fill(string_ - 0.55));

    // The deck: a truss between two chords, with lamps above.
    let deck = p.y - DECK;
    let bay = abs(fract(p.x / pitch) - 0.5) * 2.0;
    let brace = abs(abs(deck - 1.7) - (1.0 - bay) * 0.0 - 1.4 * bay) / sqrt(1.0 + pow(2.8 / pitch, 2.0));
    let truss = max(min(brace - 0.20, 0.5 * pitch * bay - 0.18), abs(deck - 1.7) - 1.7);
    let chord = min(abs(deck) - 0.55, abs(deck - 3.4) - 0.40);
    out.color *= 1.0 - 0.35 * fill(abs(deck - 1.7) - 1.7);
    out = over(out, steel(hex(0x8E3437)), fill(truss));
    var beam = steel(mix(hex(0xF0835C), hex(0x7C2A33), smoothstep(-0.5, 0.5, deck - 3.4 * step(1.7, deck))));
    beam.height = 0.9;
    out = over(out, beam, fill(chord));
    let gap = (fract(p.x / (2.0 * pitch) + 0.5) - 0.5) * 2.0 * pitch;
    out = over(out, steel(hex(0x5A2834)), fill(max(abs(gap) - 0.10, abs(deck + 1.5) - 1.1)));
    out = lamp(out, length(vec2f(gap, deck + 2.7)), 0.42, gold);
    // Lamps along the cables, one at every other suspender.
    let at = round(p.x / (2.0 * pitch)) * 2.0 * pitch;
    out = lamp(out, length(p - vec2f(at, cable(at) - 0.3)), 0.36, hex(0xFFE0A6));

    // The towers: stepped shafts with panels, lit from below.
    for (var side = -1.0; side < 2.0; side += 2.0) {
        let q = p - vec2f(side * TOWER, 0.0);
        let level = floor((p.y - TOP) / 14.0);
        let half = 3.3 + 0.55 * clamp(level, 0.0, 4.0);
        let shaft = max(abs(q.x) - half, max(TOP - p.y, p.y - WATER - 4.0));
        out.color *= 1.0 - 0.4 * smoothstep(2.0, 0.0, shaft) * step(0.0, shaft);
        let along = (p.y - TOP) - 14.0 * level;
        let u = q.x / half;
        var c = mix(hex(0xE4744E), hex(0x842F3A), smoothstep(-0.8, 0.9, u));
        // Two legs with a sunken panel and cross braces between them.
        let panel = box(vec2f(q.x, along - 7.6), vec2f(half - 1.35, 5.3), 0.5);
        let cross_ = abs(abs(q.x) / (half - 1.35) - abs(along - 7.6) / 5.3) * (half - 1.35) * 0.9;
        var iron = steel(c);
        iron.height = 0.85 - 0.45 * fill(panel) + 0.35 * fill(cross_ - 0.42) * fill(panel);
        iron.color = mix(iron.color, sky(vec2f(p.x, min(p.y, 0.0))) * 0.55, fill(panel) * 0.92);
        iron.color = mix(iron.color, c * 1.12, fill(max(cross_ - 0.42, panel)));
        iron.color *= 1.0 - 0.45 * line(panel, 0.35);
        iron.color *= mix(1.30, 0.72, smoothstep(0.0, 2.2, along));
        let rivet = length(vec2f(abs(q.x) - half + 0.65, (fract(along / 1.4) - 0.5) * 1.4)) - 0.17;
        iron.color *= 1.0 + 0.5 * fill(rivet);
        iron.height += 0.15 * fill(rivet);
        let flood = exp(-max(DECK - p.y, 0.0) * 0.085) * step(p.y, DECK);
        iron.color += hex(0xFFA45A) * 0.28 * flood;
        iron.glow = hex(0xFF9848) * 0.20 * flood * (1.0 - fill(panel));
        out = over(out, iron, fill(shaft));
        // Ledges, and a crown with its beacon.
        let ledge = max(abs(along) - 0.55, abs(q.x) - half - 0.55);
        out = over(out, beam, fill(ledge) * step(TOP - 1.0, p.y) * step(p.y, WATER));
        let crown = min(box(q - vec2f(0.0, TOP - 1.0), vec2f(4.3, 1.1), 0.3), box(q - vec2f(0.0, TOP - 3.0), vec2f(2.4, 1.4), 0.3));
        out = over(out, beam, fill(crown));
        if side > 0.0 {
            out = lamp(out, length(q - vec2f(0.0, TOP - 5.2)), 0.8, hex(0xFF5A44));
        }
    }

    // Fog in front of the feet, pouring over the water.
    let front = fog(p + vec2f(11.0, 0.0), 9.0);
    let low = exp(-pow((p.y - 9.5) / 6.5, 2.0)) * smoothstep(0.42, 0.62, front.x + 0.05 * sin(p.x * 0.07));
    var mist = ink(mix(hex(0x65608E), hex(0xFFD6B8), front.y));
    mist.height = 0.4 + 0.3 * front.x;
    mist.rough = 0.8;
    out = over(out, mist, low * 0.80);

    out.color *= 1.0 - 0.45 * smoothstep(20.0, 40.0, p.y);

    // The piers from above: concrete, a steel fender and bolts.
    for (var side = -1.0; side < 2.0; side += 2.0) {
        let v = p - vec2f(side * TOWER, 16.5);
        let r = length(v);
        let label = box(v - vec2f(0.0, 14.3), vec2f(8.8, 2.7), 1.0);
        out.color *= 1.0 - 0.6 * smoothstep(3.5, 0.0, min(length(v - vec2f(0.8, 1.4)) - 14.6, label));
        var pier = ink(hex(0x8E8A98) * (0.65 + 0.5 * fbm(v * 0.8, 5)) * mix(1.25, 0.70, saturate(0.5 + 0.03 * (v.x + v.y))));
        pier.rough = 0.85;
        pier.height = 0.8;
        out = over(out, pier, fill(r - 14.6));
        var dark = ink(hex(0x101A34));
        dark.height = 0.35;
        out = over(out, dark, fill(min(r - 12.2, label)));
        var rim = steel(hex(0xC7CFDA));
        rim.foil = 1.0;
        rim.rough = 0.2;
        rim.height = 1.0;
        out = over(out, rim, line(r - 12.2, 0.6));
        out = over(out, rim, line(label, 0.5));
        let turn = atan2(v.x, -v.y);
        let b = turn / (TAU / 16.0);
        let bolt = length(vec2f((b - round(b)) * TAU / 16.0 * r, r - 13.45)) - 0.45;
        out = over(out, rim, fill(bolt) * step(0.6, label));
        let a = turn / (PI / 6.0);
        let tick = max(abs(a - round(a)) * PI / 6.0 * r - 0.2, abs(r - 11.0) - 0.55);
        var mark = ink(hex(0xFFE1B0));
        mark.glow = gold * 0.35;
        out = over(out, mark, fill(tick) * step(abs(round(a)), 5.1));
    }
    return out;
}
