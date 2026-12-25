// The cut shell of a nautilus above a reef. Its walls follow a logarithmic spiral
// that grows threefold with every turn.

const HEART: vec2f = vec2f(-10.0, -16.5);
/// Growth for every radian, and where the opening is.
const GROWTH: f32 = 0.175;
const MOUTH: f32 = 0.62;
const REACH: f32 = 49.0;

fn put(under: Ink, color: vec3f, amount: f32, height: f32, rough: f32) -> Ink {
    var i = ink(color);
    i.height = height;
    i.rough = rough;
    return over(under, i, amount);
}

// Sunlight from above, bent by the waves.
fn water(p: vec2f) -> vec3f {
    let depth = smoothstep(-64.0, 62.0, p.y);
    var c = mix(hex(0x58C6D8), hex(0x0D5C8C), smoothstep(0.0, 0.45, depth));
    c = mix(c, hex(0x062746), smoothstep(0.35, 1.0, depth));
    let sun = p - vec2f(26.0, -92.0);
    let a = atan2(sun.x, sun.y);
    let rays = noise(vec2f(a * 13.0, 2.0)) * 0.6 + noise(vec2f(a * 31.0, 7.0)) * 0.4;
    c += hex(0xC8FFF0) * smoothstep(0.45, 0.85, rays) * 0.42 * smoothstep(30.0, -60.0, p.y);
    c += hex(0xE8FFF4) * 0.32 * exp(-length(sun) * 0.030);
    // The net of light under the surface.
    let q = vec2f(p.x * 0.10, p.y * 0.26) + 0.6 * vec2f(noise(p * 0.12), noise(p * 0.12 + 7.0));
    let net = pow(1.0 - abs(2.0 * noise(q) - 1.0), 9.0) + pow(1.0 - abs(2.0 * noise(q * 1.7 + 4.0) - 1.0), 9.0);
    c += hex(0xE4FFF6) * net * 0.40 * smoothstep(-38.0, -62.0, p.y);
    return c;
}

fn fish(under: Ink, p: vec2f, at: vec2f, size: f32, far: f32) -> Ink {
    let q = rot(-0.12) * (p - at) / size;
    let body = (length(vec2f(q.x, q.y * 2.3 + 0.12 * q.x * q.x)) - 1.0) * 0.45;
    let tail = max(abs(q.y) - 0.42 * (q.x - 0.72), abs(q.x - 1.12) - 0.36);
    let fin = max(abs(q.x - 0.05 - 0.4 * (q.y + 0.5)) - 0.38, abs(q.y + 0.47) - 0.16);
    let d = min(min(body, tail), fin) * size;
    var c = mix(hex(0xFFD24A), hex(0xE8781E), smoothstep(-0.35, 0.4, q.y));
    c = mix(c, hex(0xFFF6DA), smoothstep(0.10, 0.04, abs(q.x + 0.30)) + smoothstep(0.09, 0.03, abs(q.x - 0.36)));
    c = mix(c, hex(0x10202C), smoothstep(0.10, 0.06, length(q - vec2f(-0.66, -0.07))));
    return put(under, mix(c, hex(0x2B8FB0), far) * (1.0 - 0.25 * far), fill(d), 0.35, 0.35);
}

// Stone and coral at the bottom, in three depths.
fn reef(under: Ink, p: vec2f) -> Ink {
    var out = under;
    for (var i = 0; i < 3; i++) {
        let f = f32(i);
        let side = smoothstep(4.0, 54.0, abs(p.x + 6.0 - 5.0 * f));
        let top = 27.0 + 6.0 * f - 15.0 * side - 11.0 * (fbm(vec2f(p.x * 0.055 + 9.0 * f, f), 5) - 0.4);
        let d = top - p.y;
        let lump = fbm(p * 0.20 + 5.0 * f, 5);
        let lit = lump - fbm(p * 0.20 + 5.0 * f + vec2f(0.08, -0.16), 5);
        var c = mix(hex(0x1E7C98), hex(0x0A3350), f * 0.5) * (0.55 + 0.75 * lump);
        c += hex(0x9CF0E4) * saturate(lit * 3.0) * (0.40 - 0.10 * f);
        c += hex(0xB8FFF0) * 0.30 * smoothstep(-1.6, 0.0, d);
        out = put(out, c, fill(d), 0.12 + 0.08 * f + 0.15 * lump, 0.7);
        // Branching corals and sea fans grow out of it.
        for (var k = 0; k < 4; k++) {
            let h = hash22(vec2f(f32(k) + 3.0, f + 11.0));
            let x = (f32(k & 1) * 2.0 - 1.0) * (27.0 + 23.0 * h.x);
            let foot = vec2f(x, 27.0 + 6.0 * f - 15.0 * smoothstep(4.0, 54.0, abs(x + 6.0 - 5.0 * f)) + 2.5);
            let q = (p - foot) / (0.8 + 0.5 * h.y);
            let r = length(q);
            let a = atan2(q.x, -q.y) + 0.09 * sin(r * 0.32 + h.x * 9.0);
            // Every few millimetres each branch forks.
            let level = floor(r / 3.4);
            let forks = 3.0 * exp2(min(level, 2.0));
            let spread = 0.95;
            let t = fract(a / spread * forks * 0.5 + 0.5) - 0.5;
            let branch = abs(t) * r * spread * 2.0 / forks - mix(0.62, 0.36, r / 13.0) * (0.85 + 0.3 * noise(p * 1.3));
            let coral = max(max(branch, abs(a) - spread), r - 11.0 - 2.5 * noise(vec2f(a * 5.0, h.x * 30.0)));
            let hue = select(hex(0xFF7E68), hex(0xF2B0C8), h.y > 0.5);
            let tone = mix(hue, hex(0x1B6A88), 0.55 - 0.24 * f) * (0.55 + 0.05 * r);
            out = put(out, tone, fill(coral) * step(0.3, r), 0.45, 0.6);
        }
    }
    return out;
}

