// Looking into the intake of a jet engine at dawn. Titanium blades curve out from
// the hub, behind them it is dark, and the polished lip mirrors sky and runway.

const HUB: vec2f = vec2f(0.0, -16.5);
const TIP: f32 = 37.0;
const LIP: f32 = 45.0;
const BLADES: f32 = 22.0;

fn metal(color: vec3f, rough: f32) -> Ink {
    var i = ink(color);
    i.foil = 0.85;
    i.rough = rough;
    return i;
}

fn rivet(under: Ink, d: f32, side: f32) -> Ink {
    var out = under;
    out.color *= 1.0 - 0.45 * smoothstep(1.3, 0.5, d);
    var head = metal(mix(hex(0xE4EDF2), hex(0x52626E), smoothstep(-0.6, 0.6, side)), 0.3);
    head.height = 0.55 + 0.35 * smoothstep(0.7, 0.0, d);
    return over(out, head, fill(d - 0.62));
}

// The cowling's skin: panels with rivets along their seams.
fn skin(p: vec2f) -> Ink {
    let streak = fbm(vec2f(p.x * 0.05, p.y * 1.4), 4);
    let light = smoothstep(62.0, -62.0, p.y + 0.35 * p.x);
    var c = mix(hex(0x263541), hex(0x9DB4C2), light);
    c = mix(c, hex(0xE9A268), 0.35 * smoothstep(10.0, 62.0, p.y) * smoothstep(70.0, 0.0, abs(p.x)));
    c *= 0.82 + 0.34 * streak;
    var out = metal(c, 0.42);
    out.foil = 0.55;
    out.height = 0.45;
    // Seams.
    let xs = array(-37.0, 37.0);
    var seam = 9.0;
    for (var i = 0; i < 2; i++) {
        seam = min(seam, abs(p.x - xs[i]));
        let y = (round(p.y / 4.2)) * 4.2;
        for (var k = -1; k <= 1; k += 2) {
            let at = p - vec2f(xs[i] + 1.7 * f32(k), y);
            out = rivet(out, length(at), at.y + at.x);
        }
    }
    let deck = 31.0;
    seam = min(seam, abs(p.y - deck));
    let x = round(p.x / 4.2) * 4.2;
    for (var k = -1; k <= 1; k += 2) {
        let at = p - vec2f(x, deck + 1.7 * f32(k));
        out = rivet(out, length(at), at.y + at.x);
    }
    var groove = ink(hex(0x0C141A));
    groove.height = 0.0;
    out = over(out, groove, fill(seam - 0.22));
    return out;
}

