// A little steam train on a stone viaduct, in a valley full of autumn.

const DECK: f32 = 5.0;
const PITCH: f32 = 17.0;
const SHORE: f32 = 31.5;

fn stone(p: vec2f, course: f32) -> vec3f {
    let row = floor(p.y / course);
    let x = p.x / (course * 2.3) + 0.5 * (row - 2.0 * floor(row * 0.5));
    let h = hash21(vec2f(floor(x), row));
    let joint = min(fract(x) * 2.3, fract(p.y / course)) * course;
    let grain = fbm(p * 1.4, 4);
    return mix(hex(0xA88B6C), hex(0xE6CDA4), h) * (0.68 + 0.5 * grain) * mix(0.62, 1.0, smoothstep(0.05, 0.28, joint));
}

// Trees as leafy crowns in rows: colour, and in w how much of a crown is here.
fn wood(p: vec2f, size: f32, seed: f32, warm: f32) -> vec4f {
    var out = vec4f(0.0);
    let ragged = vec2f(fbm(p * 2.2 / size + seed, 5), fbm(p * 2.2 / size + seed + 40.0, 5)) - 0.5;
    let w = p + size * 0.85 * ragged;
    let leaves = fbm(p * 7.0 / size + seed, 3);
    // Rows further down stand in front.
    let row = floor(w.y / (size * 0.5));
    for (var j = -1; j <= 2; j++) {
        let y = row + f32(j);
        let shift = 0.5 * (y - 2.0 * floor(y * 0.5));
        let cell = floor(w.x / size + shift);
        for (var i = -1; i <= 1; i++) {
            let c = vec2f(cell + f32(i), y);
            let h = hash22(c + seed);
            let at = vec2f((c.x + 0.5 - shift + 0.7 * (h.x - 0.5)) * size, (y + 0.5 + 0.5 * (h.y - 0.5)) * size * 0.5);
            let grow = 0.48 + 0.2 * hash21(c + seed + 7.0);
            let q = (w - at) / size;
            let d = length(q * vec2f(1.0, 0.8)) - grow;
            if d < 0.0 {
                let k = hash21(c + seed + 31.0);
                var tone = mix(hex(0xA8481A), hex(0xDD8A26), smoothstep(0.15, 0.6, k));
                tone = mix(tone, hex(0xE9B840), step(0.78, k));
                tone = mix(tone, hex(0x8A2C1C), step(k, 0.12));
                tone = mix(hex(0x4C6230), tone, step(hash21(c + seed + 77.0), warm));
                // Lit from the upper left.
                let lit = saturate(0.5 - 0.95 * q.y - 0.6 * q.x);
                tone *= 0.30 + 1.15 * lit * (0.45 + 1.1 * leaves);
                out = vec4f(mix(out.rgb, tone, saturate(-d * 7.0)), max(out.w, saturate(-d * 7.0)));
            }
        }
    }
    return vec4f(out.rgb, out.w * (0.6 + 0.4 * leaves));
}

fn hill(p: vec2f, crest: f32, size: f32, seed: f32, warm: f32, haze: vec3f, far: f32) -> Ink {
    let trees = wood(p, size, seed, warm);
    let gap = mix(hex(0x3E3A1E), hex(0x8C8436), fbm(p * 0.2 + seed, 3)) * 0.7;
    var i = ink(mix(gap, trees.rgb, trees.w));
    i.color = mix(i.color, haze, far);
    i.height = mix(0.30, 0.5, trees.w) * (1.0 - 0.6 * far);
    i.rough = 0.8;
    return i;
}

fn metal(color: vec3f, light: f32) -> Ink {
    var i = ink(color * (0.3 + 1.3 * light));
    i.rough = 0.35;
    i.height = 0.75;
    return i;
}

fn wheel(under: Ink, p: vec2f, radius: f32) -> Ink {
    let r = length(p);
    let a = atan2(p.y, p.x) / (TAU / 10.0);
    let spoke = abs(a - round(a)) * (TAU / 10.0) * r - 0.09;
    var out = over(under, ink(hex(0x17130F)), fill(r - radius));
    out = over(out, metal(hex(0xB43A22), 0.6), max(line(r - radius + 0.28, 0.42), fill(spoke) * fill(r - radius)));
    return out;
}

