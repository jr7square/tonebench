// A coral reef under a bright sea. Five domes of brain coral carry the knobs, with
// a fan, a thicket of staghorn and a stand of tube sponges behind them.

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

fn net(p: vec2f) -> f32 {
    let q = p + 1.6 * vec2f(noise(p * 0.5), noise(p * 0.5 + 7.0));
    let c = cells(q);
    return 1.0 - smoothstep(0.0, 0.17, c.y - c.x);
}

fn sea(p: vec2f) -> Ink {
    let down = (p.y + 62.5) / 100.0;
    var out = ink(mix(mix(hex(0x8BE9DC), hex(0x1FA3BF), smoothstep(0.0, 0.32, down)), hex(0x0A4C86), smoothstep(0.25, 0.95, down)));
    let sun = p - vec2f(18.0, -120.0);
    let a = atan2(sun.x, sun.y);
    let shaft = noise(vec2f(a * 16.0, 1.0)) * 0.6 + noise(vec2f(a * 41.0, 4.0)) * 0.4;
    out.color += hex(0xD9FFF0) * 0.34 * smoothstep(0.42, 0.85, shaft) * exp(-(p.y + 62.5) / 40.0);
    // The surface from below.
    let far = 1.0 / max(p.y + 71.0, 1.0);
    out.color += hex(0xFFFFFF) * 0.35 * net(vec2f(p.x * far * 1.6, far * 60.0)) * smoothstep(-44.0, -62.0, p.y);
    // Reefs in the distance.
    for (var i = 0; i < 2; i++) {
        let n = f32(i);
        let crest = -2.0 + 11.0 * n - 17.0 * (fbm(vec2f(p.x * 0.035 + 9.0 * n, n), 4) - 0.35);
        out.color = mix(out.color, mix(hex(0x1C82A8), hex(0x125A86), n), fill(crest - p.y));
    }
    return out;
}

fn fish(under: Ink, p: vec2f, at: vec2f, size: f32, turn: f32, kind: f32) -> Ink {
    let w = rot(-turn) * (p - at) / size;
    let t = clamp(w.x * 0.5 + 0.5, 0.0, 1.0);
    let high = 0.62 * pow(sin(PI * pow(t, 0.8)), 0.8);
    var d = max(abs(w.y) - high, abs(w.x) - 1.0);
    let tail = max(abs(w.y) - 0.10 - 0.62 * (w.x - 0.82), max(0.82 - w.x, w.x - 1.45 + 0.5 * (0.5 - abs(w.y))));
    let fin = max(abs(w.x - 0.15 - 0.25 * abs(w.y)) - 0.42, abs(w.y) - high - 0.20 * smoothstep(-0.4, 0.5, w.x));
    var out = under;
    let hue = select(hex(0xFFC52E), hex(0xFF7A45), kind > 0.5);
    let back = select(hex(0x1B4FB5), hex(0xFFF2DC), kind > 0.5);
    var trim = ink(hue * (0.85 + 0.25 * sin(w.y * 34.0)));
    trim.height = 0.6;
    out = over(out, trim, fill(min(tail, fin) * size));
    var body = ink(mix(hue * 1.1, hue * 0.55, smoothstep(-0.4, 0.6, w.y)));
    let band = select(smoothstep(0.05, -0.05, w.y + 0.12 - 0.1 * w.x), step(abs(fract(w.x * 1.35 + 0.25) - 0.5), 0.16), kind > 0.5);
    body.color = mix(body.color, back, band);
    body.color += vec3f(0.10) * net(w * 6.0);
    body.color += vec3f(0.35) * smoothstep(0.22, 0.0, abs(w.y + 0.34 * high / 0.62)) * step(kind, 0.5);
    body.height = 0.75;
    body.rough = 0.2;
    out = over(out, body, fill(d * size));
    let pupil = length(w - vec2f(-0.66, -0.10));
    out = over(out, ink(hex(0xFFF8E6)), fill((pupil - 0.13) * size));
    return over(out, ink(hex(0x101420)), fill((pupil - 0.075) * size));
}

// A flat net of branches that grows from one foot.
fn fan(under: Ink, p: vec2f, foot: vec2f, reach: f32, lean: f32) -> Ink {
    let w = rot(lean) * (p - foot);
    let r = length(w);
    let a = atan2(w.x, -w.y);
    let edge = reach * (0.86 + 0.16 * noise(vec2f(a * 3.0, 2.0)) - 0.22 * a * a) * step(abs(a), 1.35);
    let q = vec2f(a * (6.0 + 0.13 * r) + 0.8 * noise(p * 0.12), log(r + 5.0) * 7.0);
    let c = cells(q);
    let mesh = (c.y - c.x) * (1.0 + 0.030 * r);
    let split = a * 4.0 + 0.55 * sin(r * 0.16 + a * 4.0);
    let rib = abs(split - round(split)) * r / 4.0 - 0.75 * (1.0 - r / reach) - 0.18;
    let d = max(min(mesh - 0.24, rib), r - edge);
    var out = under;
    out = over(out, ink(mix(under.color, hex(0xC04A9A), 0.22)), fill(r - edge));
    var coral = ink(mix(hex(0x8E1E72), hex(0xFF7FB4), smoothstep(0.0, reach, r)));
    coral.height = 0.7;
    return over(out, coral, fill(d));
}

