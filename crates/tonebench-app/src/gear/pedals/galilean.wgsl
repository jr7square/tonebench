// Jupiter with its bands, belts and storms, and its four large moons around the
// knob: Io, Europa, Ganymede and Callisto.

const PLANET: vec2f = vec2f(45.0, -3.0);
const RADIUS: f32 = 52.0;
const TILT: f32 = 0.16;
const KNOB: vec2f = vec2f(-34.5, -22.0);
const ORBIT: f32 = 24.4;
// Towards the sun, out of the page.
const SUN: vec3f = vec3f(-0.62, -0.42, 0.66);

// Colour of the cloud tops at one height between the poles.
fn belt(lat: f32) -> vec3f {
    let stops = array(
        vec2f(-1.00, 0.0), vec2f(-0.78, 0.0), vec2f(-0.66, 1.0), vec2f(-0.56, 3.0), vec2f(-0.46, 1.0),
        vec2f(-0.36, 2.0), vec2f(-0.31, 4.0), vec2f(-0.15, 5.0), vec2f(-0.10, 2.0), vec2f(0.02, 2.0),
        vec2f(0.09, 2.0), vec2f(0.14, 4.0), vec2f(0.31, 5.0), vec2f(0.36, 1.0), vec2f(0.50, 2.0),
        vec2f(0.57, 3.0), vec2f(0.64, 1.0), vec2f(0.76, 0.0), vec2f(1.00, 0.0),
    );
    var tones = array(hex(0x7E8791), hex(0xCDB99C), hex(0xF8EBD2), hex(0xB98B65), hex(0xA85B38), hex(0xC77F4F));
    var color = tones[0];
    for (var i = 0; i < 18; i++) {
        let a = stops[i];
        let b = stops[i + 1];
        let t = smoothstep(a.x, b.x, lat);
        if lat >= a.x {
            color = mix(tones[i32(a.y)], tones[i32(b.y)], t);
        }
    }
    return color;
}

// The disc from longitude and latitude, both in radians.
fn clouds(at: vec2f) -> vec3f {
    // The great storm in the south, wider than high.
    let spot = (at - vec2f(-0.42, 0.40)) / vec2f(0.27, 0.135);
    let far = length(spot);
    // Winds part around it.
    let push = exp(-max(far - 0.9, 0.0) * 1.7);
    var lat = at.y - 0.055 * push * clamp(spot.y, -1.0, 1.0) * smoothstep(0.2, 1.1, far);
    var lon = at.x;
    // Eddies along the edges of the belts, more of them behind the storm.
    let wake = smoothstep(-0.35, 0.1, at.x) * smoothstep(1.0, 0.45, at.x) * exp(-pow((at.y - 0.33) / 0.10, 2.0));
    let rough = 0.55 + 0.9 * wake + 0.5 * smoothstep(0.16, 0.06, abs(abs(at.y + 0.02) - 0.14));
    let a = fbm(vec2f(lon * 4.5 + 3.0, lat * 17.0), 5) - 0.5;
    let b = fbm(vec2f(lon * 9.0 + 6.0 * a, lat * 30.0 + 8.0 * a + 20.0), 5) - 0.5;
    lat += (0.050 * a + 0.045 * b) * rough;
    let curl = 0.5 + 0.5 * sin(lon * 21.0 + 9.0 * a + 5.0 * sin(lat * 26.0));
    // Fine threads that the winds draw out.
    let thread = fbm(vec2f(lon * 3.0 + 5.0 * b, lat * 85.0), 4);
    let fine = fbm(vec2f(lon * 14.0 + 10.0 * b, lat * 120.0 + 9.0 * a), 4);
    var color = belt(sin(lat));
    color *= 0.70 + 0.44 * thread + 0.22 * fine;
    // Blue-grey plumes that hang from the northern belt into the bright zone.
    let plume = exp(-pow((at.y + 0.055 + 0.03 * curl) / 0.030, 2.0)) * smoothstep(0.45, 0.85, curl + 0.5 * a);
    color = mix(color, hex(0x6F7F93), 0.62 * plume);
    color = mix(color, hex(0xFFF6E6), 0.40 * wake * smoothstep(0.02, 0.22, b));
    // A string of white ovals further south.
    for (var i = 0; i < 5; i++) {
        let c = vec2f(-0.95 + 0.30 * f32(i) + 0.05 * hash1(f32(i)), 0.655 + 0.01 * f32(i % 2));
        let w = length((at - c) / vec2f(0.052, 0.030));
        color = mix(color, hex(0x9C7154), 0.5 * smoothstep(1.6, 1.05, w));
        color = mix(color, hex(0xFFF8EC), smoothstep(1.05, 0.65, w));
    }
    // The storm itself, wound up like a spring.
    let turn = atan2(spot.y, spot.x);
    let coil = 0.5 + 0.5 * sin(turn + far * 17.0 + 6.0 * b + 3.0 * a);
    var storm = mix(hex(0xA83A22), hex(0xDE7A4C), 0.18 + coil * 0.34 + 0.40 * far * far + 0.5 * b);
    storm = mix(storm, hex(0xE9B08A), smoothstep(0.72, 0.98, far));
    color = mix(color, hex(0xFBEFD9), 0.75 * smoothstep(1.55, 1.12, far) * smoothstep(0.9, 1.05, far));
    color = mix(color, hex(0x8E4A30), 0.55 * smoothstep(0.10, 0.0, abs(far - 1.04)));
    return mix(color, storm, smoothstep(1.03, 0.96, far));
}

