// A banded giant, lit from the left, and its rings in polished metal. The
// gaps between the rings lie like the notches of a phaser.

const PLANET: vec2f = vec2f(34.0, -30.0);
const RADIUS: f32 = 39.0;
const TILT: f32 = 0.349;
// How flat the rings look.
const FLAT: f32 = 0.36;

fn stars(p: vec2f, scale: f32, seed: f32) -> vec3f {
    let q = p / scale + seed;
    let c = floor(q);
    let h = hash22(c);
    let d = distance(q, c + 0.2 + 0.6 * h) * scale;
    let size = 0.10 + 0.26 * h.x * h.x;
    let tint = mix(hex(0xFFD9B0), hex(0xBFFFF0), h.y);
    return tint * step(0.4, hash21(c + 7.0)) * (fill(d - size) + 0.2 * exp(-d * 3.0));
}

fn plate(under: Ink, p: vec2f, half: f32) -> Ink {
    let d = box(p, vec2f(half, 2.6), 2.6);
    var dark = ink(hex(0x05100F));
    dark.height = 0.3;
    let out = over(under, dark, fill(d));
    var rim = ink(hex(0xF0B898));
    rim.foil = 1.0;
    rim.rough = 0.2;
    rim.height = 0.8;
    return over(out, rim, line(d, 0.35));
}

