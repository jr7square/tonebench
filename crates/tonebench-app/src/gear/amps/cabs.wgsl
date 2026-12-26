// Speaker cabinets. The speakers show through the cloth, so that one can count
// them. The panel with the controls is below, as on a head.

// A speaker: basket, rolled edge, ribbed paper and a cap in its middle.
fn driver(p: vec2f, radius: f32, cap_: Ink) -> Ink {
    let r = length(p) / radius;
    let a = atan2(p.y, p.x);
    let light = dot(normalize(p + 1e-4), normalize(vec2f(-0.6, -0.8)));
    var out = ink(hex(0x0B0A09));
    out.height = 0.1;
    let steel = metal(hex(0x9EA3AA), 0.3);
    out = over(out, steel, fill((r - 1.0) * radius));
    let turn = PI / 4.0;
    let b = (fract(a / turn) - 0.5) * turn;
    let bolt = length(vec2f(cos(b), sin(b)) * r - vec2f(0.945, 0.0)) * radius;
    out = over(out, ink(hex(0x08080A)), fill(bolt - 0.030 * radius));
    let roll = (r - 0.82) / 0.075;
    let rubber = ink(hex(0x101012) + vec3f(0.12) * pow(max(1.0 - abs(roll - 0.35 * light), 0.0), 3.0));
    out = over(out, rubber, fill((r - 0.895) * radius));
    let slope = 0.5 - 0.5 * light;
    let rib = 0.5 + 0.5 * cos(r * 62.0);
    let fibre = fbm(vec2f(a * 14.0, r * 3.0), 4);
    var paper = ink(mix(hex(0x3A2F28), hex(0xAC967E), pow(slope, 1.3)) * (0.35 + 0.85 * r) * (0.8 + 0.35 * fibre) * (0.84 + 0.16 * rib));
    paper.rough = 0.6;
    out = over(out, paper, fill((r - 0.745) * radius));
    let cap = (r - 0.29) * radius;
    out.color *= 1.0 - 0.6 * smoothstep(0.12 * radius, 0.0, cap);
    var dome = cap_;
    dome.color *= 0.75 + 0.55 * light * r / 0.29;
    dome.height = sqrt(max(1.0 - pow(r / 0.29, 2.0), 0.0));
    return over(out, dome, fill(cap));
}

struct Rig {
    // What is behind the cloth.
    ink: Ink,
    // One where there is a speaker.
    here: f32,
}

// Speakers in rows and columns.
fn rig(f: Front, count: vec2f, cap: Ink) -> Rig {
    let room = 2.0 * f.half / count;
    let radius = 0.47 * min(room.x, room.y);
    // Narrow ones do not stand far apart in a wide box.
    let cell = min(room, vec2f(2.75 * radius));
    let i = clamp(floor(f.p / cell + 0.5 * count), vec2f(0.0), count - 1.0);
    let q = f.p - (i + 0.5 - 0.5 * count) * cell;
    return Rig(driver(q, radius, cap), smoothstep(radius + 1.0, radius - 1.0, length(q)));
}

// Cloth in front of the speakers: they show between its threads.
fn veil(f: Front, r: Rig, cloth_: Ink, thread: f32) -> Ink {
    let cover = mix(0.96, mix(0.12, 0.52, thread), r.here);
    var front_ = cloth_;
    // It is darker where no board is right behind it.
    front_.color *= mix(1.0, 0.62, r.here);
    var back = r.ink;
    back.color *= 0.88;
    return recess(over(back, front_, cover), f);
}

fn paper_cap() -> Ink {
    var out = ink(hex(0x241E1A));
    out.rough = 0.45;
    return out;
}

// Pebbled covering in a colour of its own.
fn covering(p: vec2f, color: vec3f) -> Ink {
    let grain = noise(p * 1.7) * 0.6 + noise(p * 3.9) * 0.4;
    var out = ink(color * mix(0.80, 1.12, grain) * mix(1.06, 0.84, smoothstep(-HALF.y, HALF.y, p.y)));
    out.rough = 0.6;
    out.height = 0.4 + 0.25 * grain;
    return out;
}

