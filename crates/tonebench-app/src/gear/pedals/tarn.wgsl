// A lake among mountains at first light, so still that it holds them twice. Rings
// spread over it from the knob.

const SHORE: f32 = -10.0;
const DROP: vec2f = vec2f(0.0, 10.5);

// A peak: steep at its tip and easing out towards its foot.
fn peak(x: f32, at: f32, tall: f32, wide: f32) -> f32 {
    let a = abs(x - at);
    return tall * exp(-a / wide) - 0.10 * a;
}

// The skyline of a range, as a height above the shore.
fn range(x: f32, i: f32) -> f32 {
    let jag = 7.5 * (ridged(vec2f(x * 0.075 + 5.1 * i, 4.0 * i + 1.0), 6) - 0.45);
    if i < 0.5 {
        let massif = max(max(peak(x, 7.0, 43.0, 21.0), peak(x, -20.0, 29.0, 17.0)), max(peak(x, 30.0, 31.0, 15.0), peak(x, -47.0, 26.0, 16.0)));
        return massif + 0.8 * jag;
    }
    let slope = 0.8 + 0.022 * abs(x) * i;
    return (11.0 + 9.0 * (fbm(vec2f(x * 0.035 + 4.0 * i, 1.0), 2) - 0.5)) * slope / i + jag * 0.6 + 1.5;
}

// Relief of a mountain face: ribs that run down and outwards.
fn face(p: vec2f, i: f32) -> f32 {
    let q = p + 2.5 * vec2f(noise(p * 0.13 + i), noise(p * 0.13 + 9.0 + i));
    return ridged(vec2f(q.x * 0.085, q.y * 0.045) + 6.0 * i, 6);
}

fn fir(p: vec2f, tall: f32) -> f32 {
    let up = -p.y / tall;
    let tier = fract(up * 9.0);
    let bough = 0.17 * tall * (1.0 - up) * (0.55 + 0.55 * (1.0 - tier));
    return max(min(abs(p.x) - bough, max(abs(p.x) - 0.25, up - 0.2)), max(-up, up - 1.0) * tall);
}

// All that stands above the water. `y` is up from the shore.
fn world(x: f32, y: f32) -> vec4f {
    let p = vec2f(x, -y);
    let sun = vec2f(-26.0, -20.0);
    let r = distance(p, sun);
    var c = mix(hex(0xF9D7A8), hex(0x8FC3C8), smoothstep(4.0, 40.0, y));
    c = mix(c, hex(0x2F6E8E), smoothstep(26.0, 60.0, y));
    c += hex(0xFFD09A) * 0.45 * exp(-r * 0.05);
    let w = vec2f(x * 0.018 + y * 0.006, y * 0.13);
    let wisp = fbm(w + 0.6 * fbm(w * 2.0 + 4.0, 4), 6);
    c = mix(c, hex(0xFFE9D6), 0.65 * smoothstep(0.50, 0.75, wisp));
    var light = 0.05;

    for (var k = 0; k < 3; k++) {
        let i = f32(k);
        let crest = range(x, i);
        let into = crest - y;
        if into < -0.3 {
            continue;
        }
        let here = face(p, i);
        let lit = saturate(0.40 + 6.5 * (here - face(p + vec2f(-0.7, -0.35), i)));
        // Snow lies high up and in the hollows.
        let line_ = 13.0 + 7.0 * i + 6.0 * (fbm(p * 0.12, 4) - 0.5);
        let snow = smoothstep(line_, line_ + 4.0, y) * smoothstep(0.66, 0.50, here - 0.010 * (y - line_));
        var rock = mix(hex(0x1E3A4A), hex(0xB98D74), lit) * (0.75 + 0.4 * noise(p * 1.6));
        rock = mix(rock, mix(hex(0x2C4A44), hex(0x8E9358), lit), smoothstep(12.0, 3.0, y + 5.0 * (here - 0.5)) * 0.8);
        let ice = mix(hex(0x5C88AC), hex(0xFFE9D4), lit);
        var hill = mix(rock, ice, snow);
        hill += hex(0xFFC08A) * 0.30 * exp(-max(into, 0.0) * 1.2) * smoothstep(34.0, -20.0, x);
        let air = mix(0.30, 0.05, i / 2.0);
        hill = mix(hill, hex(0xB7CFC9), air * mix(1.0, 0.6, smoothstep(0.0, 30.0, y)));
        // Morning mist in the valleys.
        let fog = smoothstep(9.0, 0.0, y - 3.0 * i + 5.0 * (fbm(vec2f(x * 0.06 + i, y * 0.2), 4) - 0.5));
        hill = mix(hill, hex(0xF2E3CF), fog * (0.70 - 0.24 * i));
        c = mix(c, hill, fill(-into));
    }
    // Firs along the far shore, in two rows.
    for (var row = 0; row < 2; row++) {
        let f = f32(row);
        let pitch = 1.7 + 0.5 * f;
        for (var n = -2; n <= 2; n++) {
            let cell = floor(x / pitch) + f32(n);
            let h = hash22(vec2f(cell, 7.0 + f));
            let gap = noise(vec2f(cell * 0.21, 3.0 + 5.0 * f));
            let tall = (3.0 + 4.0 * h.y) * smoothstep(0.30, 0.65, gap + 0.008 * abs(x)) * (1.0 + 0.012 * abs(x));
            if tall > 0.6 {
                let d = fir(vec2f(x - (cell + 0.2 + 0.6 * h.x) * pitch, -y + 0.6), tall);
                let tone = mix(hex(0x3E6A62), hex(0x123A3A), f) * (0.8 + 0.5 * h.x) + hex(0xE8A870) * 0.12 * step(0.55, h.y);
                c = mix(c, tone, fill(d));
            }
        }
    }
    return vec4f(min(c, vec3f(1.0)), light);
}

