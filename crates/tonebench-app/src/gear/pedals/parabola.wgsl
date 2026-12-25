// A radio telescope in the desert listens to the last light and the first stars.
// Its sisters stand along the track to the horizon, each one smaller.

const GROUND: f32 = 19.0;

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.25;
    out.height = 0.85;
    return out;
}

// A dish that looks up to the right. `s` is its radius.
fn dish(under: Ink, at: vec2f, s: f32, haze: f32, fine: bool) -> Ink {
    var out = under;
    let p = at / s;
    let dusk = hex(0x6B4A70);
    // Texel-sharp edges in the dish's own units.
    let px = s;

    // The building it turns on, and a lattice up to the axle.
    let axle = vec2f(-0.10, 0.62);
    let foot = 1.36;
    let t = clamp((p.y - axle.y) / (foot - axle.y), 0.0, 1.0);
    let half = mix(0.13, 0.36, t);
    let x = p.x - axle.x;
    let legs = abs(abs(x) - half) - 0.022;
    let bays = fract(t * 4.0);
    let cross = abs(abs(x) - half * abs(bays * 2.0 - 1.0)) - 0.012;
    let deck = min(bays, 1.0 - bays) * (foot - axle.y) / 4.0 - 0.012;
    let inside = max(abs(x) - half, max(axle.y - p.y, p.y - foot));
    let frame = max(min(legs, min(cross, deck)), inside - 0.022);
    let bright = mix(0.45, 1.0, smoothstep(0.3, -0.4, x));
    var steel = ink(mix(hex(0xE9C7A6) * bright, dusk, haze));
    steel.height = 0.7;
    out = over(out, steel, fill(frame * px));
    let hut = box(p - vec2f(axle.x, 1.31), vec2f(0.46, 0.10), 0.01);
    var wall = ink(mix(mix(hex(0xF0CDA6), hex(0x5B4766), smoothstep(-0.35, 0.4, x)), dusk, haze));
    wall.height = 0.7;
    out = over(out, wall, fill(hut * px));
    if fine {
        let pane = max(abs(fract(x * 7.0) - 0.5) / 7.0 - 0.032, abs(p.y - 1.30) - 0.028);
        var lamp = ink(hex(0xFFD08A));
        lamp.glow = hex(0xFFB765) * 0.8;
        out = over(out, lamp, fill(max(pane, abs(x) - 0.36) * px));
    }

    // Counterweight and ribs behind the bowl.
    let q = rot(-0.62) * p;
    // In here the bowl's opening is an ellipse, and up is where it looks.
    let flat_ = 0.60;
    let rim = vec2f(q.x, q.y / flat_);
    let r = length(rim);
    let deep = q.y - 0.58 * (1.0 - q.x * q.x);
    let shell = max(deep, max(-q.y, abs(q.x) - 1.0));
    let rib = abs(fract(q.x * 5.0 / sqrt(max(1.0 - 0.6 * q.y * q.y, 0.1))) - 0.5);
    var back = ink(mix(mix(hex(0xB98C7C), hex(0x3A2F55), smoothstep(-0.7, 0.7, q.x)) * (0.65 + 0.6 * rib), dusk, haze));
    back.height = 0.5;
    out = over(out, back, fill(shell * px));

    // The bowl from inside: panels, bright on the side that faces the sunset.
    let sag = 1.0 - r * r;
    let into = vec2f(rim.x, rim.y - 0.30 * sag);
    let polar = length(into);
    let a = atan2(into.y, into.x);
    let facing = clamp(0.52 + 0.50 * into.x + 0.34 * into.y, 0.0, 1.0);
    var white = mix(hex(0x5D5480), hex(0xFFE9D0), facing);
    white = mix(white, hex(0xFFA66B), 0.45 * smoothstep(0.55, 1.0, facing) * polar);
    var panel = ink(white);
    panel.height = 0.35 + 0.45 * polar;
    panel.rough = 0.3;
    if fine {
        // Rows of panels, twice as many further out.
        let row = polar * 7.0;
        let ring = floor(row);
        let count = select(16.0, 32.0, ring > 2.5);
        let around = a / TAU * count;
        let seam = min(abs(row - round(row)) / 7.0, abs(around - round(around)) * TAU / count * polar);
        let tone = hash21(vec2f(ring, floor(around) + 60.0));
        panel.color *= 0.90 + 0.14 * tone;
        panel.color *= mix(0.66, 1.0, smoothstep(0.004, 0.016, seam));
    }
    panel.color = mix(panel.color, dusk, haze);
    let mouth = (r - 1.0) * flat_;
    out = over(out, panel, fill(mouth * px));
    out = over(out, foil(mix(hex(0xFFE7C4), dusk, haze)), line(mouth * px, max(0.05 * px * 0.5, 0.22)));

    // Four legs hold the receiver above the middle.
    let focus = vec2f(0.0, -0.86);
    for (var i = 0; i < 4; i++) {
        let w = 0.55 + TAU * f32(i) / 4.0;
        let from_ = vec2f(cos(w), sin(w) * flat_) * 0.86;
        let leg = segment(q, from_, focus) - 0.011;
        out = over(out, foil(mix(hex(0xFFF0DA), dusk, haze)), fill(leg * px));
    }
    let can = box(q - focus, vec2f(0.075, 0.10), 0.03);
    out = over(out, foil(mix(hex(0xF7B27C), dusk, haze)), fill(can * px));
    let horn = max(abs(q.x) - 0.05 - 0.3 * (q.y - focus.y - 0.10), abs(q.y - focus.y - 0.13) - 0.035);
    out = over(out, ink(mix(hex(0x4B3A5E), dusk, haze)), fill(horn * px));
    if fine {
        // A warning light on top.
        let l = length(q - focus + vec2f(0.0, 0.14));
        var red = ink(hex(0xFF5A3C));
        red.glow = hex(0xFF4A2A);
        out = over(out, red, fill((l - 0.022) * px));
        out.glow += hex(0xFF4A2A) * 0.5 * exp(-l * 22.0);
        out.color += hex(0xFF4A2A) * 0.35 * exp(-l * 22.0);
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    let low = smoothstep(-62.0, GROUND, p.y);
    var out = ink(mix(hex(0x0B0E2C), hex(0x33305F), smoothstep(0.0, 0.5, low)));
    out.color = mix(out.color, hex(0x9A4E70), smoothstep(0.42, 0.78, low));
    out.color = mix(out.color, hex(0xF58A55), smoothstep(0.70, 0.95, low));
    out.color = mix(out.color, hex(0xFFCB84), smoothstep(0.90, 1.0, low));
    out.height = 0.3;
    // The Milky Way rises behind the dish.
    let q = rot(0.95) * (p - vec2f(-8.0, -40.0));
    let wide = q.y + 7.0 * (fbm(vec2f(q.x * 0.04, 2.0), 3) - 0.5);
    let band = exp(-wide * wide / 190.0) * (1.0 - smoothstep(0.35, 0.75, low));
    let clouds = fbm(q * vec2f(0.05, 0.075) + 5.0, 6);
    let dust = smoothstep(0.45, 0.62, fbm(q * vec2f(0.045, 0.11) + 11.0, 6)) * exp(-wide * wide / 60.0);
    out.color += (mix(hex(0x6F78C8), hex(0xF0C6B8), exp(-wide * wide / 40.0)) * band * clouds * 0.62) * (1.0 - 0.75 * dust);
    for (var i = 0; i < 2; i++) {
        let scale = select(0.75, 0.33, i == 1);
        let s = floor(p * scale);
        let star = distance(p * scale, s + 0.15 + 0.7 * hash22(s + 3.0 * f32(i))) / scale;
        let chance = mix(0.72, 0.35, band) + select(0.0, 0.18, i == 1);
        let there = step(chance, hash21(s + 7.0)) * (1.0 - smoothstep(0.45, 0.8, low));
        let size = select(0.14, 0.34, i == 1);
        var speck = foil(mix(hex(0xCFE0FF), hex(0xFFE9CF), hash21(s + 1.0)));
        speck.height = 0.35;
        out = over(out, speck, fill(star - size) * there);
    }
    // Thin clouds over the horizon.
    let wisp = fbm(vec2f(p.x * 0.022 + 1.0, p.y * 0.21), 5);
    out.color = mix(out.color, hex(0xFFB27E), 0.55 * smoothstep(0.54, 0.72, wisp) * smoothstep(0.55, 0.85, low));

    // Table mountains far away.
    let mesa = GROUND - 1.0 - 6.5 * smoothstep(0.52, 0.60, noise(vec2f(p.x * 0.055 + 2.0, 3.0))) - 1.6 * noise(vec2f(p.x * 0.35, 8.0));
    let layers = 0.85 + 0.25 * noise(vec2f(p.x * 0.05, p.y * 1.7));
    out = over(out, ink(mix(hex(0x5A3556), hex(0xB35F5B), smoothstep(-8.0, 0.0, p.y - GROUND)) * layers), fill(mesa - p.y));

    // The plain.
    let down = p.y - GROUND;
    let depth = 1.0 / (max(down, 0.0) + 1.6);
    let grain = fbm(vec2f(p.x * depth * 2.2, 40.0 * depth), 5);
    var sand = ink(mix(hex(0xC9714C), hex(0x2A1C3E), smoothstep(0.0, 13.0, down)) * (0.65 + 0.7 * grain));
    sand.rough = 0.8;
    sand.height = 0.35;
    out = over(out, sand, fill(-down));
    // Two rails run to the horizon, on which the dishes can be moved.
    let vanish = vec2f(70.0, GROUND);
    let lane = (p.x - vanish.x) / max(down, 0.05);
    let sleeper = abs(fract(26.0 * depth * 2.0) - 0.5);
    let bed = smoothstep(0.9, 0.7, abs(lane + 6.2));
    out.color = mix(out.color, out.color * (0.55 + 0.7 * step(0.25, sleeper)), bed * step(0.0, down) * smoothstep(18.0, 6.0, down));
    let track = min(abs(lane + 6.8), abs(lane + 5.6)) * down;
    out = over(out, foil(hex(0xFFC493)), fill(track - 0.10 - 0.012 * down) * step(0.2, down) * smoothstep(20.0, 8.0, down));

    // The others, from far to near, with their shadows.
    let feet = array(vec3f(62.0, 20.3, 3.0), vec3f(50.0, 21.2, 4.2), vec3f(33.5, 22.4, 5.8), vec3f(10.0, 24.0, 8.0), vec3f(-37.0, 27.6, 27.0));
    for (var i = 0; i < 5; i++) {
        let k = feet[i];
        let shade = length((p - vec2f(k.x + 0.45 * k.z, k.y + 0.02 * k.z)) * vec2f(1.0, 7.0)) / k.z;
        out.color *= mix(0.45, 1.0, smoothstep(0.55, 1.15, shade));
        out = dish(out, p - vec2f(k.x, k.y - 1.40 * k.z), k.z, 0.45 * (1.0 - f32(i) / 4.0), i == 4);
    }

    // Night falls over the ground in front.
    let calm = smoothstep(26.0, 36.0, p.y);
    out.color = mix(out.color, hex(0x17132E) * (0.85 + 0.3 * grain), calm * 0.94);
    out.foil *= 1.0 - calm;
    out.glow *= 1.0 - calm;

    let knobs = array(
        vec4f(10.5, -37.5, 9.5, 7.2), vec4f(37.8, -37.5, 9.5, 14.4), vec4f(63.5, -37.5, 6.4, 8.6),
        vec4f(6.0, -8.0, 6.4, 11.4), vec4f(25.4, -8.0, 6.4, 6.8), vec4f(44.7, -8.0, 6.4, 9.3), vec4f(63.5, -8.0, 6.4, 6.8),
    );
    for (var i = 0; i < 7; i++) {
        let k = knobs[i];
        let v = p - k.xy;
        let len = length(v);
        let label = box(v - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.4), 0.8);
        let plate = min(len - k.z - 2.3, label);
        out.color *= mix(0.45, 1.0, smoothstep(0.0, 2.8, plate));
        var night = ink(hex(0x191636));
        night.height = 0.65;
        out = over(out, night, fill(plate));
        out = over(out, foil(hex(0xF2A06A)), line(plate, 0.42));
        let a = atan2(v.x, -v.y);
        if i == 0 {
            // Seven places.
            let n = (a + 0.75 * PI) / (PI / 4.0);
            let off = distance(v, (len + 0.001) * vec2f(sin(round(n) * PI / 4.0 - 0.75 * PI), -cos(round(n) * PI / 4.0 - 0.75 * PI)));
            out = over(out, foil(hex(0xFFE2BE)), fill(max(off - 0.45, abs(len - k.z - 1.2) - 0.45)) * step(-0.1, round(n)) * step(round(n), 6.1));
        } else {
            let n = a / (PI / 6.0);
            let off = abs(n - round(n)) * (PI / 6.0) * len;
            out = over(out, foil(hex(0xFFE2BE)), fill(max(off - 0.17, abs(len - k.z - 1.2) - 0.5)) * step(abs(round(n)), 5.1));
        }
    }
    return out;
}