// Loco and carriages, running to the left. The rail is at y = 0.
fn train(under: Ink, p: vec2f) -> Ink {
    var out = under;
    // Carriages.
    for (var i = 0; i < 3; i++) {
        let q = p - vec2f(1.0 + 17.6 * f32(i), -4.7);
        let body = box(q, vec2f(8.1, 3.0), 0.5);
        let top = max(length((q - vec2f(0.0, 5.0)) * vec2f(0.12, 1.0)) - 8.9, abs(q.x) - 8.4);
        out = over(out, metal(hex(0x4A4440), 0.55 - 0.2 * (q.y + 3.5)), fill(max(top, q.y + 2.6)));
        let paint_ = select(hex(0x8C1F1C), hex(0xEBD9AC), q.y < 0.0);
        out = over(out, metal(paint_, 0.62 - 0.07 * q.y), fill(body));
        let cell = (fract((q.x + 7.4) / 2.96) - 0.5) * 2.96;
        let pane = box(vec2f(cell, q.y + 1.3), vec2f(0.98, 0.98), 0.25);
        var glass = ink(mix(hex(0x2B4A5A), hex(0xBFE0E6), saturate(0.4 - 0.5 * (q.y + 1.3) + 0.2 * cell)));
        glass.glow = hex(0xFFC46A) * 0.14;
        out = over(out, glass, fill(max(pane, abs(q.x) - 7.3)));
        out = over(out, metal(hex(0xF0C060), 0.6), line(q.y - 0.15, 0.22) * fill(body));
        out = over(out, ink(hex(0x1A1613)), fill(box(q - vec2f(0.0, 3.3), vec2f(7.6, 0.4), 0.1)));
        for (var k = -1; k <= 1; k += 2) {
            for (var m = -1; m <= 1; m += 2) {
                out = wheel(out, q - vec2f(5.2 * f32(k) + 1.15 * f32(m), 3.75), 0.95);
            }
        }
    }
    // Tender and locomotive.
    let e = p - vec2f(-24.0, 0.0);
    let green = hex(0x1F5A3C);
    let tender = box(e - vec2f(12.0, -4.4), vec2f(3.6, 2.7), 0.4);
    out = over(out, metal(green, 0.6 - 0.09 * (e.y + 4.4)), fill(tender));
    let coal = max(length((e - vec2f(12.0, -6.4)) * vec2f(0.55, 1.0)) - 1.7 - 0.5 * noise(e * 3.0), e.y + 6.9);
    out = over(out, metal(hex(0x25242A), noise(e * 4.0)), fill(coal));
    let cab = box(e - vec2f(5.8, -5.7), vec2f(2.3, 3.9), 0.3);
    out = over(out, metal(green, 0.6 - 0.05 * (e.y + 5.7)), fill(cab));
    var warm = ink(hex(0xFFC46A));
    warm.glow = hex(0xFFB04A) * 0.35;
    out = over(out, warm, fill(box(e - vec2f(5.9, -7.4), vec2f(1.0, 1.0), 0.2)));
    out = over(out, metal(hex(0x3A3633), 0.6), fill(box(e - vec2f(5.8, -9.9), vec2f(2.9, 0.4), 0.3)));
    let boiler = box(e - vec2f(-3.2, -5.4), vec2f(7.0, 2.15), 0.5);
    let round_ = exp(-pow((e.y + 6.5) * 1.0, 2.0));
    out = over(out, metal(green, 0.22 + 0.85 * round_), fill(boiler));
    let box_ = box(e - vec2f(-9.6, -5.4), vec2f(1.6, 2.25), 0.4);
    out = over(out, metal(hex(0x2A2A2C), 0.25 + 0.8 * round_), fill(box_));
    for (var k = 0; k < 3; k++) {
        var band = metal(hex(0xF0C060), 0.4 + 0.7 * round_);
        band.foil = 1.0;
        out = over(out, band, line(e.x + 7.6 - 3.8 * f32(k), 0.34) * fill(boiler));
    }
    let up = e - vec2f(-9.6, -9.0);
    out = over(out, metal(hex(0x2A2A2C), 0.5 - 0.35 * up.x), fill(max(abs(up.x) - 0.75 - 0.28 * smoothstep(-0.5, -1.6, up.y), abs(up.y) - 1.8)));
    let dome = max(length((e - vec2f(-2.0, -7.4)) * vec2f(1.0, 0.75)) - 1.35, e.y + 7.4);
    var gold = metal(hex(0xF2C262), 0.8 - 0.4 * (e.x + 2.0));
    gold.foil = 1.0;
    out = over(out, gold, fill(dome));
    out = over(out, ink(hex(0x1A1613)), fill(box(e - vec2f(-1.5, -2.9), vec2f(10.0, 0.45), 0.1)));
    out = over(out, metal(hex(0xB52A1E), 0.6), fill(box(e - vec2f(-11.4, -2.6), vec2f(0.4, 1.1), 0.1)));
    for (var k = 0; k < 3; k++) {
        out = wheel(out, e - vec2f(-4.0 + 3.9 * f32(k), -1.75), 1.75);
    }
    out = over(out, metal(hex(0xC9CED0), 0.7), line(segment(e, vec2f(-4.0, -1.2), vec2f(3.8, -1.2)), 0.45));
    out = wheel(out, e - vec2f(-8.6, -1.0), 1.0);
    out = wheel(out, e - vec2f(10.4, -1.05), 1.05);
    out = wheel(out, e - vec2f(13.8, -1.05), 1.05);
    return out;
}