fn staghorn(under: Ink, p: vec2f, foot: vec2f) -> Ink {
    var near = 1e9;
    var tip = 0.0;
    for (var i = 0; i < 9; i++) {
        let n = f32(i);
        let a = (n - 4.0) * 0.24 + 0.14 * (hash1(n + 3.0) - 0.5);
        let long = 25.0 + 13.0 * hash1(n + 11.0) - 0.8 * abs(n - 4.0);
        let way = vec2f(sin(a), -cos(a));
        let top = foot + way * long;
        for (var k = 0; k < 5; k++) {
            var s = foot;
            var e = top;
            if k > 0 {
                let m = f32(k);
                s = foot + way * long * (0.24 + 0.16 * m);
                let b = a + select(-0.75, 0.75, (i + k) % 2 == 0);
                e = s + vec2f(sin(b), -cos(b)) * (9.5 - 1.3 * m);
            }
            let ab = e - s;
            let t = clamp(dot(p - s, ab) / dot(ab, ab), 0.0, 1.0);
            let wide = select(mix(1.25, 0.6, t), mix(2.1, 0.8, t), k == 0);
            let d = distance(p, s + ab * t) - wide;
            if d < near {
                near = d;
                tip = select(t, 0.5 + 0.5 * t, k > 0);
            }
        }
    }
    var out = under;
    out.color *= mix(0.6, 1.0, smoothstep(0.0, 2.5, near));
    var coral = ink(mix(mix(hex(0xB5561B), hex(0xFFB23E), smoothstep(0.0, 0.8, tip)), hex(0xFFF3CC), smoothstep(0.82, 1.0, tip)));
    coral.color *= mix(0.55, 1.1, smoothstep(0.0, -1.0, near)) * (0.88 + 0.24 * noise(p * 2.6));
    coral.height = 0.75;
    return over(out, coral, fill(near));
}

fn sponge(under: Ink, p: vec2f, x: f32, top: f32, r: f32, lean: f32) -> Ink {
    let w = vec2f(p.x - x - lean * (p.y - top) * 0.25, p.y - top);
    let wide = r * (1.0 - 0.10 * smoothstep(0.0, 30.0, w.y) + 0.05 * sin(w.y * 0.5));
    let ring = length(w / vec2f(1.0, 0.42)) - r;
    let d = min(max(abs(w.x) - wide, -w.y), ring * 0.6);
    var out = under;
    out.color *= mix(0.6, 1.0, smoothstep(0.0, 3.0, d));
    let light = sqrt(max(1.0 - pow(w.x / (r * 1.05), 2.0), 0.0));
    var skin = ink(mix(hex(0x4A2C8F), hex(0xB99CFF), light * (0.7 + 0.3 * noise(vec2f(w.x * 1.8, w.y * 0.35)))));
    skin.color *= mix(1.0, 0.55, smoothstep(5.0, 45.0, w.y));
    skin.height = 0.5 + 0.35 * light;
    out = over(out, skin, fill(d));
    let mouth = length(w / vec2f(1.0, 0.42)) - r * 0.72;
    return over(out, ink(mix(hex(0x1A0E45), hex(0x5A3AA8), smoothstep(-1.0, 1.0, w.y))), fill(mouth * 0.6));
}

fn anemone(under: Ink, p: vec2f, foot: vec2f) -> Ink {
    var out = under;
    for (var i = 0; i < 19; i++) {
        let n = f32((i * 7) % 19);
        let a = (n - 9.0) * 0.155;
        let long = 12.0 + 3.0 * hash1(n + 2.0);
        let up = clamp((foot.y - p.y) / (long * cos(a)), 0.0, 1.0);
        let x = foot.x + a * 4.0 + sin(a) * long * up + 1.0 * sin(up * 4.0 + n * 1.9) * up;
        let end = vec2f(foot.x + a * 4.0 + sin(a) * long + sin(4.0 + n * 1.9), foot.y - long * cos(a));
        let d = min(max((abs(p.x - x) - 0.75) * cos(a), max(foot.y - long * cos(a) - p.y, p.y - foot.y)), distance(p, end) - 1.15);
        out.color *= mix(0.75, 1.0, smoothstep(0.0, 0.9, d));
        var arm = ink(mix(hex(0x2E8F6E), hex(0xC9F7B0), up));
        arm.color = mix(arm.color, hex(0xFF9FD0), fill(distance(p, end) - 1.15));
        arm.height = 0.8;
        out = over(out, arm, fill(d));
    }
    return out;
}

