// A globe drawn in light hovers above its projector, on a panel of dark glass. The
// main knob is at its centre, on the meridian that shines brightest.

const GLOBE: vec2f = vec2f(0.0, -19.5);
const RADIUS: f32 = 35.5;
const TILT: f32 = 0.41;
const NOD: f32 = 0.30;
const FACING: f32 = -32.0;

const ICE: vec3f = vec3f(0.62, 0.93, 1.0);
const CYAN: vec3f = vec3f(0.06, 0.62, 1.0);
const DEEP: vec3f = vec3f(0.02, 0.16, 0.62);

// Coasts, very roughly: strokes from one longitude and latitude to another.
struct Stroke { a: vec2f, b: vec2f, width: f32 }

const LANDS: array<Stroke, 30> = array(
    // Africa and Arabia.
    Stroke(vec2f(-3.0, 19.0), vec2f(28.0, 18.0), 14.0),
    Stroke(vec2f(20.0, 4.0), vec2f(24.0, -21.0), 11.5),
    Stroke(vec2f(22.0, -26.0), vec2f(23.0, -31.0), 4.5),
    Stroke(vec2f(34.0, 5.0), vec2f(47.0, 10.0), 4.0),
    Stroke(vec2f(45.0, -23.0), vec2f(49.0, -14.0), 2.0),
    Stroke(vec2f(42.0, 27.0), vec2f(51.0, 19.0), 7.0),
    // Europe and Asia.
    Stroke(vec2f(-6.0, 40.0), vec2f(-3.0, 41.0), 3.8),
    Stroke(vec2f(3.0, 47.5), vec2f(60.0, 54.0), 6.5),
    Stroke(vec2f(10.0, 45.0), vec2f(17.0, 39.5), 1.3),
    Stroke(vec2f(22.0, 42.0), vec2f(23.0, 38.5), 2.2),
    Stroke(vec2f(29.0, 39.0), vec2f(42.0, 39.0), 2.6),
    Stroke(vec2f(9.0, 61.0), vec2f(24.0, 68.0), 3.6),
    Stroke(vec2f(-3.0, 51.8), vec2f(-4.0, 57.0), 1.9),
    Stroke(vec2f(-8.0, 52.5), vec2f(-7.5, 54.5), 1.2),
    Stroke(vec2f(-21.0, 64.8), vec2f(-17.0, 65.0), 1.5),
    Stroke(vec2f(45.0, 60.0), vec2f(120.0, 60.0), 13.0),
    // South America.
    Stroke(vec2f(-76.0, 6.0), vec2f(-62.0, 5.0), 5.0),
    Stroke(vec2f(-69.0, -4.0), vec2f(-49.0, -9.0), 11.0),
    Stroke(vec2f(-60.0, -15.0), vec2f(-63.0, -34.0), 9.0),
    Stroke(vec2f(-69.0, -38.0), vec2f(-71.0, -52.0), 3.0),
    // North America.
    Stroke(vec2f(-110.0, 47.0), vec2f(-84.0, 45.0), 13.0),
    Stroke(vec2f(-82.0, 41.0), vec2f(-68.0, 46.0), 4.0),
    Stroke(vec2f(-120.0, 62.0), vec2f(-95.0, 60.0), 10.0),
    Stroke(vec2f(-74.0, 56.0), vec2f(-64.0, 53.5), 5.5),
    Stroke(vec2f(-81.5, 30.0), vec2f(-80.8, 26.5), 1.3),
    Stroke(vec2f(-105.0, 27.0), vec2f(-93.0, 17.5), 4.0),
    Stroke(vec2f(-90.0, 15.5), vec2f(-80.0, 8.5), 1.5),
    Stroke(vec2f(-83.5, 22.3), vec2f(-76.0, 20.3), 0.8),
    Stroke(vec2f(-45.0, 64.0), vec2f(-38.0, 77.0), 6.5),
    Stroke(vec2f(-180.0, -86.0), vec2f(180.0, -86.0), 13.0),
);