fn jupiter(under: Ink, p: vec2f) -> Ink {
    let w = (p - PLANET) / RADIUS;
    // Its spin flattens it.
    let q = rot(-TILT) * w * vec2f(1.0, 1.0);
    let s = vec2f(q.x, q.y / 0.945);
    let r = length(s);
    let edge = (r - 1.0) * RADIUS * 0.96;
    var out = under;
    // Air around the lit limb.
    let lit_side = clamp(dot(normalize(w + 0.0001), normalize(SUN.xy)) * 0.7 + 0.45, 0.0, 1.0);
    let halo = exp(-max(edge, 0.0) / 1.5) * lit_side;
    out.color += hex(0xF2B98A) * 0.42 * halo + hex(0x6E82B4) * 0.10 * exp(-max(edge, 0.0) / 8.0) * lit_side;
    if edge > 1.0 {
        return out;
    }
    let z = sqrt(max(1.0 - r * r, 0.0));
    let at = vec2f(atan2(s.x, z), asin(clamp(s.y, -1.0, 1.0)));
    var color = clouds(at);
    let n = vec3f(rot(TILT) * s, z);
    let sun = dot(n, normalize(SUN));
    let day = smoothstep(-0.10, 0.92, sun);
    color *= mix(vec3f(0.012, 0.014, 0.030), vec3f(1.14, 1.08, 1.0), pow(day, 1.15));
    // Warm where the light only grazes.
    color = mix(color, color * vec3f(1.25, 0.72, 0.48), smoothstep(0.45, 0.05, sun) * smoothstep(-0.12, 0.1, sun));
    color *= 0.60 + 0.40 * pow(z, 0.45);
    // A moon in front of it, and its shadow on the clouds.
    let shadow = length((p - vec2f(33.0, -21.6)) * vec2f(1.05, 1.0)) - 1.5;
    color *= mix(0.06, 1.0, smoothstep(-0.5, 0.6, shadow));
    var disc = ink(color);
    disc.height = 0.42 + 0.30 * z;
    disc.rough = 0.42;
    return over(out, disc, fill(edge));
}