fn viaduct(under: Ink, p: vec2f, ground: f32) -> Ink {
    var out = under;
    let q = p - vec2f(0.0, DECK);
    let x = (fract(p.x / PITCH) - 0.5) * PITCH;
    let radius = 6.3;
    let spring = 11.2;
    let opening = select(abs(x) - radius + 0.03 * (q.y - spring), length(vec2f(x, q.y - spring)) - radius, q.y < spring);
    let wall = max(max(-q.y, q.y - ground + DECK), -opening);
    // The inside of the arches: light comes from the left.
    let inner = select(abs(x + 1.5) - radius + 0.03 * (q.y - spring), length(vec2f(x + 1.5, q.y - spring)) - radius, q.y < spring);
    var vault = ink(stone(p * 1.1 + 40.0, 1.5) * mix(0.30, 0.62, smoothstep(0.0, 5.0, q.y - spring + 4.0)));
    vault.height = 0.25;
    out = over(out, vault, fill(max(max(opening, -inner), q.y - ground + DECK)));
    var face = ink(stone(p, 1.45));
    face.color *= mix(1.12, 0.62, smoothstep(0.0, 36.0, q.y));
    face.color *= mix(0.72, 1.0, smoothstep(0.0, 2.0, q.y - 1.3));
    let moss = smoothstep(0.55, 0.75, fbm(p * 0.22 + 3.0, 4) + 0.012 * (q.y - 14.0));
    face.color = mix(face.color, hex(0x5A6B2C) * (0.6 + 0.6 * noise(p * 2.0)), 0.6 * moss);
    face.height = 0.6;
    face.rough = 0.85;
    out = over(out, face, fill(wall));
    // Rings of the arches.
    if q.y < spring + 0.6 {
        let ring = abs(opening - 0.85) - 0.85;
        let a = atan2(x, spring - q.y) / (PI / 19.0);
        let joint = (0.5 - abs(a - round(a))) * (PI / 19.0) * (radius + 0.8);
        var block = ink(mix(hex(0xC9AC82), hex(0xF6E2BA), hash21(vec2f(round(a), floor(p.x / PITCH)))));
        block.color *= mix(0.55, 1.0, smoothstep(0.02, 0.16, joint)) * (0.75 + 0.4 * noise(p * 2.0));
        block.height = 0.78;
        out = over(out, block, fill(ring) * step(q.y, spring));
    }
    // Parapet and cornice.
    let cope = box(q - vec2f(0.0, 0.0), vec2f(80.0, 1.0), 0.0);
    var top = ink(stone(p * vec2f(0.8, 1.0) + 9.0, 1.9) * 1.25);
    top.height = 0.9;
    out = over(out, top, fill(cope));
    out.color *= mix(0.6, 1.0, smoothstep(0.0, 0.5, abs(q.y - 1.25)));
    return out;
}

