// Northern lights over a lake without a breath of wind. What hangs in the sky
// comes back from the water, a little blurred.

const SHORE: f32 = -11.0;

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.8;
    return out;
}

// Where a curtain of light hangs, as a height over x.
fn hem(x: f32, seed: f32) -> f32 {
    return 7.0 * sin(x * 0.043 + seed * 2.1) + 4.0 * sin(x * 0.097 + seed * 4.7 + 1.0) + 1.6 * sin(x * 0.23 + seed);
}

fn aurora(p: vec2f) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        // The curtains lean, as they do overhead.
        let x = p.x + (0.32 - 0.22 * n) * (p.y + 40.0);
        let bottom = -27.0 - 8.5 * n + hem(x, n + 0.6);
        let up = bottom - p.y;
        let rays = 0.45 + 0.75 * fbm(vec2f(x * 0.55, n * 7.0 + 0.012 * up), 4);
        let broad = smoothstep(0.25, 0.75, fbm(vec2f(x * 0.030 + n * 3.0, 2.0), 3) + 0.12);
        let sheet = smoothstep(-1.2, 0.8, up) * exp(-max(up, 0.0) / (8.5 + 5.0 * rays));
        let green = mix(hex(0x5CFFB0), hex(0x25C7B2), smoothstep(0.0, 14.0, up));
        let tint = mix(green, hex(0x7A5BD8), smoothstep(9.0, 26.0, up));
        sum += tint * sheet * rays * broad * (1.05 - 0.24 * n);
    }
    return sum;
}

// Sky and mountains, for `y` above the shore.
fn above(p: vec2f) -> Ink {
    let low = smoothstep(-62.0, SHORE, p.y);
    var out = ink(mix(hex(0x050D24), hex(0x1B4A63), low * low));
    out.height = 0.3;
    let s = floor(p * 0.42);
    let at = hash22(s);
    let star = distance(p * 0.42, s + 0.15 + 0.7 * at) / 0.42;
    let size = 0.10 + 0.30 * pow(hash21(s + 3.0), 6.0);
    let there = fill(star - size) * step(0.68, hash21(s + 7.0));
    let dust = smoothstep(0.5, 0.8, fbm(rot(0.5) * p * vec2f(0.022, 0.06) + 3.0, 5));
    out.color += hex(0x4F6FA5) * 0.22 * dust;
    let light = aurora(p);
    out.color += light * 0.95;
    out.glow = light * 0.32;
    var speck = foil(hex(0xF2FAFF));
    speck.height = 0.34;
    out = over(out, speck, there);

    // Snowy mountains, two ranges.
    for (var i = 0; i < 2; i++) {
        let n = f32(i);
        let k = mix(0.034, 0.052, n);
        let tall = mix(30.0, 17.0, n);
        let x = p.x * k + 5.0 + 9.0 * n;
        let y = SHORE - 1.0 - tall * (ridged(vec2f(x, 2.0 + n), 5) - 0.24) * (0.75 + 0.35 * sin(p.x * 0.05 + 1.0 + 2.4 * n));
        let into = p.y - y;
        let face_ = ridged(vec2f(p.x * 0.13 + 0.10 * into + n * 5.0, p.y * 0.10), 5);
        let next = ridged(vec2f((p.x - 0.8) * 0.13 + 0.10 * into + n * 5.0, p.y * 0.10), 5);
        let lit = clamp(0.5 + 3.0 * (face_ - next), 0.0, 1.0);
        var snow = mix(hex(0x12304A), hex(0x9FD9D2), lit * 0.75);
        let bare = smoothstep(0.42, 0.62, noise(vec2f(p.x * 0.5, p.y * 0.8)) + 0.05 * into - 0.15);
        snow = mix(snow, hex(0x0A1E31), bare * 0.7);
        snow = mix(snow, hex(0x1C5566), mix(0.5, 0.18, n) + 0.25 * smoothstep(4.0, 16.0, into));
        var rock = ink(snow);
        rock.height = 0.4 + 0.15 * n;
        rock.glow = hex(0x39B58E) * 0.05 * lit;
        out = over(out, rock, fill(-into));
    }
    return out;
}