fn paint(p: vec2f) -> Ink {
    // Curtains of green gas over black.
    let warp = vec2f(fbm(p * 0.022 + 3.0, 4), fbm(p * 0.022 + 9.0, 4));
    let gas = fbm(p * 0.028 + 2.2 * warp, 6);
    let veil = ridged(p * 0.020 + 1.6 * warp, 5);
    var sky = mix(hex(0x02090C), hex(0x0A4F4A), smoothstep(0.47, 0.80, gas));
    sky += hex(0x35C49A) * pow(veil, 4.0) * smoothstep(0.40, 0.7, gas) * 0.8;
    sky += hex(0x8A2F5A) * smoothstep(0.50, 0.95, warp.x) * 0.55;
    // Quiet around the name.
    sky *= mix(0.30, 1.0, smoothstep(-8.0, 14.0, box(p - vec2f(24.0, 44.5), vec2f(42.0, 9.0), 9.0)));
    var out = ink(sky);
    out.glow = sky * 0.45;
    let star = stars(p, 4.6, 0.0) + stars(p, 9.0, 31.0) * 1.5;
    out.color += star;
    out.glow += star * 0.45;

    let q = rot(TILT) * (p - PLANET);
    let v = (p - PLANET) / RADIUS;
    let r = length(v);
    let planet = fill((r - 1.0) * RADIUS);
    // Air around the lit side.
    let sun = normalize(vec2f(-0.80, -0.60));
    let air = exp(-max(r - 1.0, 0.0) * 16.0) * smoothstep(-0.5, 0.9, dot(v, sun));
    out.color += hex(0xFF9A7A) * air * 0.35;
    out.glow += hex(0xFF8A6A) * air * 0.35;

    // The rings, in their own plane.
    let rho = length(vec2f(q.x, q.y / FLAT));
    // Millimetres on the face per unit of rho.
    let grade = length(vec2f(q.x, q.y / (FLAT * FLAT))) / max(rho, 1.0);
    let u = (rho - 60.0) / 60.0;
    let edge = max(60.0 - rho, rho - 120.0) / grade;
    let fine = fbm(vec2f(rho * 0.55, 2.0), 5);
    var ring = ink(mix(hex(0xF3A58A), hex(0xFFE7CF), smoothstep(0.25, 0.75, fine)));
    ring.color = mix(ring.color, hex(0x8FD8C4), smoothstep(0.55, 1.0, u) * 0.75);
    ring.foil = 1.0;
    ring.rough = 0.20 + 0.15 * fine;
    ring.height = 0.6 + 0.35 * fine;
    ring.glow = ring.color * 0.09;
    var ringed = fill(edge);
    // Gaps get closer together outwards.
    let gaps = array(vec2f(68.0, 1.0), vec2f(77.0, 0.7), vec2f(86.0, 2.6), vec2f(111.0, 1.7), vec2f(116.0, 0.6));
    for (var i = 0; i < 5; i++) {
        ringed *= 1.0 - fill((abs(rho - gaps[i].x) - gaps[i].y) / grade);
    }
    // Grooves.
    let groove = abs(fract(rho / 3.1) - 0.5) * 3.1;
    ring.color *= 1.0 - 0.6 * fill((groove - 0.22) / grade);
    ring.height -= 0.3 * fill((groove - 0.4) / grade);
    // The planet's shadow falls across the far side.
    let behind = step(q.y, 0.0);
    let shadow = smoothstep(1.08, 0.9, abs(dot(p - PLANET, vec2f(sun.y, -sun.x))) / RADIUS) * step(dot(v, sun), 0.0);
    var far = ring;
    far.color *= mix(0.75, 0.06, shadow);
    far.glow *= 1.0 - shadow;
    out = over(out, far, ringed * behind);

    // The planet itself.
    if r < 1.02 {
        let n = vec3f(v, sqrt(max(1.0 - r * r, 0.0)));
        let axis = rot(TILT) * v;
        // Latitude, bulging towards the viewer.
        let lat = axis.y - 0.30 * n.z;
        let lon = axis.x / max(sqrt(max(1.0 - axis.y * axis.y, 0.02)), 0.2);
        let swirl = fbm(vec2f(lon * 2.2, lat * 9.0) + 1.4 * fbm(vec2f(lon * 3.0, lat * 14.0), 4), 5) - 0.5;
        let band = lat * 5.2 + swirl * 0.75;
        let mixed = 0.5 + 0.5 * sin(band * 2.9) * cos(band * 1.3 + 1.0);
        var tone = mix(hex(0x8E2B45), hex(0xF08A5C), smoothstep(0.15, 0.5, mixed));
        tone = mix(tone, hex(0xFFE2B8), smoothstep(0.55, 0.85, mixed));
        // A storm.
        let s = (axis - vec2f(-0.34, 0.02)) * vec2f(1.0, 1.9);
        let eye = length(s);
        tone = mix(tone, mix(hex(0xFFF0D0), hex(0xC8485A), smoothstep(0.35, 0.65, fbm(vec2f(eye * 24.0 + 0.8 * atan2(s.y, s.x), 5.0), 3))), smoothstep(0.17, 0.11, eye));
        let day = smoothstep(-0.10, 0.85, dot(n, normalize(vec3f(sun, 0.36))));
        var ball = ink(tone * (0.02 + 1.05 * day) + hex(0x0C4A48) * pow(r, 6.0) * 0.5 * (1.0 - day));
        ball.glow = tone * day * 0.32;
        ball.glow += hex(0xFFB890) * pow(r, 9.0) * day * 0.5;
        ball.height = 0.35 + 0.4 * n.z;
        ball.rough = 0.4;
        // Rings throw a shadow just above themselves.
        let thrown = length(vec2f(q.x, (q.y + 7.0) / FLAT));
        let dim = smoothstep(58.0, 63.0, thrown) * smoothstep(122.0, 117.0, thrown) * step(0.0, q.y + 7.0);
        ball.color *= 1.0 - 0.6 * dim;
        ball.glow *= 1.0 - 0.7 * dim;
        out = over(out, ball, planet);
    }
    out.color *= 1.0 - 0.6 * fill(max(-q.y, edge - 1.5));
    out.glow *= 1.0 - 0.6 * fill(max(-q.y, edge - 1.5));
    out = over(out, ring, ringed * (1.0 - behind));

    // A small moon.
    let mp = (p - vec2f(-55.0, -43.0)) / 9.0;
    let ml = length(mp);
    let mn = vec3f(mp, sqrt(max(1.0 - ml * ml, 0.0)));
    let crater = smoothstep(0.42, 0.30, cells(mp * 2.6 + 4.0).x);
    let lit = smoothstep(-0.1, 0.9, dot(mn, normalize(vec3f(sun, 0.3))));
    var moon = ink(mix(hex(0xE8C8B4), hex(0x9A6A68), crater * 0.7) * (0.03 + lit));
    moon.glow = hex(0xF0B898) * lit * 0.25;
    out = over(out, moon, fill((ml - 1.0) * 9.0));

    // Knobs sit in dark sockets with scale marks.
    let knobs = array(vec4f(-58.6, 7.5, 6.8, 6.8), vec4f(-38.1, 17.1, 7.0, 8.2), vec4f(-15.5, 17.8, 8.0, 9.0),
        vec4f(8.5, 14.5, 9.4, 11.6), vec4f(37.5, 6.7, 11.5, 9.4), vec4f(62.0, -2.7, 8.5, 5.6));
    for (var i = 0; i < 6; i++) {
        let k = knobs[i];
        let d = p - k.xy;
        let l = length(d);
        out = plate(out, d - vec2f(0.0, k.z + 4.8), k.w);
        var dark = ink(hex(0x05100F));
        dark.height = 0.3;
        out = over(out, dark, fill(l - k.z - 2.3));
        var mint = ink(hex(0x9CFFDC));
        mint.glow = hex(0x5CFFC4) * 0.35;
        let a = atan2(d.x, -d.y) / (PI / 6.0);
        let near = round(a);
        let mark = max(abs(a - near) * (PI / 6.0) * l - 0.2, abs(l - k.z - 1.3) - 0.55);
        out = over(out, mint, fill(mark) * step(abs(near), 5.1));
    }
    return out;
}
