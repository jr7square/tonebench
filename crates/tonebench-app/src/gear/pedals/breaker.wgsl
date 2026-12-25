// A great wave at the moment it breaks. The sun stands low behind it and shines
// through the thin water of the lip.

const TUBE: vec2f = vec2f(9.0, -15.5);
const HOLLOW: f32 = 15.2;
const SUN: vec2f = vec2f(-33.0, -39.0);

fn sky(p: vec2f) -> vec3f {
    let r = distance(p, SUN);
    var c = mix(hex(0xFFE6B0), hex(0xF7B98C), smoothstep(4.0, 24.0, r));
    c = mix(c, hex(0x7FBBC8), smoothstep(16.0, 52.0, r));
    c = mix(c, hex(0x3A86A8), smoothstep(50.0, 95.0, r));
    let w = vec2f(p.x * 0.026 - p.y * 0.01, p.y * 0.12);
    let warp = 0.6 * fbm(w * 2.0 + 3.0, 4);
    let bulk = fbm(w + warp + 11.0, 6);
    let lit = saturate(0.5 + 7.0 * (bulk - fbm(w + warp + 11.0 + normalize(SUN - p) * vec2f(0.04, 0.12), 6)));
    c = mix(c, mix(hex(0x8C8FAA), hex(0xFFF0D4), lit), 0.75 * smoothstep(0.50, 0.68, bulk));
    c += hex(0xFFE2A0) * 0.45 * exp(-r * 0.09);
    return min(mix(c, hex(0xFFFBE6), fill(r - 4.2)), vec3f(1.0));
}

// Lace that foam leaves on the water: walls between holes of two sizes.
fn lace(q: vec2f) -> f32 {
    let bent = q + 1.5 * vec2f(fbm(q * 0.9, 4), fbm(q * 0.9 + 5.0, 4)) + 0.35 * vec2f(noise(q * 5.0), noise(q * 5.0 + 9.0));
    let a = cells(bent);
    let b = cells(bent * 2.1 + 7.0);
    return max(smoothstep(0.24, 0.0, a.y - a.x) * smoothstep(0.25, 0.60, a.x), 0.6 * smoothstep(0.26, 0.0, b.y - b.x) * smoothstep(0.25, 0.60, b.x));
}

fn froth(d: f32, tone: f32) -> Ink {
    var i = ink(mix(hex(0x6FB4BE), hex(0xFFFDF4), tone));
    i.height = 0.65 + 0.35 * tone;
    i.rough = 0.8;
    return i;
}