// Degrees to the nearest coast, negative on land.
fn coast(at: vec2f) -> f32 {
    let q = at + 5.0 * (vec2f(fbm(at * 0.16, 4), fbm(at * 0.16 + 40.0, 4)) - 0.5);
    let narrow = vec2f(max(cos(q.y * PI / 180.0), 0.05), 1.0);
    var near = 99.0;
    for (var i = 0; i < 30; i++) {
        let s = LANDS[i];
        near = min(near, segment(q * narrow, s.a * narrow, s.b * narrow) - s.width);
    }
    return near;
}

// Longitude and latitude, in degrees, of a point on the globe seen from the front.
fn place(n: vec3f) -> vec2f {
    let lean = rot(TILT) * n.xy;
    let north = lean.y * cos(NOD) + n.z * sin(NOD);
    let toward = n.z * cos(NOD) - lean.y * sin(NOD);
    return vec2f(atan2(lean.x, toward), asin(clamp(north, -1.0, 1.0))) * 180.0 / PI + vec2f(FACING, 0.0);
}

// The reverse: where a longitude and latitude is, with its nearness as z.
fn project(at: vec2f) -> vec3f {
    let a = (at - vec2f(FACING, 0.0)) * PI / 180.0;
    let v = vec3f(sin(a.x) * cos(a.y), sin(a.y), cos(a.x) * cos(a.y));
    let y = v.y * cos(NOD) - v.z * sin(NOD);
    let z = v.z * cos(NOD) + v.y * sin(NOD);
    let flat_ = rot(-TILT) * vec2f(v.x, y);
    return vec3f(flat_.x, -flat_.y, z);
}

// A thin line of light with its halo.
fn ray(d: f32, width: f32) -> f32 {
    let far = d / (width * 3.2);
    return line(d, width) + 0.20 * exp(-far * far);
}

// Lines every fifteen degrees, no thinner at the rim.
fn mesh(at: vec2f, z: f32) -> f32 {
    let off = abs(fract(at / 15.0 + 0.5) - 0.5) * 15.0 * PI / 180.0 * RADIUS;
    let slant = max(z, 0.22);
    let along = ray(off.x * cos(at.y * PI / 180.0) * slant, 0.17) * step(abs(at.y), 75.5);
    return max(along, ray(off.y * slant, 0.17));
}

// The land as rows of little lamps.
fn lamps(at: vec2f, z: f32) -> vec2f {
    let row = 3.1;
    let lat = (floor(at.y / row) + 0.5) * row;
    let count = max(floor(360.0 * cos(lat * PI / 180.0) / row), 1.0);
    let pitch = 360.0 / count;
    let lon = (floor(at.x / pitch) + 0.5) * pitch;
    let center = vec2f(lon, lat);
    let gap = (at - center) * vec2f(cos(lat * PI / 180.0), 1.0);
    let wrapped = vec2f(lon - 360.0 * round(lon / 360.0), lat);
    let on = step(coast(wrapped), 0.0);
    let d = length(gap) * PI / 180.0 * RADIUS;
    let bright = 0.45 + 0.75 * pow(hash21(floor(center * 3.0)), 3.0);
    return vec2f(smoothstep(0.78, 0.45, d), exp(-d * d * 0.7) * 0.4) * on * bright;
}