// A small one in sea green with wheat cloth.
fn small(p: vec2f) -> Ink {
    let f = front(p, false, 4.0, 14.0);
    let w = weave(f.p, 1.8);
    var wheat = mix(hex(0xB99A66), hex(0xEFDDB2), w.z);
    wheat = mix(wheat, hex(0x7E5B32), 0.6 * step(3.5, abs(floor(f.p.x / 1.8)) % 5.0) * w.y);
    var out = covering(p, hex(0x5FA596));
    out = over(out, veil(f, rig(f, vec2f(1.0), paper_cap()), cloth(wheat, w.x), w.x), fill(f.d));
    var cream = ink(hex(0xF6EEDA));
    cream.rough = 0.3;
    out = cord(out, f.d - 0.8, 3.0, cream);
    return corners(out, p, 11.0, metal(hex(0xC9CED2), 0.22));
}

// Oiled wood with dovetails, and a woven front.
fn open(p: vec2f) -> Ink {
    let warp = 5.0 * fbm(vec2f(p.x * 0.02, p.y * 0.05), 4);
    let rings = fbm(vec2f(p.x * 0.035 + 3.0, p.y * 0.42 + warp), 5);
    var out = ink(mix(hex(0x84481F), hex(0xBE7A3C), smoothstep(0.25, 0.75, rings)));
    out.color *= 0.90 + 0.14 * noise(vec2f(p.x * 0.6, p.y * 7.0));
    out.rough = 0.25;
    out.height = 0.5;
    // The boards of the sides, let into those of the top.
    let side = abs(p.x) - HALF.x + 9.0;
    let tail = abs(fract(p.y / 13.0) - 0.5) * 13.0 - 3.2 - 0.12 * side;
    let joint = max(-side, tail);
    if side > 0.0 {
        out.color *= mix(1.0, 0.58, fill(joint));
        out = over(out, ink(hex(0x241006)), line(tail, 0.4) * 0.8);
    }
    let f = front(p, false, 3.0, 5.0);
    let w = weave(f.p, 3.4);
    let q = weave(f.p, 0.85);
    let cane = mix(hex(0x9A7142), hex(0xF0D29A), 0.45 * w.y + 0.55 * w.z) * mix(0.84, 1.05, q.x);
    out = over(out, veil(f, rig(f, vec2f(1.0), metal(hex(0xDDB25C), 0.25)), cloth(cane, w.x), w.x), fill(f.d));
    out = cord(out, f.d - 0.8, 2.4, ink(hex(0x2A1408)));
    return out;
}

// One large speaker in deep blue with a check of silver.
fn large(p: vec2f) -> Ink {
    let f = front(p, false, 3.0, 3.0);
    let w = weave(f.p, 1.9);
    let i = floor(f.p / 1.9);
    let check = 0.5 * step(2.5, abs(i.x) % 6.0) + 0.5 * step(2.5, abs(i.y) % 6.0);
    let grey = mix(hex(0x2B3440), hex(0xD3DAE0), check) * mix(0.85, 1.1, w.z);
    var out = covering(p, hex(0x1D3A66));
    out = over(out, veil(f, rig(f, vec2f(1.0), metal(hex(0xD5DADF), 0.18)), cloth(grey, w.x), w.x), fill(f.d));
    out = cord(out, f.d - 0.8, 2.6, metal(hex(0xD2D7DC), 0.2));
    return corners(out, p, 13.0, metal(hex(0xC5CAD0), 0.22));
}

// Two side by side behind silver cloth with a sparkle.
fn silver(p: vec2f) -> Ink {
    let f = front(p, false, 1.0, 2.0);
    let w = weave(f.p, 1.7);
    var thread = mix(hex(0x99A1A6), hex(0xEEF2F3), w.z);
    thread = mix(thread, hex(0x33383C), 0.75 * step(0.72, hash1(floor(f.p.x / 1.7))) * w.y);
    thread = mix(thread, hex(0x4F93A8), 0.7 * step(0.88, w.z));
    var grille = cloth(thread, w.x);
    grille.foil = 0.35 * step(0.55, w.z);
    grille.rough = 0.35;
    var out = over(bare(), veil(f, rig(f, vec2f(2.0, 1.0), paper_cap()), grille, w.x), fill(f.d));
    out = cord(out, f.d + 0.4, 2.0, metal(hex(0xD5DADE), 0.22));
    return corners(out, p, 13.0, metal(hex(0xBCC1C6), 0.28));
}