fn brain(under: Ink, p: vec2f, at: vec2f, r: f32, dark: vec3f, light: vec3f, seed: f32) -> Ink {
    let w = (p - at) / vec2f(r * 1.12, r);
    let l = length(w);
    let edge = (l - 1.0) * r - 0.7 * noise(p * 0.45 + seed);
    var out = under;
    out.color *= mix(0.4, 1.0, smoothstep(0.0, 5.0, edge));
    // Folds that wander over a dome.
    let z = sqrt(max(1.0 - min(l, 1.0) * l, 0.02));
    let q = w * r / (0.45 + 0.55 * z) * 0.15 + seed;
    let bend = fbm(q, 3) * 26.0 + 1.6 * noise(q * 3.0);
    let fold = 0.5 + 0.5 * sin(bend * 1.35);
    let lit = clamp(0.30 + 0.75 * dot(vec3f(w, z), normalize(vec3f(-0.25, -0.85, 0.55))), 0.08, 1.2);
    var coral = ink(mix(dark, light, smoothstep(0.15, 0.85, fold)) * lit);
    coral.color += hex(0xD8FFF0) * 0.22 * net(p * 0.16 + seed) * clamp(-w.y + 0.2, 0.0, 1.0);
    coral.height = 0.35 + 0.35 * z + 0.25 * fold;
    coral.rough = 0.55;
    return over(out, coral, fill(edge));
}

fn paint(p: vec2f) -> Ink {
    var out = sea(p);
    for (var i = 0; i < 7; i++) {
        let n = f32(i);
        let at = vec2f(-22.0 + 7.8 * n, -46.0 + 5.5 * sin(n * 1.7) + 0.6 * n);
        out = fish(out, p, at, 3.0 + 0.7 * hash1(n), 0.10 * sin(n * 2.0), 0.0);
    }
    out = fan(out, p, vec2f(-50.0, 12.0), 58.0, 0.12);
    out = sponge(out, p, 63.0, -25.0, 5.0, -0.15);
    out = sponge(out, p, 40.0, -20.0, 4.0, 0.2);
    out = sponge(out, p, 51.5, -36.0, 5.6, 0.05);
    out = staghorn(out, p, vec2f(3.0, 12.0));
    out = fish(out, p, vec2f(-28.0, -21.0), 6.2, 0.12, 1.0);
    out = fish(out, p, vec2f(-14.5, -29.0), 4.4, -0.15, 1.0);
    out = anemone(out, p, vec2f(15.0, 6.0));

    out = brain(out, p, vec2f(-29.0, 16.0), 18.5, hex(0x0F6B5C), hex(0x9BE8A0), 3.0);
    out = brain(out, p, vec2f(29.0, 15.0), 18.5, hex(0xA83A2C), hex(0xFFB38A), 12.0);
    out = brain(out, p, vec2f(-59.0, 21.0), 18.0, hex(0xA65B12), hex(0xFFDF80), 21.0);
    out = brain(out, p, vec2f(59.0, 21.0), 18.0, hex(0x86306F), hex(0xFFA9D5), 33.0);
    out = brain(out, p, vec2f(0.0, 21.0), 18.0, hex(0x274E9C), hex(0x9FD0FF), 45.0);

    // Shaded rock below for the name.
    let ledge = p.y - 34.0 + 2.6 * noise(vec2f(p.x * 0.13, 3.0)) + 1.2 * noise(vec2f(p.x * 0.5, 8.0));
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, -ledge));
    let rough = fbm(p * vec2f(0.10, 0.20), 5);
    var rock = ink(mix(hex(0x0A2C4C), hex(0x15536E), rough) * mix(1.15, 0.7, smoothstep(0.0, 24.0, ledge)));
    let calm = smoothstep(2.0, 7.0, ledge);
    rock.color += hex(0x7FF0E0) * 0.16 * net(p * vec2f(0.12, 0.2)) * (1.0 - calm);
    rock.height = 0.35 + 0.2 * rough;
    rock.rough = 0.6;
    out = over(out, rock, fill(-ledge));
    out = over(out, foil(hex(0xBDF3DA)), line(ledge, 0.35) * 0.7);

    let base = hex(0x06263C);
    let trim = hex(0xFFE3B0);
    out = dial(out, p, vec2f(-59.0, 13.5), 7.0, 8.6, base, trim);
    out = dial(out, p, vec2f(-29.0, 7.5), 7.0, 6.4, base, trim);
    out = dial(out, p, vec2f(0.0, 13.5), 7.0, 6.8, base, trim);
    out = dial(out, p, vec2f(29.0, 7.5), 7.0, 7.4, base, trim);
    return dial(out, p, vec2f(59.0, 13.5), 7.0, 6.8, base, trim);
}
