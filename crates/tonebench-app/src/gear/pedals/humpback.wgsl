// A humpback whale and her calf in the blue, with the sun coming down in shafts.

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.8;
    return out;
}

// A dark plate behind a knob and its label, with a scale around the knob.
fn dial(under: Ink, p: vec2f, at: vec2f, r: f32, half: f32, base: vec3f, trim: vec3f) -> Ink {
    var out = under;
    let w = p - at;
    let d = length(w);
    let plate = min(d - r - 2.8, box(w - vec2f(0.0, r + 4.8), vec2f(half, 2.3), 2.3));
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, plate));
    var plain = ink(base);
    plain.height = 0.3;
    out = over(out, plain, fill(plate));
    let metal = foil(trim);
    out = over(out, metal, line(plate, 0.5));
    let a = atan2(w.x, -w.y) / (PI / 6.0);
    let off = abs(a - round(a)) * (PI / 6.0) * d;
    return over(out, metal, fill(max(off - 0.2, abs(d - r - 1.4) - 0.6)) * step(abs(round(a)), 5.1));
}

// Distance to a smooth closed curve that is drawn towards sixteen points.
fn shape(p: vec2f, points: array<vec2f, 16>) -> f32 {
    var c = points;
    var a = 0.5 * (c[15] + c[0]);
    var near = 1e9;
    var side = 1.0;
    for (var i = 0; i < 16; i++) {
        let start = 0.5 * (c[(i + 15) % 16] + c[i]);
        let end = 0.5 * (c[i] + c[(i + 1) % 16]);
        for (var k = 1; k <= 5; k++) {
            let t = f32(k) / 5.0;
            let b = mix(mix(start, c[i], t), mix(c[i], end, t), t);
            near = min(near, segment(p, a, b));
            let is_between = (a.y > p.y) != (b.y > p.y);
            if is_between && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                side = -side;
            }
            a = b;
        }
    }
    return side * near;
}

fn net(p: vec2f) -> f32 {
    let q = p + 1.5 * vec2f(noise(p * 0.5), noise(p * 0.5 + 7.0));
    let c = cells(q);
    return 1.0 - smoothstep(0.0, 0.2, c.y - c.x);
}

fn shafts(p: vec2f) -> f32 {
    let sun = p - vec2f(-20.0, -130.0);
    let a = atan2(sun.x, sun.y);
    let bright = 0.55 * noise(vec2f(a * 15.0, 1.0)) + 0.45 * noise(vec2f(a * 37.0, 6.0));
    return smoothstep(0.40, 0.80, bright) * exp(-(p.y + 62.5) / 55.0);
}

// Height of a line through points ten apart.
fn along(x: f32, points: array<f32, 13>) -> f32 {
    var y = points;
    let t = clamp(x / 10.0, 0.0, 11.999);
    let i = i32(t);
    let a = y[max(i - 1, 0)];
    let b = y[i];
    let c = y[i + 1];
    let d = y[min(i + 2, 12)];
    let f = t - f32(i);
    return b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)));
}