// Two behind a lattice of diamonds. Their caps are blue.
fn diamonds(p: vec2f) -> Ink {
    let f = front(p, false, 2.0, 2.0);
    let w = weave(f.p, 1.5);
    var brown = mix(hex(0x4A231A), hex(0x7C4231), w.z);
    let q = f.p / vec2f(10.0, 14.5);
    let u = abs(fract(vec2f(q.x + q.y, q.x - q.y)) - 0.5);
    let lattice = fill(min(0.5 - u.x, 0.5 - u.y) * 8.2 - 0.7);
    brown = mix(brown, hex(0xE6C48F), lattice);
    brown = mix(brown, hex(0xA76E4F), fill(max(u.x, u.y) * 8.2 - 1.0) * 0.9);
    let blue = metal(hex(0x4C86C6), 0.25);
    let thread = max(w.x, lattice * 1.5);
    var out = over(bare(), veil(f, rig(f, vec2f(2.0, 1.0), blue), cloth(brown, 0.3 + 0.7 * w.x), thread), fill(f.d));
    out = cord(out, f.d - 0.9, 2.0, ink(hex(0xF3EDDF)));
    let low = p - vec2f(0.0, HALF.y - EDGE - 0.5 * PANEL);
    out = cord(out, box(low, vec2f(HALF.x - EDGE, 0.5 * PANEL) + 1.4, 3.0), 1.3, metal(hex(0xE3B65A), 0.2));
    return corners(out, p, 12.0, metal(hex(0xD9B05C), 0.25));
}

// Four in lacquered tweed with dark red cloth.
fn tweed(p: vec2f) -> Ink {
    let t = weave(rot(PI / 4.0) * p, 1.5);
    let stripe = floor((rot(PI / 4.0) * p).x / 1.5);
    var thread = mix(hex(0xC9964A), hex(0xEBC884), t.z);
    thread = mix(thread, hex(0x7A4A1E), 0.85 * step(1.5, abs(stripe) % 3.0) * (1.0 - t.y));
    var out = cloth(thread, 0.35 + 0.65 * t.x);
    let worn = smoothstep(0.0, 26.0, min(HALF.x - abs(p.x), HALF.y - abs(p.y)));
    out.color *= mix(vec3f(0.62, 0.50, 0.36), vec3f(1.0, 0.95, 0.84), worn) * mix(0.84, 1.08, fbm(p * 0.05, 4));
    out.rough = 0.42;
    let f = front(p, false, 4.0, 12.0);
    let w = weave(f.p, 1.5);
    let bar = fill(abs(fract(f.p.x / 9.0) - 0.5) * 9.0 - 0.7);
    var red = mix(mix(hex(0x6A1E19), hex(0xA03A2C), w.z), hex(0xEBC26C), bar * 0.9);
    let silver_ = metal(hex(0xC9CED2), 0.25);
    out = over(out, veil(f, rig(f, vec2f(2.0), silver_), cloth(red, w.x), max(w.x, bar)), fill(f.d));
    return cord(out, f.d + 0.3, 2.4, ink(hex(0x3A2010)));
}

// The British stack: four behind salt-and-pepper cloth, with gold piping.
fn british(p: vec2f) -> Ink {
    let f = front(p, false, 3.0, 2.0);
    let w = weave(f.p, 2.4);
    let salt = mix(hex(0xC6BDA6), hex(0xF7F0DB), w.z);
    let pepper = mix(hex(0x0D0D0E), hex(0x2B2A29), w.z);
    let grille = cloth(mix(pepper, salt, w.y), w.x);
    var out = over(bare(), veil(f, rig(f, vec2f(2.0), paper_cap()), grille, w.x), fill(f.d));
    let gold = metal(hex(0xE0B254), 0.25);
    out = cord(out, f.d - 1.4, 2.4, gold);
    let low = p - vec2f(0.0, HALF.y - EDGE - 0.5 * PANEL);
    out = cord(out, box(low, vec2f(HALF.x - EDGE, 0.5 * PANEL) + 1.5, 3.0), 1.4, gold);
    return corners(out, p, 14.0, ink(hex(0x0B0B0C)));
}