// Mother of pearl.
fn pearl(t: f32) -> vec3f {
    let glint = 0.5 + 0.5 * cos(TAU * (t + vec3f(0.0, 0.22, 0.45)));
    return mix(hex(0xFFF3E0), glint, 0.20);
}

fn shell(under: Ink, p: vec2f) -> Ink {
    let q = p - HEART;
    let r = max(length(q), 0.01);
    let turn = atan2(q.y, q.x);
    let start = REACH * exp(-GROWTH * (MOUTH + TAU));
    let u = (log(r / start) - GROWTH * turn) / (TAU * GROWTH);
    let whorl = floor(u);
    let f = u - whorl;
    // How far along the spiral, counted back to the opening.
    let along = turn + TAU * whorl;
    let inner = start * exp(GROWTH * along);
    let wide = inner * (exp(TAU * GROWTH) - 1.0);
    let rise = (r - inner) / wide;
    // The lip bulges forward in its middle.
    let lip = MOUTH + 0.22 * sin(PI * rise);
    let to_lip = (along - lip) * r;
    var out = under;
    // Outside: the distance to the widest whorl that is there.
    let last = floor((MOUTH - turn) / TAU);
    let edge = start * exp(GROWTH * (turn + TAU * (last + 1.0)));
    out.color *= mix(0.55, 1.0, smoothstep(-1.0, 6.0, r - edge - 1.0));
    if along > lip + 0.05 {
        return out;
    }
    let inside = fill(to_lip);
    let wall = max(0.55, 0.050 * wide);
    let to_wall = min(r - inner, inner + wide - r);

    // Inside a chamber: a round hollow, dark where it goes deep, warm at its edges.
    let room = TAU / 18.0;
    let bow = along + 0.42 * sin(PI * rise) + 0.12 * rise;
    let last_wall = MOUTH - 1.62;
    let step_ = bow / room;
    let near = abs(fract(step_ + 0.5) - 0.5) * room * r;
    let is_room = smoothstep(0.02, -0.02, bow - last_wall);
    let id = floor(step_);
    let within = min(to_wall - wall, mix(20.0, min(near, (1.0 - fract(step_)) * room * r), is_room));
    let hollow = saturate(within / (0.24 * wide));
    var c = mix(hex(0xFFD9A8), hex(0xC4683C), smoothstep(0.0, 0.45, hollow));
    c = mix(c, hex(0x54203A), smoothstep(0.35, 1.0, hollow));
    c *= 0.84 + 0.32 * hash1(id + 40.0) * is_room;
    // Light falls in from the upper right, onto the lower left of each.
    let light = normalize(vec2f(0.6, -0.8));
    c += hex(0xFFE6BE) * 0.34 * (1.0 - hollow) * saturate(-dot(q / r, light) * (rise - 0.5) * 2.0);
    c = mix(c, pearl(r * 0.05 + turn), 0.24 * (1.0 - hollow));
    // The living chamber is wide and smooth.
    let big = 1.0 - is_room;
    var hall = mix(hex(0xFFEBD0), hex(0xD88A5E), smoothstep(0.05, 0.55, rise * (1.0 - rise) * 4.0));
    hall = mix(hall, hex(0x7A3040), 0.80 * smoothstep(0.35, 1.0, rise * (1.0 - rise) * 4.0) * smoothstep(MOUTH + 0.2, last_wall + 0.3, along));
    hall *= 0.93 + 0.09 * sin(along * 46.0 + 4.0 * rise);
    hall = mix(hall, pearl(rise * 0.9 + along * 0.4), 0.30);
    c = mix(c, hall, big);
    out = put(out, c, inside, 0.42 - 0.22 * hollow, 0.35);

    // Walls between the chambers.
    let ridge = is_room * fill(near - 0.026 * wide);
    var white = pearl(rise * 1.3 + along) * (0.80 + 0.25 * saturate(dot(q / r, light)));
    out = put(out, white, ridge * inside, 0.72, 0.2);
    // The spiral wall, brown outside.
    white = pearl(along * 0.8 + r * 0.03) * (0.82 + 0.24 * saturate(dot(q / r, light)));
    let outer = inner + wide - r;
    out = put(out, white, fill(to_wall - wall) * inside, 0.80, 0.18);
    let rim = 0.40 * wall;
    let free = step(lip, along + TAU);
    let flame = smoothstep(0.35, 0.60, noise(vec2f(along * 6.5, 3.0)) + 0.18 * noise(vec2f(along * 30.0, r)));
    out = put(out, mix(hex(0xF6E2C4), hex(0xB04A24), flame), fill(outer - rim) * inside * free, 0.72, 0.3);
    // A bright lip.
    return put(out, hex(0xFFF4E2), fill(abs(to_lip + 0.45) - 0.45) * step(0.0, rise), 0.82, 0.2);
}