// Swims to the left. The tip of its jaw is at zero and it is 112 long.
fn whale(under: Ink, p: vec2f, size: f32) -> Ink {
    var out = under;
    let blue = hex(0x1B4A6B);
    // The fin on the far side.
    let far = shape(p, array(
        vec2f(34.0, 8.0), vec2f(38.0, 14.0), vec2f(41.0, 21.0), vec2f(43.0, 28.0),
        vec2f(44.0, 34.0), vec2f(43.0, 37.0), vec2f(40.0, 35.0), vec2f(37.0, 31.0),
        vec2f(34.5, 27.0), vec2f(32.0, 23.0), vec2f(30.0, 19.0), vec2f(28.0, 15.0),
        vec2f(27.0, 11.0), vec2f(27.0, 8.0), vec2f(29.0, 6.0), vec2f(32.0, 6.0)));
    out = over(out, ink(blue * 0.55), fill(far * size));

    let x = clamp(p.x, 0.0, 112.0);
    let top = along(x, array(1.0, -7.5, -12.0, -15.5, -18.0, -19.0, -18.6, -17.8, -15.6, -12.6, -9.8, -7.6, -7.4));
    let low = along(x, array(3.0, 9.5, 13.0, 14.6, 14.2, 12.4, 10.0, 7.2, 4.0, 0.6, -2.8, -5.2, -5.8));
    let nose = length(vec2f(min(p.x - 4.0, 0.0) * 1.0, (p.y - 1.6) * 0.95)) - 4.6;
    var body = max(top - p.y, p.y - low) * 0.95;
    body = select(max(body, p.x - 104.0), max(body, min(nose, 1e3)), p.x < 4.0);
    let hump = shape(p, array(
        vec2f(62.0, -16.0), vec2f(66.0, -19.0), vec2f(70.0, -21.5), vec2f(73.5, -24.0),
        vec2f(77.0, -25.0), vec2f(77.5, -22.5), vec2f(77.0, -19.5), vec2f(79.0, -16.5),
        vec2f(83.0, -14.0), vec2f(81.0, -12.0), vec2f(77.0, -11.0), vec2f(73.0, -11.0),
        vec2f(69.0, -11.5), vec2f(66.0, -12.0), vec2f(63.0, -13.0), vec2f(61.0, -14.5)));
    body = min(body, hump);
    // From -1 on the back to 1 on the belly.
    let v = clamp((p.y - 0.5 * (top + low)) / max(0.5 * (low - top), 0.5), -1.0, 1.0);
    let skin = fbm(p * vec2f(0.10, 0.22), 5);
    var hide = ink(mix(hex(0x5F9DB4), hex(0x12324B), smoothstep(-1.0, 0.25, v)) * (0.72 + 0.55 * skin));
    // Pale underneath, with pleats that run back from the chin.
    let line_of = 0.10 + 0.24 * smoothstep(0.0, 45.0, x) + 0.65 * smoothstep(40.0, 84.0, x);
    let pale = smoothstep(line_of - 0.03, line_of + 0.05, v + 0.12 * (fbm(p * 0.20 + 5.0, 4) - 0.5));
    let pleat = (v - 0.10) * 9.5 + 0.2 * sin(x * 0.05);
    let groove = smoothstep(0.30, 0.06, abs(fract(pleat) - 0.5)) * smoothstep(66.0, 48.0, x);
    var belly = mix(hex(0xDCECE8), hex(0x6FA3B4), smoothstep(0.35, 1.0, v));
    belly *= 1.0 - 0.62 * groove;
    hide.color = mix(hide.color, belly, pale);
    // The long mouth, and knobs on the head.
    let smile = p.y - (2.2 + 0.085 * x - 0.0002 * x * x + 3.4 * smoothstep(20.0, 31.0, x));
    hide.color = mix(hide.color, hex(0x071A29), line(smile * size, 0.7 * size) * smoothstep(31.5, 30.0, x));
    for (var i = 0; i < 9; i++) {
        let n = f32(i);
        let at = vec2f(4.0 + 2.9 * n, -1.4 - 0.55 * n + 1.5 * (hash1(n + 2.0) - 0.5) - 2.2 * f32(i % 2));
        let k = distance(p, at);
        hide.color = mix(hide.color, hex(0x9CC7D2), 0.55 * smoothstep(1.0, 0.2, distance(p, at - vec2f(0.15, 0.25))));
        hide.color *= 1.0 - 0.35 * smoothstep(0.5, 0.0, abs(k - 1.05));
    }
    let look = length((p - vec2f(31.0, 5.6)) * vec2f(0.8, 1.1));
    hide.color = mix(hide.color, hex(0x6FA0B2), smoothstep(1.7, 1.2, look));
    hide.color = mix(hide.color, hex(0x050F18), smoothstep(1.0, 0.75, look));
    hide.color += vec3f(0.9) * smoothstep(0.35, 0.15, distance(p, vec2f(30.6, 5.2)));
    // Barnacles under the chin and scars along the side.
    let spot = cells(p * 0.55);
    hide.color = mix(hide.color, hex(0xE9EFE2), 0.75 * smoothstep(0.26, 0.16, spot.x) * smoothstep(0.56, 0.70, noise(p * 0.16 + 3.0)) * smoothstep(50.0, 10.0, x));
    let scratch = noise(vec2f(p.x * 0.10 + p.y * 0.5, p.y * 2.2 - p.x * 0.5));
    hide.color += hex(0x9CC7D2) * 0.16 * smoothstep(0.80, 0.90, scratch) * (1.0 - pale);
    // The net of light from the waves plays on its back.
    hide.color += hex(0xC8FFF2) * 0.40 * net(p * vec2f(0.13, 0.19)) * smoothstep(0.05, -0.75, v);
    hide.color += hex(0x9FE6EE) * 0.55 * smoothstep(-2.2, 0.0, body) * smoothstep(0.0, -0.6, v);
    hide.color *= mix(1.0, 0.62, smoothstep(0.55, 1.0, v));
    hide.color = mix(hide.color, blue, 0.35 * smoothstep(60.0, 112.0, x));
    hide.height = 0.55 + 0.35 * sqrt(max(1.0 - v * v, 0.0)) - 0.12 * groove * pale;
    hide.rough = 0.3;
    out = over(out, hide, fill(body * size));

    // Flukes, seen a little from above.
    let flukes = shape(p, array(
        vec2f(98.0, -10.4), vec2f(103.0, -14.0), vec2f(108.0, -21.0), vec2f(115.0, -27.5),
        vec2f(121.0, -29.5), vec2f(119.0, -23.0), vec2f(116.0, -17.0), vec2f(112.5, -13.0),
        vec2f(113.0, -10.5), vec2f(118.0, -9.0), vec2f(123.0, -5.0), vec2f(126.0, 0.5),
        vec2f(119.0, -0.5), vec2f(111.0, -2.5), vec2f(104.0, -4.5), vec2f(98.0, -2.6)));
    var tail = ink(mix(hex(0x0F2A40), hex(0x4F8BA6), smoothstep(0.0, -28.0, p.y + 0.25 * (p.x - 110.0))));
    tail.color *= 0.85 + 0.3 * noise(p * vec2f(0.5, 0.25));
    tail.color = mix(tail.color, hex(0xDDEFF0), 0.6 * smoothstep(-0.9, -0.2, flukes) * step(p.x, 126.0));
    tail.height = 0.6;
    out = over(out, tail, fill(flukes * size));

    // The near fin, a third as long as the whale, with a knobbly front edge.
    let fin = shape(p, array(
        vec2f(36.0, 7.0), vec2f(39.0, 12.0), vec2f(44.0, 19.0), vec2f(51.0, 26.0),
        vec2f(59.0, 32.0), vec2f(67.0, 36.0), vec2f(74.0, 37.5), vec2f(77.0, 36.0),
        vec2f(73.0, 32.0), vec2f(68.0, 27.0), vec2f(62.0, 21.0), vec2f(57.0, 15.0),
        vec2f(53.0, 10.0), vec2f(49.0, 6.0), vec2f(44.0, 4.0), vec2f(39.0, 4.0)));
    let lead = p.y - 0.72 * p.x + 14.0;
    let edge = fin + 0.55 * sin((p.x + p.y) * 0.62) * smoothstep(-3.0, 5.0, lead);
    out.color *= mix(0.55, 1.0, smoothstep(0.0, 3.0, fin) );
    var paddle = ink(mix(hex(0xE6F3EE), hex(0x5E93A8), smoothstep(6.0, 36.0, p.y)));
    paddle.color = mix(paddle.color, hex(0x1A4059), smoothstep(0.42, 0.62, fbm(p * 0.14 + 2.0, 4) + 0.35 * smoothstep(14.0, 2.0, p.y)));
    paddle.color *= 0.85 + 0.25 * noise(vec2f(lead * 0.9, p.x * 0.10));
    paddle.color += hex(0xBFF5F0) * 0.35 * smoothstep(-1.2, 0.0, edge) * smoothstep(2.0, -6.0, lead);
    paddle.height = 0.85;
    paddle.rough = 0.3;
    return over(out, paddle, fill(edge * size));
}