// Round puffs that a chimney at `p` = 0 leaves behind, lit from the left.
fn smoke(under: Ink, p: vec2f) -> Ink {
    var out = under;
    let wild = vec2f(fbm(p * 0.30, 4), fbm(p * 0.30 + 20.0, 4)) - 0.5;
    let fine = fbm(p * 0.9, 3) - 0.5;
    for (var k = 26; k >= 0; k--) {
        let f = f32(k);
        let h = hash22(vec2f(f, 4.0)) - 0.5;
        let radius = 1.0 + 0.24 * f;
        let at = vec2f(0.3 + 2.1 * f + 0.03 * f * f, -1.0 - 8.5 * (1.0 - exp(-0.13 * f))) + h * radius * vec2f(0.6, 1.0);
        let q = (p + wild * radius * 1.5 - at) / radius;
        let d = length(q * vec2f(0.85, 1.0));
        if d < 1.0 {
            let ball = sqrt(1.0 - d * d);
            let lit = saturate(0.42 + 0.60 * dot(q, vec2f(-0.5, -0.85)) + 0.25 * ball + 0.7 * fine);
            var puff = ink(mix(hex(0xA89AA4), hex(0xFFFCF2), lit));
            puff.height = 0.15 + 0.2 * ball;
            puff.rough = 0.9;
            out = over(out, puff, smoothstep(0.0, 0.62, ball) * smoothstep(30.0, 9.0, f) * 0.9);
        }
    }
    return out;
}

// Everything above the water.
fn view(p: vec2f) -> Ink {
    // Afternoon sky with light clouds.
    let down = smoothstep(-62.0, -2.0, p.y);
    var out = ink(mix(hex(0x3E86B8), hex(0xF7E3BC), pow(down, 1.35)));
    let sun = distance(p, vec2f(-62.0, -52.0));
    out.color += hex(0xFFE2A0) * 0.45 * exp(-sun * 0.035);
    let q = vec2f(p.x * 0.028, p.y * 0.062) + 4.0;
    let soft = 0.5 * vec2f(fbm(q * 2.0, 4), fbm(q * 2.0 + 9.0, 4));
    let cloud = fbm(q + soft, 6);
    let lit = saturate(0.5 + 5.0 * (cloud - fbm(q + soft + vec2f(-0.05, -0.07), 6)));
    out.color = mix(out.color, mix(hex(0xC9B9BC), hex(0xFFFAEC), lit), smoothstep(0.46, 0.68, cloud) * 0.9);
    out.height = 0.05;
    out.glow = out.color * 0.03;

    // Hills behind.
    let haze = hex(0xE8C9A4);
    let blue = 6.0 * sin(p.x * 0.045 + 1.0) + 7.0 * fbm(vec2f(p.x * 0.05, 2.0), 5);
    let far = p.y + 4.0 + blue;
    var ridge = ink(mix(hex(0x7E8FA6), haze, smoothstep(0.0, 14.0, far)));
    ridge.height = 0.1;
    out = over(out, ridge, fill(-far));
    let second = -3.0 + 0.0055 * (p.x - 8.0) * (p.x - 8.0) * -1.0 + 5.0 * fbm(vec2f(p.x * 0.07 + 5.0, 1.0), 4);
    let crown = 0.8 * noise(vec2f(p.x * 0.9, 2.0));
    out = over(out, hill(p, second, 3.0, 5.0, 0.85, haze, 0.42), fill(second - crown - p.y));
    let third = 9.0 - 0.0065 * (p.x + 12.0) * (p.x + 12.0) + 5.0 * fbm(vec2f(p.x * 0.08 + 1.0, 7.0), 4);
    out = over(out, hill(p, third, 4.0, 17.0, 0.9, haze, 0.18), fill(third - 1.4 * noise(vec2f(p.x * 0.6, 6.0)) - p.y));

    out = viaduct(out, p, SHORE + 2.0);
    out = smoke(out, p - vec2f(-33.6, DECK - 11.4));
    return train(out, p - vec2f(0.0, DECK - 0.9));
}

