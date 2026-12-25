// Towers in rows, each hazier than the one before it, searchlights, an airship and
// all of it mirrored in the river.

const QUAY: f32 = 3.5;
const CLOCK: vec2f = vec2f(0.0, -29.5);
const MOON: vec2f = vec2f(50.0, -44.0);

fn gold() -> Ink {
    var i = ink(hex(0xF0C268));
    i.foil = 1.0;
    i.rough = 0.2;
    i.height = 0.9;
    return i;
}

struct Lit {
    color: vec3f,
    glow: vec3f,
    solid: f32,
}

// Half the width of a stepped tower `up` above its foot, as a share of both.
fn steps(up: f32, kind: f32) -> f32 {
    if kind < 0.3 {
        return select(select(select(-1.0, 0.22, up < 1.0), 0.62, up < 0.86), 1.0, up < 0.68);
    }
    if kind < 0.6 {
        return select(select(-1.0, 0.70, up < 1.0), 1.0, up < 0.88);
    }
    if kind < 0.8 {
        // A pointed roof.
        return select(1.0 - (up - 0.80) / 0.20, 1.0, up < 0.80);
    }
    return select(-1.0, 1.0, up < 1.0);
}

// A row of towers. `near` runs from 0 at the back to 1 in front.
fn row(p: vec2f, near: f32, wide: f32, low: f32, high: f32) -> Lit {
    var out = Lit(vec3f(0.0), vec3f(0.0), 0.0);
    let cell = floor(p.x / wide);
    for (var i = -1; i <= 1; i++) {
        let id = cell + f32(i);
        let h = hash22(vec2f(id, near * 17.0 + 2.0));
        let k = hash21(vec2f(id + 0.5, near * 31.0 + 5.0));
        let middle = (id + 0.5 + 0.30 * (h.x - 0.5)) * wide;
        // Lower towards the middle, so that the great tower stands free.
        let room = mix(0.50, 1.0, smoothstep(6.0, 34.0, abs(middle)));
        let tall = mix(low, high, h.y * h.y * 0.75 + 0.25 * h.x) * room;
        let half = wide * (0.40 + 0.16 * h.x);
        let x = p.x - middle;
        let up = (QUAY - p.y) / tall;
        if up < 0.0 {
            continue;
        }
        let reach = steps(up, k) * half;
        var d = max(abs(x) - reach, up * tall - tall - 0.05);
        // A mast.
        d = min(d, max(abs(x) - 0.16, max(tall - (QUAY - p.y), (QUAY - p.y) - tall * 1.0 - 5.0 * h.y)));
        let body = fill(d);
        if body <= 0.0 {
            continue;
        }
        let across = x / max(half, 0.1);
        var c = mix(hex(0x34507E), hex(0x0D1730), near);
        // The moon is on the right; ribs run up the walls.
        c *= 0.72 + 0.50 * smoothstep(-0.2, 1.0, across) + 0.12 * sin(x * 7.5);
        c = mix(c, c * 1.9 + hex(0x7F9CD0) * 0.10, smoothstep(0.6, 0.1, reach - abs(x)) * step(0.0, x));
        // Street light rises between the houses.
        let foot = exp(-(QUAY - p.y) / mix(17.0, 9.0, near));
        c = mix(c, hex(0xD9824A), 0.50 * foot * (1.0 - 0.4 * near));
        var g = c * 0.10;
        // Windows.
        let size = mix(vec2f(0.85, 1.25), vec2f(1.35, 2.0), near);
        let at = vec2f(x, p.y - QUAY) / size;
        let pane = floor(at);
        let inside = abs(fract(at) - 0.5);
        let wh = hash22(pane + id * 13.0 + near * 7.0);
        let storey = hash21(vec2f(pane.y, id * 3.0 + near));
        let on = step(0.52 - 0.22 * step(0.8, storey), wh.x) * step(abs(x) + 0.5 * size.x, reach) * step(up, 0.98);
        let hole = smoothstep(0.36, 0.26, inside.x) * smoothstep(0.38, 0.28, inside.y);
        let warm = mix(hex(0xFFB44C), hex(0xFFE9B0), wh.y);
        let lamp = select(warm, hex(0xB8E0FF), wh.y > 0.93) * mix(0.55, 0.95, near) * (0.45 + 0.75 * hash21(pane + 40.0));
        c = mix(c, mix(c * 0.55, lamp, on), hole);
        g = mix(g, lamp * 0.75, on * hole);
        // A line of light on the ledges.
        out.color = mix(out.color, c, body);
        out.glow = mix(out.glow, g, body);
        out.solid = max(out.solid, body);
    }
    return out;
}