// One of the moons. `kind` counts from the inside.
fn moon(under: Ink, p: vec2f, c: vec2f, r: f32, kind: i32) -> Ink {
    let s = (p - c) / r;
    let l = length(s);
    if l > 2.2 {
        return under;
    }
    let z = sqrt(max(1.0 - l * l, 0.0));
    let q = s * (1.0 + 0.28 * (1.0 - z)) + f32(kind) * 13.7;
    var color = vec3f(0.0);
    var bump = fbm(q * 2.6, 4);
    if kind == 0 {
        // Sulphur, and dark volcanoes with rings of red.
        color = mix(hex(0xF6E07A), hex(0xE79A3A), smoothstep(0.38, 0.66, bump));
        color = mix(color, hex(0xFDF7CC), smoothstep(0.55, 0.75, fbm(q * 3.4 + 9.0, 3)));
        let c2 = cells(q * 1.7);
        color = mix(color, hex(0xC8431F), 0.7 * smoothstep(0.10, 0.0, abs(c2.x - 0.24)));
        color = mix(color, hex(0x3A2A20), smoothstep(0.13, 0.08, c2.x));
    } else if kind == 1 {
        // Ice with long cracks.
        color = mix(hex(0xF4F1EA), hex(0xD6C4AE), smoothstep(0.40, 0.70, bump));
        let warp = vec2f(fbm(q * 1.1, 2), fbm(q * 1.1 + 7.0, 2)) * 1.6;
        for (var i = 0; i < 6; i++) {
            let a = f32(i) * 1.13 + 0.4;
            let d = abs(dot(s + 0.35 * (warp - 0.8), vec2f(cos(a), sin(a))) - 0.95 * (hash1(f32(i) + 4.0) - 0.5));
            color = mix(color, hex(0x9A5B3C), 0.72 * smoothstep(0.050, 0.010, d));
        }
        bump = 0.5;
    } else if kind == 2 {
        // Old dark ground, young bright grooves and rays.
        color = mix(hex(0x7E7468), hex(0xC9BFB0), smoothstep(0.42, 0.56, bump));
        let groove = 0.5 + 0.5 * sin(dot(q, vec2f(0.8, 0.6)) * 26.0 + 5.0 * bump);
        color *= mix(1.0, 0.82 + 0.3 * groove, smoothstep(0.46, 0.56, bump));
        let ray = s - vec2f(0.25, 0.42);
        let star = smoothstep(0.55, 0.0, length(ray)) * (0.4 + 0.6 * pow(abs(sin(atan2(ray.y, ray.x) * 4.5)), 3.0));
        color = mix(color, hex(0xFFFDF4), star);
    } else {
        // Dark and full of craters.
        color = mix(hex(0x5C4F47), hex(0x8D7C6C), bump);
        for (var k = 0; k < 2; k++) {
            let c2 = cells(q * (2.4 + 2.6 * f32(k)) + 3.0 * f32(k));
            color = mix(color, hex(0xF0E4D0), (0.75 - 0.25 * f32(k)) * smoothstep(0.20, 0.06, c2.x));
            color *= 1.0 - 0.35 * smoothstep(0.08, 0.0, abs(c2.x - 0.27));
        }
        let ring = length(s - vec2f(-0.30, -0.15));
        color = mix(color, hex(0xFFF3DF), 0.65 * smoothstep(0.24, 0.05, ring) + 0.22 * smoothstep(0.75, 0.3, ring) * step(0.5, fract(ring * 9.0)));
    }
    let sun = dot(vec3f(s, z), normalize(SUN));
    color *= mix(0.045, 1.12, smoothstep(-0.12, 0.80, sun)) * (0.72 + 0.28 * pow(z, 0.5));
    var ball = ink(color);
    ball.height = 0.45 + 0.4 * z;
    ball.rough = 0.5;
    var out = under;
    out.color += hex(0xB9C6E8) * 0.10 * smoothstep(2.0, 1.0, l);
    return over(out, ball, fill((l - 1.0) * r));
}

fn brass(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 0.85;
    out.rough = 0.28;
    out.height = 0.62;
    return out;
}