fn paint(p: vec2f) -> Ink {
    var out: Ink;
    let deep = p.y - SHORE;
    if deep < 0.0 {
        out = view(p);
    } else {
        // Still water with a mirror image, broken by long ripples.
        let near = deep / 30.0;
        let wave = fbm(vec2f(p.x * 0.07, p.y * (1.6 - 0.8 * near)), 4) - 0.5;
        let small = fbm(vec2f(p.x * 0.3 + 5.0, p.y * (3.6 - 2.0 * near)), 3) - 0.5;
        let at = vec2f(p.x + (3.0 * wave + 1.6 * small) * (0.3 + near), SHORE - deep * 0.84 + 5.0 * wave * near);
        out = view(at);
        let tint = mix(hex(0x3C6E78), hex(0x123A48), smoothstep(0.0, 1.0, near));
        out.color = mix(out.color * 0.82, tint, 0.25 + 0.45 * near + 0.5 * small);
        let light = smoothstep(0.16, 0.30, small + 0.35 * wave);
        out.color += hex(0xFFE3AE) * 0.16 * light * (1.0 - 0.5 * near);
        out.glow *= 0.3;
        out.height = 0.12 + 0.12 * small;
        out.rough = 0.12;
        out.foil = 0.0;
        out.color *= mix(0.55, 1.0, smoothstep(0.0, 1.2, deep));
    }

    // Trees in front, on both banks.
    let a = max(p.x + 57.0, 0.0);
    let b = max(57.0 - p.x, 0.0);
    let left = 15.0 + 0.043 * a * a + 5.0 * (fbm(vec2f(p.x * 0.12, 9.0), 3) - 0.5);
    let right = 13.0 + 0.036 * b * b + 5.0 * (fbm(vec2f(p.x * 0.12, 3.0), 3) - 0.5);
    let bank = min(left, right);
    let front = bank - 2.4 * noise(vec2f(p.x * 0.35, 2.0)) - 1.2 * noise(vec2f(p.x * 1.4, 5.0)) - p.y;
    out.color *= mix(0.55, 1.0, smoothstep(0.0, 3.0, front));
    var near = hill(p, bank, 5.2, 29.0, 0.86, hex(0xE8C9A4), 0.0);
    near.color *= mix(1.05, 0.5, smoothstep(8.0, 44.0, p.y));
    out = over(out, near, fill(front));

    // Quiet places under the lettering.
    let name = box(p - vec2f(-13.0, 45.5), vec2f(32.0, 7.0), 7.0);
    out.color = mix(out.color, hex(0x0D2A34), 0.80 * (1.0 - smoothstep(-4.5, 5.0, name)));
    out.height = mix(out.height, 0.12, 1.0 - smoothstep(-4.0, 4.0, name));
    let knobs = array(vec2f(-36.0, 6.5), vec2f(0.0, 6.5), vec2f(36.0, 9.5));
    for (var i = 0; i < 3; i++) {
        let k = p - vec2f(knobs[i].x, -38.5);
        let r = length(k);
        let label = box(k - vec2f(0.0, 13.3), vec2f(knobs[i].y, 2.5), 2.5);
        let disc = min(r - 11.9, label);
        out.color *= mix(0.62, 1.0, smoothstep(0.0, 3.5, min(length(k - vec2f(0.8, 1.6)) - 11.9, label)));
        var plate = ink(hex(0x5A2716));
        plate.height = 0.45;
        out = over(out, plate, fill(disc));
        var gold = ink(hex(0xF7D48A));
        gold.foil = 1.0;
        gold.rough = 0.25;
        gold.height = 0.8;
        out = over(out, gold, line(disc + 0.1, 0.55));
        let a = atan2(k.x, -k.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * r;
        out = over(out, gold, fill(max(off - 0.2, abs(r - 10.2) - 0.65)) * step(abs(round(a)), 5.1));
    }
    return out;
}