fn heaven(p: vec2f) -> Lit {
    var c = mix(hex(0x070C22), hex(0x2A3568), smoothstep(-62.0, -10.0, p.y));
    c = mix(c, hex(0xB0603F), smoothstep(-32.0, QUAY + 6.0, p.y) * 0.75);
    var g = vec3f(0.0);
    let cell = floor(p * 0.55);
    let h = hash22(cell + 8.0);
    let star = distance(p * 0.55, cell + 0.15 + 0.7 * h);
    let s = smoothstep(0.13, 0.03, star) * step(0.80, h.x) * (0.35 + 0.65 * h.y) * smoothstep(-20.0, -50.0, p.y);
    c += vec3f(0.8, 0.88, 1.0) * s;
    g += vec3f(0.8, 0.88, 1.0) * s * 0.4;
    // The moon with its seas.
    let m = p - MOON;
    let r = length(m);
    c += hex(0x8FA6E0) * 0.42 * exp(-max(r - 7.0, 0.0) * 0.12);
    let sea = fbm(m * 0.28 + 3.0, 4);
    let ball = sqrt(max(1.0 - r * r / 50.0, 0.0));
    let moon = mix(hex(0xFFF6DC), hex(0xB9B4B4), smoothstep(0.45, 0.68, sea)) * (0.62 + 0.38 * ball);
    c = mix(c, moon, fill(r - 7.0));
    g = mix(g, moon * 0.55, fill(r - 7.0));
    // Thin cloud, lit by it and by the streets.
    let q = vec2f(p.x * 0.022, p.y * 0.11);
    let cloud = smoothstep(0.46, 0.80, fbm(q + 0.4 * fbm(q * 2.0, 3) + 1.7, 6));
    c = mix(c, mix(hex(0x6E7FB8), hex(0xD08A62), smoothstep(-52.0, -8.0, p.y)), 0.42 * cloud);
    // Searchlights.
    let feet = array(vec3f(-44.0, 0.0, -0.36), vec3f(-30.0, 0.0, 0.26), vec3f(33.0, 0.0, -0.18));
    for (var i = 0; i < 3; i++) {
        let f = feet[i];
        let up = QUAY - p.y;
        let off = abs(p.x - f.x - f.z * up) - 0.6 - 0.055 * up;
        let beam = smoothstep(1.2, -1.8, off) * exp(-up * 0.020);
        c += hex(0xBFD4FF) * beam * 0.17;
        g += hex(0xBFD4FF) * beam * 0.09;
    }
    return Lit(c, g, 0.0);
}

fn airship(under: Lit, p: vec2f) -> Lit {
    let q = rot(-0.05) * (p - vec2f(-46.0, -49.0));
    var out = under;
    let x = q.x / 17.0;
    let hull = 4.7 * pow(max(1.0 - x * x, 0.0), 0.62) * (1.0 + 0.10 * x);
    let fin = max(max(abs(q.y) - 5.4 + 0.45 * (q.x + 17.0), abs(q.x + 13.8) - 3.4), 0.9 - abs(q.y));
    let car = box(q - vec2f(3.0, 5.4), vec2f(4.2, 0.95), 0.8);
    let d = abs(q.y) - hull;
    let v = q.y / max(hull, 0.1);
    var skin = mix(hex(0xE8EDF8), hex(0x3A4670), smoothstep(-0.9, 0.7, v));
    skin += hex(0xE08A50) * 0.30 * smoothstep(0.35, 1.0, v);
    skin *= 0.86 + 0.14 * smoothstep(0.0, 0.16, abs(fract(v * 2.4 + 0.5) - 0.5));
    out.color = mix(out.color, hex(0x55659A), fill(fin));
    out.glow = mix(out.glow, vec3f(0.0), max(fill(fin), fill(d)));
    out.color = mix(out.color, skin, fill(d) * step(abs(x), 1.0));
    out.color = mix(out.color, hex(0x1A2342), fill(car));
    let window = fill(max(abs(q.y - 5.3) - 0.32, abs(fract(q.x * 0.9) - 0.5) - 0.28)) * step(abs(q.x - 3.0), 3.4);
    out.color = mix(out.color, hex(0xFFDFA0), window);
    out.glow = mix(out.glow, hex(0xFFC468) * 0.8, window);
    return out;
}