fn paint(p: vec2f) -> Ink {
    let down = (p.y + 62.5) / 125.0;
    var out = ink(mix(mix(hex(0x5CC6D2), hex(0x1878A6), smoothstep(0.0, 0.26, down)), mix(hex(0x0B4478), hex(0x041B3A), smoothstep(0.45, 0.95, down)), smoothstep(0.16, 0.66, down)));
    let far = 1.0 / max(p.y + 70.0, 1.0);
    out.color += hex(0xF2FFF6) * 0.5 * net(vec2f((p.x + 20.0) * far * 1.7, far * 55.0)) * smoothstep(-42.0, -62.0, p.y);
    let light = shafts(p);
    out.color += hex(0xBDF6EE) * 0.36 * light;
    out.color += hex(0xFFFFFF) * 0.35 * exp(-length((p - vec2f(-20.0, -66.0)) * vec2f(0.6, 1.0)) / 10.0);
    // The deep hills of the sea floor.
    for (var i = 0; i < 2; i++) {
        let n = f32(i);
        let crest = 27.0 + 8.0 * n - 13.0 * (fbm(vec2f(p.x * 0.022 + 4.0 * n, 6.0 + n), 4) - 0.4);
        out.color = mix(out.color, mix(hex(0x0A3B68), hex(0x062447), n), smoothstep(-1.0, 1.5, p.y - crest));
    }
    // A shoal in the distance.
    let q = p / vec2f(4.2, 2.6);
    let c = floor(q);
    let h = hash22(c + 2.0);
    let f = (q - c - 0.3 - 0.4 * h) * vec2f(4.2, 2.6);
    let speck = max(abs(f.y) - 0.42 * (1.0 - pow(f.x / 1.3, 2.0)), abs(f.x) - 1.3);
    let shoal = step(length((p - vec2f(22.0, -46.0)) / vec2f(19.0, 8.5)), 0.6 + 0.5 * h.x);
    out.color = mix(out.color, hex(0x0F5E8C), 0.85 * fill(speck) * shoal);

    // The calf keeps close.
    let calf = (rot(0.10) * (p - vec2f(-62.0, 29.5))) / 0.34;
    out = whale(out, calf, 0.34);
    out.color = mix(out.color, hex(0x1668A0), 0.10);
    let big = (rot(-0.05) * (p - vec2f(-67.0, -14.0))) / 0.90;
    out = whale(out, big, 0.90);
    // Some of the light falls in front of them.
    out.color += hex(0xBDF6EE) * 0.10 * light;
    for (var i = 0; i < 3; i++) {
        let size = 6.0 + 4.0 * f32(i);
        let m = p / size + 5.1 * f32(i);
        let k = floor(m);
        let o = hash22(k + 8.0);
        let r = distance(m, k + 0.2 + 0.6 * o) * size;
        out.color += hex(0xCFF6F2) * 0.30 * exp(-r * r / (0.04 + 0.08 * f32(i))) * step(0.5, o.y);
    }
    let base = hex(0x04182E);
    let trim = hex(0xBFE6EA);
    out = dial(out, p, vec2f(56.0, -42.5), 9.0, 9.4, base, trim);
    out = dial(out, p, vec2f(56.0, -11.5), 7.0, 6.6, base, trim);
    return dial(out, p, vec2f(56.0, 15.5), 7.0, 8.6, base, trim);
}