fn paint(p: vec2f) -> Ink {
    var out = ink(sky(p));
    out.height = 0.1;
    out.rough = 0.5;
    out.glow = hex(0xFFD890) * 0.30 * exp(-distance(p, SUN) * 0.09);

    // Open sea behind.
    let horizon = -23.0;
    let depth = p.y - horizon;
    if depth > -0.5 {
        let far = 11.0 * log(max(depth, 0.0) + 3.0);
        let q = vec2f(p.x * 0.08, far);
        let swell = fbm(q, 6);
        let slope = swell - fbm(q + vec2f(0.05, 0.16), 6);
        var c = mix(hex(0x8FC4C4), hex(0x1C6C80), smoothstep(0.0, 20.0, depth)) * (0.65 + 0.7 * swell + 1.6 * slope);
        let path = exp(-pow((p.x - SUN.x) / (3.5 + 0.4 * depth), 2.0)) * smoothstep(-0.01, 0.06, slope);
        c += hex(0xFFDFA0) * path * 0.8;
        var sea = ink(max(c, vec3f(0.0)));
        sea.glow = hex(0xFFD890) * path * 0.2;
        sea.height = 0.15 + 0.3 * swell;
        sea.rough = 0.25;
        out = over(out, sea, fill(-depth));
    }

    let v = p - TUBE;
    let r = length(v);
    // Angle travelled along the curl: 0 at the tip of the lip on the right, a
    // quarter turn at the crest, a half on the left, three quarters below.
    var way = -atan2(v.y, v.x) + 0.15;
    if way < -0.45 {
        way += TAU;
    }
    let t = way / (0.5 * PI);
    let rag = fbm(vec2f(way * 5.0, r * 0.12) + 3.0, 5) - 0.5;
    // The outside of the wave winds away from the tube.
    let reach = HOLLOW + 2.2 + 6.8 * pow(max(t, 0.0), 1.25) + 26.0 * smoothstep(1.35, 2.3, t) + 90.0 * smoothstep(1.95, 2.5, t);
    let crest = r - reach - 3.4 * rag * smoothstep(1.9, 0.6, t);
    let shoulder = -25.0 - 5.0 * smoothstep(-52.0, -26.0, p.x) + 1.2 * (fbm(vec2f(p.x * 0.25, 6.0), 4) - 0.5);
    let mass = select(crest, min(crest, max(shoulder - p.y, p.x - TUBE.x)), p.x < TUBE.x);
    let inner = HOLLOW - r + 0.9 * (fbm(vec2f(way * 3.0, 2.0), 4) - 0.5);
    let body = max(mass, inner);

    // Inside the tube: the far wall turns, and light comes in at its end.
    let spin = fbm(vec2f(way * 1.6 + r * 0.13, r * 0.55 - way * 0.6), 5);
    var cave = ink(mix(hex(0x06303E), hex(0x2BA6A6), smoothstep(0.30, 0.72, spin) * smoothstep(3.0, 15.0, r)));
    cave.color += hex(0x9FF0DC) * 0.25 * smoothstep(0.58, 0.75, spin) * smoothstep(8.0, 15.0, r);
    cave.color *= mix(1.25, 0.55, smoothstep(-12.0, 12.0, v.y));
    cave.height = 0.05 + 0.25 * spin;
    cave.rough = 0.25;
    out = over(out, cave, fill(r - HOLLOW - 1.0) * step(p.y, 6.0));

    // The face, drawn along the way the water is lifted.
    let wind = vec2f(way * 2.1 - 0.02 * r, (r - HOLLOW) * 0.34 + 0.9 * way);
    let grain = fbm(wind + 0.35 * fbm(wind * 1.7, 4), 7);
    let relief = grain - fbm(wind + vec2f(0.0, 0.10) + 0.35 * fbm(wind * 1.7, 4), 7);
    // Thin at the lip and along the crest, thick at the foot.
    let thin = saturate(1.15 - 0.42 * t) + 0.55 * exp(min(mass, 0.0) * 0.16);
    var c = mix(hex(0x06303F), hex(0x0E7484), smoothstep(0.25, 0.70, grain));
    c = mix(c, hex(0x35C4B4), saturate(thin * 0.85) * smoothstep(0.20, 0.75, grain + 0.25));
    c = mix(c, hex(0xC8F7D8), saturate(thin - 0.62) * 0.9 * smoothstep(0.42, 0.75, grain + 0.12));
    c *= 0.88 + 5.0 * relief;
    c += hex(0xCFFFF0) * 0.35 * smoothstep(0.045, 0.10, relief);
    c *= mix(1.05, 0.55, smoothstep(-6.0, 30.0, p.y));
    var wave = ink(max(c, vec3f(0.0)));
    wave.glow = hex(0x46E0C4) * 0.16 * saturate(thin) * smoothstep(0.35, 0.7, grain);
    wave.rough = 0.16;
    wave.height = 0.35 + 0.55 * grain;
    out.color *= 1.0 - 0.45 * smoothstep(2.5, 0.0, body) * step(r, HOLLOW + 2.0);
    out = over(out, wave, fill(body));
    // Foam torn into streaks on the face.
    let torn = lace(vec2f(way * 5.5 + 0.03 * r, (r - HOLLOW) * 0.20 - 0.4 * way));
    let streaks = torn * smoothstep(0.50, 0.70, fbm(wind * vec2f(0.8, 1.3) + 8.0, 5)) * smoothstep(1.0, 9.0, r - HOLLOW);
    out = over(out, froth(0.0, 0.8), streaks * fill(body) * 0.75);

    // White water where the lip breaks: along the crest, down the curtain, and up
    // from where it lands.
    let boil = fbm(p * 0.20 + 0.9 * vec2f(fbm(p * 0.33, 4), fbm(p * 0.33 + 9.0, 4)), 7);
    let boil_lit = saturate(0.55 + 5.5 * (boil - fbm(p * 0.20 + vec2f(-0.09, -0.11) + 0.9 * vec2f(fbm(p * 0.33, 4), fbm(p * 0.33 + 9.0, 4)), 7)));
    let edge = exp(-pow((mass + 1.2) / mix(3.2, 1.3, smoothstep(0.4, 1.9, t)), 2.0)) * smoothstep(2.3, 1.2, t) * step(-0.4, t) * step(-0.3, inner * -1.0);
    let fall = p - vec2f(30.0, -7.0);
    let curtain = exp(-pow(fall.x / (4.0 + 0.32 * max(fall.y + 8.0, 0.0)), 2.0)) * smoothstep(-14.0, -3.0, fall.y);
    let land = p - vec2f(31.0, 5.5);
    let burst = exp(-dot(land / vec2f(21.0, 9.5), land / vec2f(21.0, 9.5)) * 1.1) * 1.25;
    let white = max(max(edge * 1.05, curtain), burst) * smoothstep(HOLLOW - 2.5, HOLLOW + 0.5, r);
    let foam = smoothstep(0.62, 0.80, white * 0.62 + 0.75 * boil - 0.02);
    out = over(out, froth(0.0, boil_lit), foam);
    // Spray thrown off the crest and the landing.
    for (var k = 0; k < 2; k++) {
        let size = 1.7 - 0.6 * f32(k);
        let q = p / size + 11.0 * f32(k);
        let h = hash22(floor(q) + 3.0);
        let drop = distance(fract(q), 0.25 + 0.5 * h) * size - 0.10 - 0.34 * h.x * h.x;
        let near = max(exp(-pow(max(mass, 0.0) / 6.0, 2.0)) * smoothstep(1.7, 0.7, t) * step(0.0, mass), exp(-dot((land - vec2f(3.0, -9.0)) / vec2f(18.0, 14.0), (land - vec2f(3.0, -9.0)) / vec2f(18.0, 14.0)) * 1.3));
        let show = step(h.y, near * 0.75) * smoothstep(HOLLOW, HOLLOW + 1.0, r);
        out = over(out, froth(0.0, 1.0), fill(drop) * show);
    }

    // Water drawn up from the trough in front, covered in lace.
    let front = p.y - 11.5 - 2.2 * sin(p.x * 0.055 + 0.6) - 1.6 * (fbm(vec2f(p.x * 0.12, 4.0), 4) - 0.5);
    let q = vec2f(p.x * 0.085 + 0.012 * p.y, 7.0 * log(max(front, 0.0) + 6.0) * 0.9);
    let swell = fbm(q * 1.2, 6);
    let slope = swell - fbm(q * 1.2 + vec2f(0.05, 0.13), 6);
    var pool = ink(mix(hex(0x1D8D92), hex(0x073A4C), smoothstep(0.0, 24.0, front)) * (0.60 + 0.8 * swell + 2.0 * slope));
    pool.color = max(pool.color, vec3f(0.0)) + hex(0xBFF5E6) * 0.30 * smoothstep(0.05, 0.12, slope);
    pool.height = 0.2 + 0.5 * swell;
    pool.rough = 0.18;
    out = over(out, pool, smoothstep(-2.0, 2.5, front));
    let net = lace(vec2f(p.x * 0.115 + 0.02 * p.y, q.y * 0.85));
    let patches = smoothstep(0.50, 0.70, fbm(vec2f(p.x * 0.045 + 0.3 * q.y, q.y * 0.55) + 2.0, 5) + 0.16 * exp(-front * 0.10));
    out = over(out, froth(0.0, 0.85), net * patches * smoothstep(-1.0, 3.0, front) * mix(0.85, 0.30, smoothstep(6.0, 34.0, front)));

    // Quiet water under the name.
    let name = length((p - vec2f(0.0, 46.5)) / vec2f(40.0, 10.0));
    out.color = mix(out.color, hex(0x07384A), 0.80 * smoothstep(1.35, 0.6, name));

    // Dials like portholes of white enamel.
    for (var k = 0; k < 2; k++) {
        let at = array(vec4f(9.0, -15.5, 11.0, 14.2), vec4f(-34.0, 20.5, 8.5, 8.2))[k];
        let w = p - at.xy;
        let s = length(w);
        let label = box(w - vec2f(0.0, at.z + 4.8), vec2f(at.w, 2.6), 2.6);
        let ring = s - at.z - 3.4;
        out.color *= 1.0 - 0.5 * smoothstep(2.5, 0.0, min(length(w - vec2f(0.7, 1.1)) - at.z - 3.4, label));
        var dark = ink(hex(0x062C3A));
        dark.height = 0.45;
        out = over(out, dark, fill(min(ring, label)));
        var rim = ink(hex(0xD8F2EC));
        rim.foil = 1.0;
        rim.rough = 0.2;
        rim.height = 0.95;
        out = over(out, rim, line(min(ring, label), 0.55));
        let a = atan2(w.x, -w.y) / (PI / 6.0);
        let tick = max(abs(a - round(a)) * PI / 6.0 * s - 0.24, abs(s - at.z - 2.0) - 0.65);
        var mark = ink(hex(0xE4FFF6));
        mark.glow = hex(0x7CF6E0) * 0.3;
        out = over(out, mark, fill(tick) * step(abs(round(a)), 5.1));
    }
    return out;
}