fn tower(under: Lit, p: vec2f) -> Lit {
    var out = under;
    let up = QUAY - p.y;
    let x = abs(p.x);
    // Setbacks, the clock's storey, a crown of arches and the needle.
    var half = 21.0;
    if up > 9.0 { half = 18.0; }
    if up > 15.0 { half = 15.6; }
    if up > 49.0 { half = 11.0 - 0.055 * pow(up - 49.0, 2.0) * 2.6; }
    if up > 57.0 { half = 0.55 - 0.05 * (up - 57.0); }
    let d = x - half;
    let body = fill(d);
    var c = mix(hex(0xA98A6A), hex(0x4B4660), smoothstep(6.0, 50.0, up));
    // Piers run all the way up, dark window strips between them.
    let pier = abs(fract(p.x / 2.6) - 0.5) * 2.0;
    c *= 0.72 + 0.55 * smoothstep(0.35, 0.75, pier);
    c *= 0.86 + 0.5 * smoothstep(0.0, 21.0, p.x);
    c += hex(0xFFB866) * 0.42 * exp(-fract((up - 9.0) / 40.0) * 5.0) * smoothstep(9.0, 9.5, up) * step(up, 49.0);
    let at = vec2f(p.x / 2.6 + 0.5, up / 1.7);
    let wh = hash22(floor(at) + 71.0);
    let pane = smoothstep(0.30, 0.20, abs(fract(at.x) - 0.5)) * smoothstep(0.38, 0.28, abs(fract(at.y) - 0.5))
        * step(up, 47.0) * step(x + 0.9, half);
    let on = step(0.45, wh.x);
    let lamp = mix(hex(0xFFB650), hex(0xFFEDC0), wh.y);
    c = mix(c, mix(hex(0x141A34), lamp, on), pane);
    var g = lamp * 0.7 * on * pane;
    // Ledges.
    let ledge = min(min(abs(up - 9.0), abs(up - 15.0)), abs(up - 49.0));
    c = mix(c, hex(0xFFDCA0), 0.8 * fill(ledge - 0.35));
    // The crown: rays of light in nested arches.
    if up > 49.0 && up < 57.0 {
        // Nested arches of steel, each with a fan of lit triangles.
        let q = vec2f(p.x, up - 49.0);
        let r = length(q * vec2f(0.72, 1.0));
        let ring = fract(r / 2.7);
        let a = atan2(q.y, q.x * 0.72) / PI * 9.0;
        let fan = abs(fract(a) - 0.5) - 0.44 * (1.0 - ring);
        let light = smoothstep(0.05, -0.05, fan) * smoothstep(0.14, 0.24, ring) * step(1.2, r);
        c = mix(hex(0x56597E), hex(0xA9A7BE), saturate(0.5 + 0.09 * p.x)) * (0.75 + 0.45 * ring);
        c = mix(c, hex(0xFFDF9A), smoothstep(0.12, 0.05, ring));
        c = mix(c, hex(0xFFE9B4), light);
        g = hex(0xFFC05A) * 0.6 * light;
    }
    out.color = mix(out.color * mix(0.55, 1.0, smoothstep(0.0, 4.0, d)), c, body);
    out.glow = mix(out.glow, g, body);
    out.solid = max(out.solid, body);
    return out;
}