// Light of the globe at `q` from its centre.
fn globe(q: vec2f) -> vec3f {
    let u = q / RADIUS;
    let r = length(u);
    var out = vec3f(0.0);
    // The air around it, brightest on the side of the morning.
    let morning = saturate(0.55 + 0.6 * dot(u / max(r, 0.01), vec2f(-0.70, -0.71)));
    let rim = (r - 1.0) * RADIUS;
    if r < 1.0 {
        let z = sqrt(1.0 - r * r);
        let front = place(vec3f(u.x, -u.y, z));
        let back = place(vec3f(u.x, -u.y, -z));
        out += DEEP * (0.16 + 0.55 * pow(1.0 - z, 1.6));
        out += CYAN * 0.10 * mesh(back, z);
        out += CYAN * 0.46 * mesh(front, z);
        let lamp = lamps(front, z) * smoothstep(0.02, 0.35, z);
        out += mix(CYAN, ICE, 0.62) * lamp.x + CYAN * lamp.y;
        // The one that gave the pedal its name.
        let prime = abs(front.x) * PI / 180.0 * RADIUS * cos(front.y * PI / 180.0) * max(z, 0.22);
        out += ICE * 1.25 * line(prime, 0.42) + CYAN * 0.75 * exp(-prime * prime * 0.35);
        out += CYAN * (0.25 + 0.95 * morning) * pow(1.0 - z, 3.2);
    }
    out += ICE * (0.30 + 0.9 * morning) * line(rim, 0.34);
    out += CYAN * (0.12 + 0.60 * morning) * exp(-max(rim, 0.0) * 0.42) * step(0.0, rim);
    return out;
}

// Signals that leap from town to town.
fn signals(q: vec2f) -> vec3f {
    let from_ = array(vec2f(-74.0, 41.0), vec2f(-47.0, -23.0), vec2f(-118.0, 34.0));
    let to = array(vec2f(0.0, 51.0), vec2f(-9.0, 39.0), vec2f(-74.0, 41.0));
    var near = 99.0;
    var bead = 99.0;
    for (var k = 0; k < 3; k++) {
        let a = project(from_[k]);
        let b = project(to[k]);
        let high = 0.10 + 0.17 * length(a - b);
        var last = a.xy * RADIUS;
        for (var n = 1; n <= 18; n++) {
            let t = f32(n) / 18.0;
            let v = normalize(mix(a, b, t)) * (1.0 + high * 4.0 * t * (1.0 - t));
            let next = v.xy * RADIUS;
            near = min(near, segment(q, last, next));
            if n == 8 + 2 * k { bead = min(bead, length(q - next)); }
            last = next;
        }
        bead = min(bead, min(length(q - a.xy * RADIUS), length(q - b.xy * RADIUS)));
    }
    return ICE * (0.8 * line(near, 0.26) + fill(bead - 0.62)) + CYAN * (0.35 * exp(-near * near * 0.9) + 0.8 * exp(-bead * bead * 0.35));
}

fn panel(p: vec2f) -> Ink {
    // Smoked glass over a fine raster, lit from within around the globe.
    let away = length((p - GLOBE) / vec2f(1.0, 1.1));
    var c = mix(hex(0x0B1B3A), hex(0x03060F), smoothstep(18.0, 72.0, away));
    let cell = abs(fract(p / 3.0) - 0.5) * 3.0;
    let dot_ = length(cell - 1.5 + 0.0);
    c += hex(0x1C6FC0) * 0.34 * smoothstep(0.42, 0.18, dot_) * smoothstep(78.0, 34.0, away);
    // A clean sheen across the glass.
    let sheen = smoothstep(9.0, -9.0, abs(p.x * 0.80 + p.y * 0.60 + 41.0) - 13.0);
    c += hex(0x2A5CA8) * 0.10 * sheen;
    var i = ink(c);
    i.rough = 0.10;
    i.height = 0.4;
    return i;
}

