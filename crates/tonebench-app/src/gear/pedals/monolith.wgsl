// Six-sided columns of basalt in rows, the farthest first, rising from a calm
// sea. One beam of light falls through the mist onto the big knob.

const SEA: f32 = 30.0;
const TARGET: vec2f = vec2f(-17.0, -5.5);

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.24;
    out.height = 0.9;
    return out;
}

// Distance to a hexagon that stands on a corner.
fn hexagon(p: vec2f, radius: f32) -> f32 {
    let q = abs(p);
    return max(q.x, q.x * 0.5 + q.y * 0.8660254) - radius;
}

// How strongly the beam lights a place: from the top right down to the knob.
fn beam(p: vec2f) -> f32 {
    let from_point = vec2f(24.0, -86.0);
    let way = normalize(TARGET - from_point);
    let w = p - from_point;
    let along = dot(w, way);
    let across = abs(w.x * way.y - w.y * way.x);
    let half = 3.0 + 0.15 * along;
    return smoothstep(half, half * 0.7, across) * smoothstep(170.0, 90.0, along);
}

// Height of the top of a column, as y.
fn top_of(x: f32, row: f32, seed: f32) -> f32 {
    // Two towers with a gap between them that the light comes through.
    let left = 82.0 * exp(-pow(abs(x + 47.0) / 25.0, 2.6));
    let right = 58.0 * exp(-pow(abs(x - 47.0) / 26.0, 2.6));
    let middle = 17.0 * exp(-pow((x - 4.0) / 16.0, 2.0));
    let tall = max(max(left, right), middle) * (1.0 - 0.115 * row);
    return SEA - 5.0 + 2.2 * row - tall - (4.0 + 0.13 * tall) * seed;
}

