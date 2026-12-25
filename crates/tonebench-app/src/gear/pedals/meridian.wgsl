// A globe in its brass meridian stands on a mahogany desk. A sea chart hangs behind.

const GLOBE: vec2f = vec2f(0.0, -26.0);
const RADIUS: f32 = 26.0;
const DESK: f32 = 8.0;
const TILT: f32 = 0.41;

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

fn brass(shade: f32) -> Ink {
    var i = ink(hex(0xE0AE52) * shade);
    i.foil = 0.85;
    i.rough = 0.26;
    i.height = 0.9;
    return i;
}

fn chart(p: vec2f) -> Ink {
    let stain = fbm(p * 0.045 + 7.0, 5);
    var c = mix(hex(0xF1DDAE), hex(0xC99E62), smoothstep(0.35, 0.80, stain));
    c *= 0.93 + 0.12 * fbm(p * vec2f(1.6, 0.5), 3);
    let pen = hex(0x6B3E22);
    // An unknown coast with shaded water, and soundings.
    let shore = 40.0 * (fbm(p * 0.026 + vec2f(3.1, 8.4), 6) - 0.53);
    let land = fill(-shore);
    c = mix(c, hex(0xD8B878), 0.55 * land);
    c = mix(c, pen, 0.75 * line(shore, 0.35));
    let hatch = line(abs(fract(p.y * 0.9) - 0.5) / 0.9, 0.22);
    c = mix(c, hex(0x4F7F8C), 0.55 * hatch * (1.0 - land) * smoothstep(-3.0, -0.2, shore));
    // Rhumb lines leave two roses for every wind.
    for (var n = 0; n < 2; n++) {
        let rose = array(vec2f(-37.0, -47.0), vec2f(37.5, -9.0))[n];
        let v = p - rose;
        let r = length(v);
        let wind = atan2(v.y, v.x) / (PI / 8.0);
        let off = abs(wind - round(wind)) * PI / 8.0 * r;
        c = mix(c, hex(0xA5472E), 0.5 * line(off, 0.16) * step(7.2, r));
        // The rose: eight points, light on one side.
        let point = atan2(v.x, -v.y) / (PI / 4.0);
        let lean = (point - round(point)) * PI / 4.0;
        let long = select(4.6, 6.8, abs(fract(round(point) * 0.5)) < 0.25);
        let leaf = abs(lean) * r - 1.25 * (1.0 - r / long) * smoothstep(0.0, 1.2, r);
        let dyed = select(hex(0xE9C97C), hex(0x8E2F24), lean > 0.0);
        c = mix(c, dyed, fill(max(leaf, r - long)));
        c = mix(c, pen, line(r - 7.1, 0.25));
        c = mix(c, pen, line(r - 3.4, 0.16) * step(0.0, leaf));
    }
    // A scale of degrees along the edge.
    let edge = min(HALF.x - abs(p.x), p.y + HALF.y);
    let along = select(p.x, p.y, HALF.x - abs(p.x) < p.y + HALF.y);
    let checker = step(0.5, fract(along / 8.0));
    c = mix(c, mix(hex(0xF1DDAE), pen, checker), fill(abs(edge - 3.2) - 0.55));
    c = mix(c, pen, line(edge - 2.5, 0.2) + line(edge - 4.0, 0.2));
    var i = ink(c * (0.80 + 0.26 * smoothstep(60.0, 0.0, distance(p, vec2f(-22.0, -40.0)))));
    i.rough = 0.75;
    i.height = 0.25 + 0.06 * stain;
    return i;
}

fn sphere(q: vec2f) -> Ink {
    let u = q / RADIUS;
    let z = sqrt(max(1.0 - dot(u, u), 0.0));
    let normal = vec3f(u.x, -u.y, z);
    // The axis leans to the right; the eye is a little north of the equator.
    let lean = rot(TILT) * normal.xy;
    let nod = 0.26;
    let north = lean.y * cos(nod) + z * sin(nod);
    let toward = z * cos(nod) - lean.y * sin(nod);
    let at = vec2f(atan2(lean.x, toward) * 180.0 / PI - 27.0, asin(clamp(north, -1.0, 1.0)) * 180.0 / PI);
    let d = coast(at);
    let land = smoothstep(0.35, -0.35, d);
    let hills = fbm(at * 0.14 + 3.0, 5);
    var sea = mix(hex(0x2D7FA6), hex(0x123F73), smoothstep(0.5, 9.0, d));
    sea = mix(sea, hex(0x8CC3C4), 0.55 * smoothstep(1.8, 0.2, d));
    // Dry belts, rain forests, northern woods, ice.
    let north_or_south = abs(at.y + 6.0 * (hills - 0.5));
    var soil = mix(hex(0x5B8F45), hex(0xE0B765), smoothstep(8.0, 17.0, north_or_south) * smoothstep(38.0, 29.0, north_or_south));
    soil = mix(soil, hex(0x8FA259), smoothstep(34.0, 46.0, north_or_south));
    soil = mix(soil, hex(0xF3F0E4), smoothstep(62.0, 70.0, north_or_south));
    soil *= 0.72 + 0.55 * hills;
    var c = mix(sea, soil, land);
    c = mix(c, hex(0x5A3218), 0.7 * line(d, 0.55));
    // Meridians and parallels every fifteen degrees.
    let step_ = abs(fract(at / 15.0 + 0.5) - 0.5) * 15.0;
    let wide = 0.36 / max(z, 0.35);
    let mesh = max(smoothstep(wide, 0.5 * wide, step_.x * cos(at.y * PI / 180.0)) * step(abs(at.y), 75.0), smoothstep(wide, 0.5 * wide, step_.y));
    c = mix(c, hex(0xF0D59A), 0.42 * mesh);
    c = mix(c, hex(0xD9A548), smoothstep(0.7, 0.3, abs(at.y)));
    // Lamp from the upper left, with the room in the varnish.
    let sun = saturate(dot(normal, normalize(vec3f(-0.52, 0.58, 0.63))));
    c *= 0.20 + 1.02 * sun;
    c += hex(0x7FB2E0) * 0.16 * pow(1.0 - z, 2.0) * smoothstep(-0.2, 0.9, u.x);
    c += vec3f(1.0, 0.95, 0.84) * (0.55 * pow(sun, 90.0) + 0.13 * pow(sun, 12.0));
    var i = ink(min(c, vec3f(1.0)));
    i.glow = c * hex(0xFFD9A0) * 0.10;
    i.height = 0.45 + 0.45 * z + 0.04 * land;
    i.rough = 0.22;
    return i;
}