fn fir(p: vec2f, foot: vec2f, tall: f32) -> vec2f {
    let q = p - foot;
    let t = (q.y + tall) / tall;
    let w = abs(q.x);
    let tier = fract(t * 9.0 + 3.0 * w / tall);
    let half = tall * 0.17 * t * (0.5 + 0.5 * tier) + 0.10;
    let trunk = max(w - 0.03 * tall, abs(q.y - 0.02 * tall) - 0.05 * tall);
    let body = max(w - half, max(-t * tall, q.y));
    // Second value: snow on the top of each tier.
    return vec2f(min(body, trunk), (1.0 - tier) * step(0.0, t));
}

// Firs along both sides of the lake, as seen from the water.
fn shore(under: Ink, p: vec2f) -> Ink {
    var out = under;
    // A low bank.
    let bank = SHORE - 0.9 - 2.2 * smoothstep(28.0, 62.0, abs(p.x + 4.0)) - 0.6 * noise(vec2f(p.x * 0.3, 1.0));
    var snow = ink(mix(hex(0x6FA9B5), hex(0x173B50), smoothstep(0.0, 2.2, p.y - bank)));
    snow.height = 0.6;
    for (var layer = 0; layer < 2; layer++) {
        let l = f32(layer);
        let gap = mix(2.6, 4.6, l);
        let i = floor(p.x / gap);
        for (var k = -1; k <= 1; k++) {
            let id = i + f32(k);
            let r = hash22(vec2f(id, 5.0 + 20.0 * l));
            let x = (id + 0.15 + 0.7 * r.x) * gap;
            let side = smoothstep(16.0 + 10.0 * l, 64.0, abs(x + 4.0));
            let tall = mix(2.0, mix(13.0, 27.0, l), side) * mix(0.6, 1.1, r.y);
            let tree = fir(p, vec2f(x, bank + 0.7 + 0.8 * l), tall);
            let lean = clamp(0.5 + (p.x - x) / (0.2 * tall) * -sign(x + 4.0), 0.0, 1.0);
            var wood = ink(mix(hex(0x04121C), hex(0x0E3A40), lean * 0.8 + 0.2 * (1.0 - l)));
            let frost = smoothstep(0.62, 0.95, tree.y) * (0.35 + 0.65 * lean);
            wood.color = mix(wood.color, hex(0xA5E0D6), frost * 0.75);
            wood.height = 0.6 + 0.2 * l;
            wood.rough = 0.7;
            if l > 0.5 && side < 0.02 {
                continue;
            }
            out = over(out, wood, fill(tree.x));
        }
        if layer == 0 {
            out = over(out, snow, fill(bank - p.y));
        }
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out: Ink;
    let down = p.y - SHORE;
    if down < 0.0 {
        out = shore(above(p), p);
    } else {
        // The lake mirrors it all, stretched and broken by the faintest ripples.
        let ripple = fbm(vec2f(p.x * 0.05, 9.0 * log(down + 4.0)), 4) - 0.5;
        let fine = noise(vec2f(p.x * 0.25, 22.0 * log(down + 5.0))) - 0.5;
        let push = (0.6 + 0.10 * down) * (ripple * 2.2 + fine * 0.8);
        let from_ = vec2f(p.x + push, SHORE - down * 1.18 - 0.4);
        out = shore(above(from_), from_);
        out.foil = 0.0;
        let fade = exp(-down / 38.0);
        out.color = mix(hex(0x041222), out.color * 0.78, fade);
        out.color += hex(0x1F6F74) * 0.16 * smoothstep(0.12, 0.42, fine) * fade;
        out.glow *= 0.55 * fade;
        out.height = 0.3;
        out.rough = 0.12;
        // Mist along the far shore.
        out.color = mix(out.color, hex(0x7FC9C4), 0.42 * exp(-down / 1.6) * (0.4 + fbm(vec2f(p.x * 0.09, 3.0), 3)));
    }
    let veil = fbm(vec2f(p.x * 0.045 + 4.0, p.y * 0.35), 4);
    out.color = mix(out.color, hex(0x8FD3CB), 0.40 * smoothstep(0.42, 0.75, veil) * exp(-pow((p.y - SHORE + 1.0) / 2.2, 2.0)));

    // A small boat on its rope, with a lantern.
    let b = p - vec2f(-15.0, -5.2);
    for (var side = 0; side < 2; side++) {
        let mirrored = side == 1;
        let q = select(b, vec2f(b.x + 0.25 * sin(b.y * 3.0), 2.6 - b.y), mirrored);
        let dim = select(1.0, 0.45, mirrored);
        let sheer = -0.7 - 0.0085 * q.x * q.x - 0.014 * q.x;
        let keel = 1.35 - 0.0007 * pow(q.x, 4.0);
        let hull = max(sheer - q.y, max(q.y - keel, abs(q.x) - 7.6));
        var wood = ink(mix(hex(0x7A3F24), hex(0x2A1310), smoothstep(-1.0, 1.4, q.y)) * dim);
        let plank = abs(fract((q.y + 0.008 * q.x * q.x) / 0.8) - 0.5) * 0.8;
        wood.color *= mix(0.6, 1.0, smoothstep(0.02, 0.12, plank));
        wood.height = select(0.8, 0.3, mirrored);
        let inside = max(abs(q.y - sheer + 0.15) - 0.35, abs(q.x) - 7.2);
        out = over(out, wood, fill(hull) * select(1.0, 0.7, mirrored));
        var rim = ink(hex(0xD59A5C) * dim);
        rim.height = 0.9;
        out = over(out, rim, fill(inside) * select(1.0, 0.6, mirrored));
        let post = segment(q, vec2f(5.6, -1.6), vec2f(5.6, -6.2)) - 0.16;
        out = over(out, ink(hex(0x3A2116) * dim), fill(post));
        let lamp = length((q - vec2f(5.6, -6.6)) * vec2f(1.0, 0.8));
        var flame = ink(hex(0xFFD48A) * dim);
        flame.glow = hex(0xFFB55A) * 0.9 * dim;
        out = over(out, flame, fill(lamp - 0.75));
        out.color += hex(0xFFA950) * 0.6 * dim * exp(-lamp / 1.7);
        out.glow += hex(0xFFA950) * 0.35 * dim * exp(-lamp / 2.2);
    }

    // Deep water for the knobs and the name.
    out.color *= mix(1.0, 0.55, smoothstep(-2.0, 14.0, p.y));
    // Rings on the water around every knob, touching their neighbours'.
    for (var i = 0; i < 6; i++) {
        let v = p - vec2f(-53.5 + 21.4 * f32(i), 10.5);
        let l = length(v);
        let half = array(7.6, 7.9, 11.6, 7.8, 7.8, 6.7)[i];
        let label = box(v - vec2f(0.0, 11.8), vec2f(half, 2.4), 2.4);
        let plate = min(l - 9.4, label);
        out.color *= mix(0.55, 1.0, smoothstep(0.0, 2.6, plate));
        var deep = ink(hex(0x05192A));
        deep.height = 0.35;
        deep.rough = 0.2;
        out = over(out, deep, fill(plate));
        out = over(out, foil(hex(0x8FE6C8)), line(plate, 0.4));
        let a = atan2(v.x, -v.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * l;
        out = over(out, foil(hex(0xBFF5E0)), fill(max(off - 0.17, abs(l - 8.3) - 0.5)) * step(abs(round(a)), 5.1));
        for (var ring = 1; ring < 4; ring++) {
            let r = 9.4 + 2.3 * f32(ring) + 0.35 * f32(ring * ring);
            let flat_ = length(v * vec2f(1.0, 1.0)) - r;
            out = over(out, foil(hex(0x4FA79A)), line(flat_, 0.22) * (0.55 - 0.13 * f32(ring)) * fill(-label + 1.0) * step(3.0, p.y));
        }
    }
    return out;
}