fn paint(p: vec2f) -> Ink {
    let light = beam(p);
    let haze = fbm(p * vec2f(0.022, 0.055) + 4.0, 5);
    // Sky: heavy cloud, open where the beam comes from.
    let high = smoothstep(20.0, -62.0, p.y);
    let q = p * vec2f(0.02, 0.045);
    let cloud = fbm(q + 1.3 * vec2f(fbm(q + 3.0, 4), fbm(q + 8.0, 4)), 6);
    var out = ink(mix(hex(0x8FA3A8), hex(0x22333F), high) * (0.25 + 1.2 * cloud));
    let gap = exp(-distance(p * vec2f(0.8, 1.2), vec2f(16.0, -76.0)) / 13.0);
    out.color += hex(0xFFE9BE) * gap * 0.7;
    out.glow = hex(0xFFDFA6) * gap * 0.35;
    out.height = 0.3;

    // The columns.
    for (var row = 0; row < 7; row++) {
        let n = f32(row);
        let near = n / 6.0;
        let wide = mix(5.2, 9.6, near);
        let shift = 0.5 * f32(row % 2) + 0.23 * n;
        // Neighbours in a row overlap a little, as the tops interlock.
        let i = floor(p.x / wide + shift);
        let x = (i + 0.5 - shift) * wide;
        let seed = hash21(vec2f(i, n + 3.0));
        let top = top_of(x, n, seed);
        let u = (p.x - x) / (0.5 * wide);
        let deep = wide * 0.17;
        // Outline of the top: an even hexagon seen from low above.
        let bevel = clamp((1.0 - abs(u)) * 2.0, 0.0, 1.0) * deep;
        let v = p.y - top;
        let inside = min(0.5 * wide * (1.0 - abs(u)), (v + bevel) * 0.9);
        let distant = mix(hex(0x6C858E), hex(0x1C262E), pow(near, 0.6));
        let lit = beam(vec2f(x, max(p.y, top)));
        let grain = fbm(vec2f(p.x * 0.9 + 7.0 * n, p.y * 0.22), 5);

        // Left, middle and right face. The light comes from the right.
        var side = 0.55;
        if u < -0.5 {
            side = 0.2;
        } else if u > 0.5 {
            side = 1.5;
        }
        var stone = ink(distant * side * (0.7 + 0.6 * grain));
        // Joints across the column, each a shallow bowl.
        let joint = (v - bevel * 0.7) / (wide * mix(1.9, 3.4, seed)) + 0.8 * hash21(vec2f(i, n + 9.0));
        let crack = abs(joint - round(joint)) * wide * 2.4;
        stone.color *= mix(0.4, 1.0, smoothstep(0.02, 0.22, crack + 0.1 * grain));
        stone.color += distant * 0.35 * side * smoothstep(0.9, 0.35, crack) * smoothstep(0.3, 0.45, crack);
        // A drop in tone every now and then, from block to block.
        stone.color *= 0.86 + 0.28 * hash21(vec2f(floor(joint + 0.5), i + 7.0 * n));
        // Feet in the shadow of the row in front.
        stone.color *= mix(1.0, 0.45, smoothstep(10.0, 60.0, v) * near);
        stone.color += hex(0xFFD28A) * lit * side * side * 0.26 * (0.25 + grain);
        stone.glow = hex(0xFFD48A) * lit * side * side * 0.07;
        stone.height = 0.35 + 0.35 * near + 0.1 * side - 0.12 * smoothstep(0.3, 0.05, crack);
        // The edges between faces.
        let edge = abs(abs(u) - 0.5) * 0.5 * wide;
        stone.color += mix(hex(0xA9BDC2), hex(0xFFE2AE), lit) * line(edge, 0.22) * mix(0.10, 0.22, lit);
        // The flat top catches the sky.
        let flat_top = fill(abs(v) - bevel);
        var cap = ink(mix(hex(0x9FB4B8), hex(0x51646C), near) * (0.55 + 0.6 * fbm(p * 0.6 + n, 3)));
        cap.color += hex(0xFFDFA2) * lit * 0.5;
        cap.glow = hex(0xFFD894) * lit * 0.16;
        cap.height = 0.55 + 0.35 * near;
        stone = over(stone, cap, flat_top);
        out.color *= mix(0.55, 1.0, smoothstep(0.0, 3.0, -(v + bevel)));
        out = over(out, stone, fill(-inside));
        let rim = min(abs(abs(v) - bevel) * 0.8, 9.0);
        out = over(out, foil(mix(hex(0xB9CCD0), hex(0xFFE6B8), lit)), line(rim, 0.24) * step(-0.2, inside) * mix(0.45, 0.8, lit));

        // Mist lies between the rows.
        let bank = smoothstep(-26.0, SEA + 4.0, p.y) * (1.0 - near) * smoothstep(0.38, 0.7, fbm(p * vec2f(0.03, 0.10) + 5.0 * n, 5));
        out.color = mix(out.color, hex(0x9DB2B6) * (0.5 + 0.7 * light), bank * 0.5);
        out.foil *= 1.0 - bank * 0.8;
        out.glow += hex(0xFFE0A8) * bank * light * 0.07;
    }

    // The beam itself, in streaks.
    let angle = atan2(p.x - 24.0, p.y + 86.0);
    let ray = 0.55 + 0.45 * noise(vec2f(angle * 38.0, 2.0));
    out.color += hex(0xFFE2AC) * light * ray * (0.16 + 0.12 * haze);
    out.glow += hex(0xFFDB98) * light * ray * (0.09 + 0.10 * haze);

    // The sea.
    let shore = SEA + 4.0 + 1.2 * sin(p.x * 0.11) + 1.5 * (fbm(vec2f(p.x * 0.2, 1.0), 3) - 0.5);
    let into = p.y - shore;
    let far = clamp(into / 30.0, 0.0, 1.0);
    // Ripples that spread out towards the viewer.
    let u = 9.0 * log(1.0 + max(into, 0.0) * 0.22);
    let swell = noise(vec2f(p.x * mix(0.30, 0.10, far) + 3.0 * floor(u), u * 1.0));
    let ripple = 0.5 + 0.5 * sin(TAU * u * 0.55 + 7.0 * noise(vec2f(p.x * 0.07, u * 0.3)));
    var water = ink(mix(hex(0x35505A), hex(0x081016), smoothstep(0.0, 0.55, far)) * (0.55 + 0.8 * ripple * swell));
    let shine = exp(-pow((p.x + 24.0 + 0.4 * into) / (9.0 + 14.0 * far), 2.0));
    let glint = shine * smoothstep(0.55, 0.9, ripple) * smoothstep(0.35, 0.6, swell) * (1.0 - 0.75 * far) * smoothstep(0.0, 5.0, box(p - vec2f(-17.0, 45.5), vec2f(30.0, 3.6), 1.0));
    water.color += hex(0xFFE0A6) * glint * 0.6;
    water.glow = hex(0xFFD48A) * glint * 0.16;
    water.height = 0.3 + 0.15 * swell;
    out = over(out, water, fill(-into));
    // Foam around the feet.
    out.color += hex(0xC9D6D6) * exp(-abs(into - 0.6) / 0.7) * (0.2 + 0.5 * swell);

    // Six-sided plates for the knobs.
    let knobs = array(vec4f(-17.0, -5.5, 14.0, 13.0), vec4f(32.0, -18.5, 8.0, 7.8), vec4f(32.0, 13.5, 8.0, 8.4));
    for (var i = 0; i < 3; i++) {
        let k = knobs[i];
        let w = p - k.xy;
        let r = length(w);
        let plate = min(hexagon(w, k.z + 3.2), box(w - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.4), 0.6));
        out.color *= mix(0.35, 1.0, smoothstep(0.0, 4.5, plate));
        out.glow *= smoothstep(0.0, 4.0, plate);
        var base = ink(hex(0x0D1418) * (0.8 + 0.5 * fbm(p * 0.8, 4)));
        base.height = 0.25;
        out = over(out, base, fill(plate));
        let gold = foil(hex(0xE9D7A8));
        out = over(out, gold, line(plate, 0.5));
        let a = atan2(w.x, -w.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * r;
        out = over(out, gold, fill(max(off - 0.18, abs(r - k.z - 1.45) - 0.6)) * step(abs(round(a)), 5.1));
    }
    return out;
}