fn paint(p: vec2f) -> Ink {
    var out: Ink;
    let depth = p.y - SHORE;
    let v = (p - DROP) * vec2f(1.0, 1.0);
    let r = length(v);
    if depth < 0.0 {
        out = ink(world(p.x, -depth).xyz);
        out.height = 0.15;
        out.rough = 0.5;
    } else {
        // Rings bend the mirror; a breath of wind blurs it towards us.
        let phase = r * 1.30 - 1.0;
        let fade = smoothstep(12.0, 17.0, r) * exp(-max(r - 17.0, 0.0) * 0.045);
        let wave = cos(phase) * fade;
        let breeze = fbm(vec2f(p.x * 0.07, 14.0 * log(depth + 4.0) * 0.55), 5) - 0.5;
        let bend = vec2f(v.x, v.y) / max(r, 1.0) * wave * 1.5 + vec2f(breeze * 1.8, breeze * 1.4) * smoothstep(0.0, 14.0, depth);
        let q = vec2f(p.x + bend.x, depth * 0.93 + bend.y);
        var c = world(q.x, max(q.y, 0.05)).xyz;
        // Water takes the blue away less than the rest, and more the steeper we look.
        let steep = smoothstep(0.0, 52.0, depth);
        c = mix(c * hex(0xD5EEF0), hex(0x0C3B46), 0.10 + 0.62 * steep);
        let slope = -sin(phase) * fade;
        c *= 1.0 + 0.20 * slope * (v.y + v.x * -0.6) / max(r, 1.0);
        c += hex(0xFFEBD0) * 0.22 * smoothstep(0.55, 1.0, slope * dot(v / max(r, 1.0), normalize(vec2f(-0.6, -0.8)))) * fade;
        out = ink(max(c, vec3f(0.0)));
        out.glow = hex(0x8FE8E0) * 0.16 * fade * smoothstep(0.3, 1.0, wave);
        out.height = 0.30 + 0.40 * wave;
        out.rough = 0.16;
        // The waterline.
        out.color = mix(out.color, hex(0xF6EBDA), line(depth - 0.35 - 0.2 * breeze, 0.24) * 0.40);
    }

    // Stones in the shallows at our feet.
    let bank = 49.5 + 4.0 * sin(p.x * 0.09 + 1.0) - 0.0022 * p.x * p.x;
    let wet = smoothstep(bank - 13.0, bank + 4.0, p.y);
    let g = p * vec2f(0.17, 0.24) + 3.0;
    let near = cells(g);
    let border = near.y - near.x;
    let dome = 1.0 - smoothstep(0.15, 0.75, near.x);
    let grain = fbm(p * 0.9, 4);
    let tint = hash21(floor(p * vec2f(0.05, 0.08)) + 2.0);
    var pebble = mix(hex(0x1E4850), hex(0x6E8C88), dome) * (0.55 + 0.7 * grain) * (0.8 + 0.4 * tint);
    pebble *= mix(0.30, 1.0, smoothstep(0.0, 0.22, border));
    out.color = mix(out.color, pebble * 0.62, wet * 0.75);
    out.height = mix(out.height, 0.3 + 0.35 * dome, wet * 0.6);

    // Quiet under the lettering.
    let name = box(p - vec2f(-12.5, 45.0), vec2f(29.5, 6.0), 6.0);
    out.color = mix(out.color, hex(0x0B2F38), 0.86 * smoothstep(4.5, -2.0, name));

    // Two tall firs in front frame the view.
    for (var k = 0; k < 5; k++) {
        let i = f32(k);
        let x = array(-43.5, -36.0, 44.0, 37.5, -47.5)[k];
        let foot = array(20.0, 12.5, 22.0, 11.0, 30.0)[k];
        let tall = array(56.0, 33.0, 62.0, 28.0, 40.0)[k];
        let q = p - vec2f(x, foot);
        let up = clamp(-q.y / tall, 0.0, 1.0);
        // Drooping boughs with ragged needles.
        let count = 15.0;
        let drop = (1.0 - up) * tall * 0.17;
        let a = abs(q.x);
        let tier = fract(up * count + 0.055 * a * count / max(tall * 0.17, 1.0) + 0.23 * sign(q.x));
        let needles = 0.7 * (noise(vec2f(q.x * 2.6, q.y * 2.6) + 7.0 * i) - 0.5);
        let bough = drop * (0.42 + 0.58 * (1.0 - tier)) + needles;
        let d = max(min(a - bough, max(a - 0.55 * (1.2 - up), up - 0.9)), max(q.y, -q.y - tall));
        var tree = ink(mix(hex(0x0A2A2C), hex(0x2F5E50), smoothstep(0.55, 0.0, tier) * (0.4 + 0.8 * noise(q * 1.7))));
        tree.color += hex(0xFFC08A) * 0.22 * smoothstep(0.35, 0.0, tier) * smoothstep(0.0, -drop - 0.2, q.x);
        tree.color *= 0.55 + 0.6 * noise(q * vec2f(3.0, 1.2));
        tree.height = 0.6 + 0.35 * (1.0 - tier);
        tree.rough = 0.8;
        out = over(out, tree, fill(d) * smoothstep(0.5, -4.0, q.y));
    }

    // The knob's float: a ring of steel, and its label.
    let k = r - 14.8;
    let label = box(v - vec2f(0.0, 16.3), vec2f(10.6, 2.7), 2.7);
    let shape = min(k, label);
    out.color *= 1.0 - 0.55 * smoothstep(3.0, 0.0, min(length(v - vec2f(0.7, 1.2)) - 14.8, label));
    var plate = ink(hex(0x0D343E));
    plate.height = 0.5;
    out = over(out, plate, fill(shape));
    var steel = ink(hex(0xDCE8E6));
    steel.foil = 1.0;
    steel.rough = 0.2;
    steel.height = 0.95;
    out = over(out, steel, line(shape, 0.6));
    let turn = atan2(v.x, -v.y) / (PI / 6.0);
    let tick = max(abs(turn - round(turn)) * (PI / 6.0) * r - 0.22, abs(r - 13.2) - 0.75);
    return over(out, steel, fill(tick) * step(abs(round(turn)), 5.1));
}