fn fan(q: vec2f, r: f32) -> Ink {
    // Deep in the engine: stator vanes in blue gloom.
    let a = atan2(q.y, q.x);
    let vane = abs(fract(a / TAU * 46.0) - 0.5) * 2.0;
    var out = ink(mix(hex(0x02060A), hex(0x17384C), smoothstep(0.55, 1.0, vane) * smoothstep(14.0, 36.0, r)));
    out.height = 0.0;
    out.rough = 0.6;

    // Blades lean back as they widen towards the tip, each lying over the next.
    let t = saturate((r - 13.0) / (TIP - 13.0));
    let sweep = a + 0.62 * t * t - 0.16 * sin(t * 3.6);
    let place = sweep / TAU * BLADES;
    for (var i = 1; i >= 0; i--) {
        let cell = floor(place) - f32(i);
        let across = place - cell;
        // From the leading edge at 0 to the trailing one.
        let wide = mix(0.98, 1.32, t);
        let u = across / wide;
        if u < 0.0 || u > 1.0 {
            continue;
        }
        let arc = TAU / BLADES * r;
        let edge = min(u, 1.0 - u) * wide * arc;
        // A twisted sheet: its slope, and so what it mirrors, turns along it.
        let twist = u * 1.7 - 0.45 + 0.9 * t;
        let facing = a + twist * 0.7;
        let sky = 0.5 + 0.5 * sin(facing * 1.0 + 0.9);
        let gleam = exp(-pow((u - 0.30 - 0.16 * t) * 5.5, 2.0));
        var c = mix(hex(0x1C2A36), hex(0x7F98A8), 0.25 + 0.75 * sky * (1.0 - 0.55 * u));
        c += hex(0xDDF2FF) * gleam * (0.18 + 0.75 * pow(sky, 3.0));
        // Dawn from below right.
        c += hex(0xFF8C42) * 0.50 * pow(0.5 + 0.5 * cos(a - 0.9), 4.0) * smoothstep(0.95, 0.35, u) * (0.3 + 0.7 * t);
        c *= 0.90 + 0.2 * noise(vec2f(r * 4.0, cell * 9.0 + u * 2.0));
        c *= mix(0.35, 1.0, smoothstep(12.0, 21.0, r));
        c *= mix(1.0, 0.40, smoothstep(0.62, 1.0, u));
        // Mid-span shroud.
        let clip = abs(r - 28.0 - 0.8 * (u - 0.5));
        c = mix(c, c * 1.8 + 0.05, smoothstep(0.9, 0.5, clip) * 0.7);
        c *= 1.0 - 0.6 * smoothstep(0.5, 0.0, abs(clip - 1.05));
        var blade = metal(c, 0.24);
        blade.height = 0.75 - 0.5 * u;
        // Shade under it.
        out.color *= mix(0.35, 1.0, smoothstep(0.0, 1.6, edge));
        out = over(out, blade, fill(0.12 - edge));
        var rim = metal(hex(0xF2FAFF), 0.15);
        rim.height = 0.85;
        out = over(out, rim, fill(abs(u * wide * arc - 0.35) - 0.16) * (0.25 + 0.75 * sky));
    }
    return out;
}

fn gauge(under: Ink, p: vec2f, at: vec2f, half: f32) -> Ink {
    let s = p - at;
    let r = length(s);
    var out = under;
    out.color *= mix(0.45, 1.0, smoothstep(10.5, 15.0, length(s - vec2f(0.8, 1.4))));
    var ring = metal(mix(hex(0xF0F6FA), hex(0x4A5A66), 0.5 + 0.5 * (s.x + s.y) / (1.42 * r + 0.01)), 0.2);
    ring.height = 0.9;
    out = over(out, ring, fill(r - 12.0));
    var dial = ink(hex(0x0B141B));
    dial.height = 0.3;
    dial.rough = 0.5;
    out = over(out, dial, fill(r - 10.9));
    let turn = atan2(s.x, -s.y) / (PI / 6.0);
    let mark = round(turn);
    var white = ink(hex(0xF4F8FA));
    // The last stretch is marked.
    if mark > 3.5 {
        white = ink(hex(0xFF7A2A));
        white.glow = hex(0xFF7A2A) * 0.4;
    }
    let tick = max(abs(turn - mark) * PI / 6.0 * r - 0.24, abs(r - 9.4) - 0.75);
    out = over(out, white, fill(tick) * step(abs(mark), 5.1));
    let plate = box(s - vec2f(0.0, 12.3), vec2f(half, 2.6), 0.9);
    out = over(out, ring, fill(plate - 0.45));
    return over(out, dial, fill(plate));
}