// Four behind a punched sheet of steel, held by bolts.
fn mesh(p: vec2f) -> Ink {
    let f = front(p, false, 1.0, 3.0);
    let r = rig(f, vec2f(2.0), metal(hex(0xC9CED4), 0.18));
    var inner = r.ink;
    inner.color *= mix(0.5, 1.0, smoothstep(0.5, -0.5, holes(f.p + vec2f(-0.6, -0.8), 3.7, 1.62)));
    let hole = holes(f.p, 3.7, 1.62);
    var steel = metal(hex(0x3B3F46), 0.3);
    steel.height = 0.4 + 0.5 * smoothstep(0.0, 0.5, hole);
    var out = over(bare(), recess(over(inner, steel, 1.0 - fill(hole)), f), fill(f.d));
    let chrome = metal(hex(0xC8CDD3), 0.18);
    // Straps that cross between the speakers.
    let strap = min(abs(f.p.x), abs(f.p.y)) - 1.9;
    out = over(out, chrome, fill(max(strap, f.d)));
    out = over(out, ink(vec3f(0.004)), line(strap, 0.45) * fill(f.d));
    let hub = length(f.p);
    out = over(out, chrome, fill(hub - 8.0));
    out = over(out, ink(vec3f(0.004)), line(hub - 8.0, 0.5));
    out = over(out, metal(hex(0x2A2D32), 0.3), fill(hub - 5.2));
    let h = abs(f.p);
    out = over(out, chrome, fill(max(h.x * 0.866 + h.y * 0.5, h.y) - 2.9));
    out = over(out, metal(hex(0x6B7178), 0.25), line(f.d - 0.2, 2.2));
    return corners(out, p, 21.0, chrome);
}

// Four behind basket cloth in a cream frame, all in bright covering.
fn basket(p: vec2f) -> Ink {
    let f = front(p, false, 5.0, 3.0);
    let w = weave(f.p, 3.0);
    let q = weave(f.p, 1.0);
    let straw = mix(hex(0x9A6E3E), hex(0xEBC88D), 0.55 * w.y + 0.45 * w.z);
    let grille = cloth(straw * mix(0.86, 1.05, q.x), 0.2 + 0.8 * w.x);
    var out = over(bare(), veil(f, rig(f, vec2f(2.0), paper_cap()), grille, w.x), fill(f.d));
    var frame = ink(hex(0xF3ECDC));
    frame.height = 0.75;
    frame.rough = 0.3;
    out = over(out, frame, line(f.d - 2.0, 3.6));
    out = over(out, ink(hex(0x3A1605)), line(f.d - 2.0, 1.1));
    return corners(out, p, 13.0, ink(hex(0x111113)));
}

// The tower for bass: eight behind silver and blue cloth in an aluminium frame.
fn tower(p: vec2f) -> Ink {
    let f = front(p, false, 5.0, 2.0);
    let w = weave(f.p, 1.7);
    var thread = mix(hex(0xA5AEB6), hex(0xF0F4F6), w.z);
    let i = floor(f.p / 1.7);
    let check = max(step(4.5, abs(i.x) % 6.0) * w.y, step(4.5, abs(i.y) % 6.0) * (1.0 - w.y));
    thread = mix(thread, hex(0x1F55B0), 0.9 * check);
    var grille = cloth(thread, w.x);
    grille.foil = 0.3 * step(0.5, w.z) * (1.0 - check);
    grille.rough = 0.35;
    let dome = metal(hex(0xD5DADF), 0.18);
    var out = over(bare(), veil(f, rig(f, vec2f(2.0, 4.0), dome), grille, w.x), fill(f.d));
    let brushed = 0.85 + 0.15 * noise(vec2f(f.p.x * 0.5, f.p.y * 8.0));
    out = over(out, metal(hex(0xCDD2D7) * brushed, 0.28), line(f.d - 2.0, 4.0));
    out = over(out, ink(vec3f(0.004)), line(f.d, 0.5) + line(f.d - 4.0, 0.5));
    return corners(out, p, 16.0, metal(hex(0xC5CAD0), 0.2));
}