fn desk(p: vec2f) -> Ink {
    let grain = fbm(vec2f(p.x * 0.035 + 1.5 * fbm(p * 0.05, 3), p.y * 0.75), 5);
    let fine = noise(vec2f(p.x * 0.35, p.y * 5.0));
    var c = mix(hex(0x34150C), hex(0x8A4323), smoothstep(0.25, 0.78, grain)) * (0.86 + 0.22 * fine);
    c *= 1.0 + 0.55 * exp(-abs(p.y - DESK - 6.0) * 0.12) * smoothstep(60.0, 0.0, abs(p.x + 14.0));
    var i = ink(c);
    i.rough = 0.3;
    i.height = 0.3 + 0.05 * grain;
    return i;
}

fn paint(p: vec2f) -> Ink {
    var out = chart(p);
    let q = p - GLOBE;
    // The globe's shadow on the wall.
    out.color *= 1.0 - 0.55 * smoothstep(9.0, -7.0, length(q - vec2f(7.0, 7.0)) - RADIUS - 3.0);
    out = over(out, desk(p), fill(DESK - p.y));
    var rail = brass(0.75 + 0.35 * smoothstep(DESK + 0.8, DESK - 0.6, p.y));
    out = over(out, rail, fill(abs(p.y - DESK) - 0.55));

    // The foot, turned from the same wood, and its shadow.
    let foot = p - vec2f(0.0, DESK + 1.2);
    out.color *= 1.0 - 0.6 * smoothstep(1.25, 0.6, length((foot - vec2f(4.0, 2.2)) / vec2f(19.0, 4.2)));
    let plate = box(foot, vec2f(15.0, 1.5), 1.4);
    var wood = ink(mix(hex(0x5E2814), hex(0xB4683A), smoothstep(12.0, -12.0, foot.x + 4.0)) * (1.15 - 0.3 * foot.y));
    wood.height = 0.8;
    wood.rough = 0.25;
    out = over(out, wood, fill(plate));
    let upper = box(foot + vec2f(0.0, 2.3), vec2f(9.0, 1.1), 1.0);
    out = over(out, brass(1.1 - 0.04 * abs(foot.x + 3.0)), fill(upper));

    let stem = abs(p.x) - 2.2 - 1.6 * pow(saturate((p.y - DESK + 5.0) / 4.0), 2.0);
    out = over(out, brass(1.1 - 0.12 * abs(p.x + 0.8)), fill(max(stem, max(p.y - DESK, 1.0 - p.y))));

    // The brass ring that carries the axis, in the plane of the picture.
    let r = length(q);
    let ring = abs(r - RADIUS - 2.7) - 1.6;
    let turn = atan2(q.x, -q.y);
    let round_ = 1.0 - pow((r - RADIUS - 2.7) / 1.6, 2.0);
    var hoop = brass(0.62 + 0.42 * saturate(dot(q / max(r, 0.1), vec2f(-0.6, -0.75)) * 0.5 + 0.5) + 0.14 * round_);
    let mark = turn / (PI / 36.0);
    let tick = abs(mark - round(mark)) * PI / 36.0 * r - 0.09;
    let long = select(0.1, 0.75, abs(fract(round(mark) / 3.0)) < 0.1);
    hoop.color = mix(hoop.color, hex(0x3A2210), 0.85 * fill(max(tick, RADIUS + 2.9 - long - r)));
    out = over(out, hoop, fill(ring));

    out = over(out, sphere(q), fill(r - RADIUS));
    out.color *= 1.0 - 0.45 * line(r - RADIUS - 0.4, 1.0);
    // Pins at the poles.
    let axis = rot(-TILT) * q;
    let pin = box(vec2f(axis.x, abs(axis.y) - RADIUS - 2.8), vec2f(1.25, 2.6), 0.8);
    out = over(out, brass(1.1 - 0.25 * axis.x), fill(pin));

    // Compass dials for the knobs, on little plates of brass.
    for (var n = 0; n < 3; n++) {
        let v = p - vec2f(32.0 * (f32(n) - 1.0), 20.5);
        let len = length(v);
        let label = box(v - vec2f(0.0, 13.4), vec2f(select(7.0, 7.6, n == 2), 2.5), 1.1);
        let shape = min(len - 11.6, label);
        out.color *= 1.0 - 0.5 * smoothstep(1.8, 0.0, shape - 0.3);
        out = over(out, brass(1.0), fill(shape - 0.45));
        var dial = ink(hex(0x101D38));
        dial.height = 0.7;
        dial.rough = 0.4;
        out = over(out, dial, fill(shape));
        let a = atan2(v.x, -v.y) / (PI / 6.0);
        let hour = abs(a - round(a)) * PI / 6.0 * len - 0.18;
        let scale = max(hour, abs(len - 10.4) - 0.75);
        out = over(out, ink(hex(0xFFEBC2)), fill(scale) * step(abs(round(a)), 5.1));
    }
    return out;
}