fn paint(p: vec2f) -> Ink {
    let q = p - HUB;
    let r = length(q);
    let a = atan2(q.y, q.x);
    var out = skin(p);
    out.color *= mix(0.40, 1.0, smoothstep(LIP - 1.0, LIP + 7.0, length(q - vec2f(1.2, 2.4))));

    if r < LIP + 0.5 {
        // The lip is a polished ring: a sky above, a horizon, the ground below.
        let round_ = (r - TIP) / (LIP - TIP) * 2.0 - 1.0;
        let up = -sin(a) * round_ + 0.25 * sqrt(max(1.0 - round_ * round_, 0.0));
        var c = mix(hex(0xFFB06A), hex(0x7FC0E8), smoothstep(0.02, 0.45, up));
        c = mix(c, hex(0xE8F6FF), smoothstep(0.45, 0.95, up));
        c = mix(c, mix(hex(0x5A3A30), hex(0x141C24), smoothstep(-0.05, -0.6, up)), smoothstep(0.04, -0.03, up));
        c *= 0.92 + 0.10 * noise(vec2f(a * 30.0, r * 2.0));
        var lip = metal(c, 0.14);
        lip.foil = 0.7;
        lip.height = 0.4 + 0.6 * sqrt(max(1.0 - round_ * round_, 0.0));
        out = over(out, lip, fill(r - LIP));
        out = over(out, ink(hex(0x0A1016)), line(r - LIP, 0.35));

        // The liner inside it, full of small holes.
        let ring = r - TIP + 1.0;
        var liner = ink(hex(0x101A22));
        liner.height = 0.2;
        out = over(out, liner, fill(r - TIP - 0.4));

        var blades = fan(q, r);
        // The upper lip throws its shade into the engine.
        blades.color *= mix(0.30, 1.0, smoothstep(TIP + 0.5, TIP - 7.0, length(q + vec2f(1.0, 2.5)) + 0.0));
        out = over(out, blades, fill(r - TIP + 0.5));

        // The spinner, with the white spiral that shows it is turning.
        out.color *= mix(0.35, 1.0, smoothstep(16.5, 21.0, length(q - vec2f(0.8, 1.5))));
        let dome = r / 17.0;
        let lit = saturate(0.55 - 0.55 * (q.x + 1.4 * q.y) / 17.0 / 1.4);
        var cone = metal(mix(hex(0x131C24), hex(0x8296A4), lit * lit), 0.25);
        cone.foil = 0.4;
        cone.height = 0.45 + 0.4 * sqrt(max(1.0 - dome * dome, 0.0));
        let wind = r - 11.2 - 5.6 * fract((a + 1.2) / TAU);
        var white = ink(mix(hex(0x9FB4C0), hex(0xFFFFFF), lit));
        white.height = cone.height;
        cone = over(cone, white, fill(abs(wind) - 0.95 * smoothstep(0.0, 0.25, fract((a + 1.2) / TAU))));
        out = over(out, cone, fill(r - 17.0));
        out = over(out, metal(hex(0xC8D8E2), 0.2), line(r - 17.0, 0.4));
    }

    // DIST is printed on a plate bolted to the hub.
    let plate = box(p - HUB - vec2f(0.0, 15.8), vec2f(7.4, 2.7), 1.0);
    var dark = ink(hex(0x0B141B));
    dark.height = 0.7;
    out = over(out, metal(hex(0xDCE8F0), 0.2), fill(plate - 0.45));
    out = over(out, dark, fill(plate));

    out = gauge(out, p, vec2f(-51.0, -44.5), 8.6);
    out = gauge(out, p, vec2f(-51.0, 10.5), 6.8);
    out = gauge(out, p, vec2f(51.0, 10.5), 7.2);

    // A placard in the free corner: chevrons for where not to stand.
    let sign_ = box(p - vec2f(51.0, -43.0), vec2f(9.5, 12.0), 1.2);
    let s = p - vec2f(51.0, -43.0);
    var card = ink(hex(0x111A21));
    card.height = 0.55;
    let wave = fract((s.y + 0.9 * abs(s.x)) / 6.0);
    card = over(card, ink(hex(0xF2762E)), fill(abs(wave - 0.5) * 6.0 - 1.45));
    card.color *= 0.75 + 0.45 * fbm(p * 0.8, 4);
    out.color *= mix(0.5, 1.0, smoothstep(-0.5, 2.5, sign_));
    out = over(out, metal(hex(0xC8D8E2), 0.25), fill(sign_ - 0.5));
    out = over(out, card, fill(sign_));

    // Name plate.
    let name = box(p - vec2f(-19.0, 44.5), vec2f(41.0, 9.8), 2.0);
    var base = metal(hex(0x18242D) * (0.8 + 0.4 * fbm(vec2f(p.x * 0.05, p.y * 2.0), 4)), 0.4);
    base.foil = 0.3;
    base.height = 0.2;
    out = over(out, metal(hex(0xDCE8F0), 0.2), fill(name - 0.55));
    out = over(out, base, fill(name));
    out = over(out, ink(hex(0xF2762E)), fill(box(p - vec2f(-19.0, 52.6), vec2f(37.0, 0.35), 0.3)));
    return out;
}