fn paint(p: vec2f) -> Ink {
    let sea = water(p);
    var out = ink(sea);
    out.glow = sea * 0.20 * smoothstep(20.0, -60.0, p.y);
    out.height = 0.05;
    out.rough = 0.4;
    // A shoal in the distance.
    for (var i = 0; i < 9; i++) {
        let h = hash22(vec2f(f32(i), 21.0));
        let at = vec2f(-43.0 + 34.0 * h.x, -56.0 + 15.0 * h.y + 0.12 * 34.0 * h.x);
        out = fish(out, p, at, 1.5 + 0.8 * h.x, 0.80);
    }
    out = reef(out, p);
    out = shell(out, p);
    out = fish(out, p, vec2f(35.0, 21.0), 4.6, 0.0);
    out = fish(out, p, vec2f(43.5, 27.0), 3.3, 0.12);
    // Bubbles.
    for (var i = 0; i < 10; i++) {
        let h = hash22(vec2f(f32(i), 5.0));
        let q = p - vec2f(41.0 + 3.0 * sin(f32(i) * 1.7), 13.0 - 7.6 * f32(i) - 4.0 * h.y);
        let size = 0.6 + 1.1 * h.x;
        let d = length(q) - size;
        out = put(out, mix(sea, hex(0xE6FFFF), 0.6 * smoothstep(-0.7 * size, 0.0, d)), 0.75 * fill(d), 0.6, 0.1);
        out = put(out, vec3f(1.0), fill(length(q - vec2f(0.3, -0.35) * size) - 0.20 * size), 0.7, 0.1);
    }

    // The scale around the knob.
    let s = p - HEART;
    let l = length(s);
    out.color *= mix(0.45, 1.0, smoothstep(13.5, 17.0, l));
    out.glow *= smoothstep(13.5, 17.0, l);
    out = put(out, hex(0xFFF0D8), fill(l - 14.6), 0.85, 0.2);
    out = put(out, hex(0x0A2E48), fill(l - 13.9), 0.3, 0.45);
    let t = atan2(s.x, -s.y) / (PI / 12.0);
    let m = round(t);
    let long = select(0.45, 0.95, (i32(abs(m)) & 1) == 0);
    out = put(out, hex(0xFFF0D8), fill(max(abs(t - m) * PI / 12.0 * l - 0.17, abs(l - 13.1 + long) - long)) * step(abs(m), 10.1) * step(11.4, l), 0.4, 0.4);
    let plate = box(s - vec2f(0.0, 15.3), vec2f(8.8, 2.6), 2.6);
    out = put(out, hex(0xFFF0D8), fill(plate - 0.6), 0.85, 0.2);
    out = put(out, hex(0x0A2E48), fill(plate), 0.4, 0.45);

    // Dark water under the name.
    let name = box(p - vec2f(-15.0, 44.5), vec2f(24.0, 4.0), 4.0);
    let calm = 1.0 - smoothstep(0.0, 12.0, name);
    out.color = mix(out.color, hex(0x04203A), 0.80 * calm);
    out.height = mix(out.height, 0.1, calm);
    return out;
}