fn sky(p: vec2f) -> Ink {
    var color = mix(hex(0x070B1A), hex(0x111B38), smoothstep(62.0, -62.0, p.y));
    // Dust and distant suns in a band from the lower left.
    let band = rot(0.72) * (p + vec2f(34.0, 2.0));
    let along = exp(-pow(band.y / 24.0, 2.0));
    let dust = fbm(band * vec2f(0.028, 0.055) + 4.0, 6);
    color += hex(0x5468A8) * 0.62 * along * smoothstep(0.34, 0.80, dust);
    color += hex(0xD09280) * 0.30 * along * smoothstep(0.52, 0.85, fbm(band * vec2f(0.05, 0.08) + 21.0, 5));
    color *= 1.0 - 0.55 * along * smoothstep(0.52, 0.72, fbm(band * vec2f(0.045, 0.11) + 40.0, 5));
    var out = ink(color);
    out.height = 0.25;
    out.rough = 0.4;
    for (var k = 0; k < 3; k++) {
        let scale = 0.30 + 0.27 * f32(k);
        let cell = floor(p * scale);
        let h = hash21(cell + 17.0 * f32(k));
        let at = (fract(p * scale) - 0.15 - 0.7 * hash22(cell + 5.0 * f32(k))) / scale;
        let keep = step(mix(0.94, 0.80, along) - 0.04 * f32(k), h);
        let size = 0.06 + 0.32 * pow(fract(h * 31.0), 7.0);
        let tone = mix(hex(0xFFD9B0), hex(0xCFE0FF), fract(h * 7.0));
        let light = keep * (fill(length(at) - size) + 0.28 * exp(-length(at) / (size * 1.8)));
        out.color += tone * light;
        out.glow += tone * 0.35 * light;
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out = sky(p);
    out = jupiter(out, p);
    // A small moon crosses the disc.
    out = moon(out, p, vec2f(25.0, -26.0), 1.9, 0);

    // The orbit around the knob is a ring of brass with a scale.
    let w = p - KNOB;
    let l = length(w);
    let a = atan2(w.x, -w.y);
    let quiet = smoothstep(36.0, 26.0, l);
    out.color = mix(out.color, hex(0x0A1022), 0.55 * quiet * smoothstep(1.0, 1.04, length((p - PLANET) / RADIUS)));
    let reach = abs(a) - 2.618;
    let track = max(abs(l - ORBIT) - 0.28, reach * l);
    let inner = max(abs(l - 13.6) - 0.16, reach * l);
    let tick_at = a / (TAU / 72.0);
    let long = abs(tick_at / 6.0 - round(tick_at / 6.0)) < 0.05;
    let mark = max(max(abs(tick_at - round(tick_at)) * TAU / 72.0 * l - 0.13, abs(l - 14.7) - select(0.45, 0.95, long)), (abs(a) - 2.66) * l);
    let gold = brass(hex(0xD9A766));
    out = over(out, gold, fill(min(track, min(inner, mark))));

    let name = box(p - KNOB - vec2f(0.0, 15.4), vec2f(12.5, 1.9), 1.5);
    out.color = mix(out.color, hex(0x0A1022), 0.9 * smoothstep(1.0, 0.0, name));
    out.foil *= smoothstep(0.0, 1.0, name);

    let turns = array(-2.61799, -0.87266, 0.87266, 2.61799);
    let sizes = array(4.0, 3.7, 4.7, 4.5);
    for (var i = 0; i < 4; i++) {
        let c = KNOB + ORBIT * vec2f(sin(turns[i]), -cos(turns[i]));
        let d = distance(p, c) - sizes[i];
        // The track ends short of every moon.
        out.color = mix(out.color, hex(0x0A1022), smoothstep(1.5, 0.9, d));
        out.foil *= smoothstep(0.9, 1.5, d);
        out = moon(out, p, c, sizes[i], i);
    }
    // Calm sky under the lettering.
    let title = box(p - vec2f(-31.0, 23.0), vec2f(31.0, 5.5), 4.0);
    out.color = mix(out.color, hex(0x080D1D), 0.62 * smoothstep(7.0, 0.0, title));
    return out;
}