fn paint(p: vec2f) -> Ink {
    var out = panel(p);
    let q = p - GLOBE;
    let r = length(q);
    var light = vec3f(0.0);

    // Rings of a scale around the globe, open at the bottom for the beam.
    let turn = atan2(q.x, -q.y);
    let open = smoothstep(2.35, 2.20, abs(turn));
    let mark = turn / (PI / 60.0);
    let tick = abs(mark - round(mark)) * PI / 60.0 * r;
    let major = step(abs(fract(round(mark) / 5.0 + 0.5) - 0.5), 0.05);
    let band = step(38.4, r) * step(r, mix(39.3, 40.4, major));
    light += CYAN * mix(0.5, 1.1, major) * line(tick, 0.26) * band * open;
    let sweep = smoothstep(-2.0, 0.4, turn) * step(turn, 0.4);
    light += mix(CYAN, ICE, sweep) * sweep * ray(r - 41.4, 0.36) * 0.9;
    light += CYAN * 0.45 * ray(r - 41.4, 0.18) * smoothstep(0.7, 0.9, turn) * open;

    // The projector and its beam.
    let lens = p - vec2f(0.0, 25.0);
    let up = saturate((25.0 - p.y) / 24.0);
    let wide = mix(9.0, 27.0, up);
    let beam = smoothstep(wide, wide * 0.35, abs(p.x)) * step(p.y, 25.0) * pow(1.0 - up, 1.4);
    light += CYAN * 0.55 * beam;
    light += globe(q);
    light += signals(q);

    let plate = length(lens / vec2f(13.0, 4.2));
    out.color *= mix(0.35, 1.0, smoothstep(0.9, 1.45, plate));
    let steel = mix(hex(0x8FA9C4), hex(0x1D2A3C), smoothstep(-3.0, 3.5, lens.y));
    out = over(out, plated(steel, 0.85, 0.16), fill((plate - 1.0) * 4.2));
    var glass = ink(hex(0x051228));
    glass.rough = 0.05;
    let eye = length(lens / vec2f(10.4, 3.0));
    light *= 1.0 - fill((plate - 1.0) * 4.2);
    out = over(out, glass, fill((eye - 1.0) * 3.0));
    light += ICE * 1.1 * exp(-pow((eye - 0.86) * 9.0, 2.0)) + CYAN * 0.8 * exp(-eye * eye * 2.2);

    // The big knob has the core of the globe to itself.
    let label = box(q - vec2f(0.0, 17.8), vec2f(7.4, 2.6), 2.6);
    let clear = smoothstep(15.0, 19.0, r) * smoothstep(-0.2, 1.6, label);
    light *= mix(0.10, 1.0, clear);
    let core = r - 17.2;
    let dark = hex(0x050B18);
    let silver = hex(0xB9D4EE);
    out = knob_well(out, q, 13.0, 7.4, dark, silver);
    light += (ICE * 0.95 * line(core, 0.5) + CYAN * 0.5 * exp(-core * core * 0.20)) * smoothstep(0.0, 0.8, label);
    for (var n = 0; n < 2; n++) {
        let v = p - vec2f(33.0 * (2.0 * f32(n) - 1.0), 23.5);
        let well = min(length(v) - 12.0, box(v - vec2f(0.0, 13.0), vec2f(9.0, 3.6), 2.0));
        light *= smoothstep(-0.5, 2.0, well);
        out = knob_well(out, v, 8.0, 7.6, dark, silver);
        let ring = length(v) - 11.4;
        let tab = box(v - vec2f(0.0, 12.8), vec2f(7.6, 2.6), 2.6);
        light += CYAN * (0.8 * line(ring, 0.36) + 0.25 * exp(-ring * ring * 0.5)) * smoothstep(0.0, 0.8, tab);
    }

    // Below, the name stands on clear dark glass, under a line of light.
    let under = smoothstep(38.5, 40.5, p.y);
    light *= 1.0 - under;
    let rule = abs(p.y - 40.8);
    light += CYAN * 0.55 * line(rule, 0.24) * smoothstep(46.0, 30.0, abs(p.x));

    let edge = -box(p, HALF - 1.6, 5.0);
    light *= smoothstep(-0.5, 1.5, edge);
    out = over(out, plated(hex(0x9DB6D0), 0.9, 0.14), line(edge, 0.55));
    let shown = vec3f(1.0) - exp(-light * 1.15);
    out.color = max(out.color, vec3f(0.0)) * (1.0 - 0.6 * max(shown.r, max(shown.g, shown.b))) + shown * 0.92;
    out.glow = shown * 0.55;
    return out;
}