fn city(p: vec2f) -> Lit {
    var out = airship(heaven(p), p);
    let rows = array(vec4f(0.0, 8.5, 22.0, 52.0), vec4f(0.45, 11.5, 14.0, 46.0));
    for (var i = 0; i < 2; i++) {
        let r = rows[i];
        let part = row(p, r.x, r.y, r.z, r.w);
        out.color = mix(out.color, part.color, part.solid);
        out.glow = mix(out.glow, part.glow, part.solid);
        out.solid = max(out.solid, part.solid);
        // Haze in the streets.
        let haze = 0.30 * (1.0 - 0.5 * f32(i)) * exp(-max(QUAY - p.y, 0.0) / 14.0);
        out.color = mix(out.color, hex(0xE0905A), haze);
        out.glow += hex(0xE0905A) * haze * 0.12;
    }
    out = tower(out, p);
    let front = row(p, 1.0, 14.5, 6.0, 25.0);
    let clear = front.solid * smoothstep(20.0, 23.0, abs(p.x));
    out.color = mix(out.color, front.color, clear);
    out.glow = mix(out.glow, front.glow, clear);
    out.solid = max(out.solid, clear);
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    if p.y < QUAY {
        let v = city(p);
        out = ink(min(v.color, vec3f(1.0)));
        out.glow = v.glow;
        out.height = mix(0.05, 0.35 + 0.4 * dot(v.color, vec3f(0.3)), v.solid);
        out.rough = 0.4;
    } else {
        // Lights are drawn out into long paths on the water.
        let depth = p.y - QUAY;
        let wave = fbm(vec2f(p.x * 0.09, p.y * 1.25), 4) - 0.5;
        let fine = noise(vec2f(p.x * 0.45, p.y * 2.9)) - 0.5;
        var c = vec3f(0.0);
        for (var i = 0; i < 2; i++) {
            let reach = 0.65 + 0.70 * f32(i);
            let q = vec2f(p.x + (7.0 * wave + 2.4 * fine) * (0.12 + 0.03 * depth), QUAY - 0.3 - depth * reach);
            let v = city(q);
            c += (v.color * 0.55 + v.glow * 0.9) * 0.5;
        }
        c *= mix(vec3f(0.95), vec3f(0.42, 0.48, 0.62), smoothstep(0.0, 38.0, depth));
        c *= 0.62 + 1.1 * smoothstep(-0.22, 0.28, wave + 0.6 * fine);
        out = ink(c + hex(0x0A1430) * 0.5);
        out.glow = c * 0.28;
        out.height = 0.12 + 0.3 * (wave + 0.5);
        out.rough = 0.15;
        // The quay's edge with its lamps.
        out.color = mix(out.color, hex(0x0A0F1E), fill(depth - 1.3));
        out.glow *= 1.0 - fill(depth - 1.3);
        let lamp = length(vec2f((fract(p.x / 6.0) - 0.5) * 6.0, depth - 0.6));
        out.color = mix(out.color, hex(0xFFE2A0), smoothstep(0.75, 0.35, lamp));
        out.glow += hex(0xFFC060) * exp(-lamp * 1.5) * 0.8;
    }

    // The clock face.
    let s = p - CLOCK;
    let r = length(s);
    out.color *= mix(0.4, 1.0, smoothstep(15.0, 18.5, r));
    var face = ink(hex(0x111833));
    face.height = 0.3;
    out = over(out, face, fill(r - 14.9));
    out = over(out, gold(), line(r - 14.9, 0.9));
    let turn = atan2(s.x, -s.y) / (PI / 6.0);
    let hour = round(turn);
    var bright = ink(hex(0xFFEBB8));
    bright.glow = hex(0xFFC45C) * 0.7;
    let mark = max(abs(turn - hour) * PI / 6.0 * r - 0.34, abs(r - 13.0) - 0.95);
    out = over(out, bright, fill(mark) * step(abs(hour), 5.1));
    let sign_ = box(p - vec2f(0.0, -14.2), vec2f(6.6, 2.6), 0.6);
    out = over(out, face, fill(sign_));
    out = over(out, gold(), line(sign_, 0.45));

    // Along the river: dials with rays, like the inlays of a lobby floor.
    let xs = array(-57.0, -28.5, 0.0, 28.5, 57.0);
    let halves = array(8.6, 6.8, 10.2, 12.6, 7.4);
    for (var i = 0; i < 5; i++) {
        let k = p - vec2f(xs[i], 15.5);
        let l = length(k);
        out.color *= mix(0.45, 1.0, smoothstep(10.5, 14.5, l));
        out.glow *= mix(0.2, 1.0, smoothstep(10.5, 14.5, l));
        out = over(out, face, fill(l - 11.3));
        out = over(out, gold(), line(l - 11.3, 0.55));
        let t = atan2(k.x, -k.y) / (PI / 6.0);
        let m = round(t);
        let wedge = max(abs(t - m) * PI / 6.0 * l - 0.32 * (l - 8.2) * 0.42, abs(l - 9.8) - 0.85);
        out = over(out, gold(), fill(wedge) * step(abs(m), 5.1));
        let plate = box(k - vec2f(0.0, 12.6), vec2f(halves[i], 2.6), 0.6);
        out = over(out, face, fill(plate));
        out = over(out, gold(), line(plate, 0.45));
    }

    // Dark, slow water under the name.
    let name = box(p - vec2f(-20.0, 45.5), vec2f(47.0, 5.5), 5.0);
    let calm = 1.0 - smoothstep(-1.0, 8.0, name);
    out.color = mix(out.color, hex(0x080E20), 0.80 * calm);
    out.glow *= 1.0 - 0.85 * calm;
    return out;
}
