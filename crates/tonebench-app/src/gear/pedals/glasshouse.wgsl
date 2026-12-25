// A Victorian palm house at dusk. The light inside shines through the panes and
// lies on the pool in front.

const MAIN: vec2f = vec2f(0.0, -27.5);
const WING: vec2f = vec2f(38.0, -14.5);
const GROUND: f32 = 17.0;

fn iron(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 0.55;
    out.rough = 0.3;
    out.height = 0.85;
    return out;
}

// Leaves of palms and ferns against the light, 1 where one is.
fn frond(p: vec2f, root: vec2f, angle: f32, reach: f32) -> f32 {
    let q = rot(-angle) * (p - root);
    let s = clamp(q.x / reach, 0.0, 1.0);
    // It arches over and hangs down at the tip.
    let spine = q.y - 0.34 * reach * s * s;
    let blade = 2.5 * sin(PI * pow(s, 0.75)) * (reach / 14.0) + 0.05;
    let comb = 0.55 + 0.45 * sin((q.x - abs(spine) * 0.9) * 5.2);
    let leaf = abs(spine) - blade * comb;
    return fill(max(max(min(leaf, abs(spine) - 0.16), -q.x), q.x - reach));
}

fn plants(p: vec2f) -> f32 {
    var a = 0.0;
    let palms = array(vec4f(-15.5, -1.0, 15.0, 0.0), vec4f(16.5, -4.0, 16.0, 0.35), vec4f(-37.0, 6.5, 10.0, 0.2), vec4f(39.5, 5.0, 11.0, 0.5), vec4f(1.0, 7.0, 12.0, 0.15));
    for (var i = 0; i < 5; i++) {
        let c = palms[i];
        if distance(p, c.xy) < c.z * 1.4 + 2.0 {
            for (var k = 0; k < 7; k++) {
                let angle = -PI * (0.02 + 0.96 * f32(k) / 6.0) + 0.16 * sin(f32(k) * 2.1 + c.w * 9.0);
                // Mirrored on the left, so that every frond falls outwards.
                var q = p - c.xy;
                var turn = angle;
                if cos(angle) < 0.0 {
                    q.x = -q.x;
                    turn = -PI - angle;
                }
                a = max(a, frond(q, vec2f(0.0), turn, c.z * mix(0.8, 1.05, hash1(f32(k) + c.w))));
            }
        }
        let trunk = abs(p.x - c.x - 0.8 * sin((p.y - c.y) * 0.12)) - 0.75 - 0.12 * sin(p.y * 4.0);
        a = max(a, fill(max(trunk, c.y - p.y)));
    }
    // Low growth along the floor.
    let bush = GROUND - 3.0 - 6.5 * fbm(vec2f(p.x * 0.16, 2.0), 4) - 1.6 * abs(sin(p.x * 1.1)) * noise(vec2f(p.x * 0.6, 7.0));
    return max(a, fill(bush - p.y));
}

// What is seen through the glass.
fn inside(p: vec2f, pane: vec2f) -> Ink {
    let lamp = exp(-length((p - vec2f(0.0, 4.0)) * vec2f(0.028, 0.045)));
    var color = mix(hex(0x2E7F6C), hex(0xFFC867), smoothstep(0.25, 0.95, lamp + 0.05));
    color = mix(color, hex(0xFFF0BE), smoothstep(0.75, 1.0, lamp));
    color *= 0.82 + 0.36 * hash21(pane + 3.0);
    // Distant leaves blur behind the nearer ones.
    let far = fbm(p * 0.22 + 8.0, 4);
    color = mix(color, hex(0x3C7A45) * (0.5 + lamp), 0.55 * smoothstep(0.48, 0.62, far));
    let near = plants(p);
    color = mix(color, mix(hex(0x0C3A2C), hex(0x2C6B3A), 0.6 * lamp), 0.90 * near);
    var out = ink(color);
    out.glow = color * mix(0.62, 0.20, near);
    out.height = 0.3 + 0.06 * hash21(pane + 11.0);
    out.rough = 0.06;
    // The evening sky mirrored in some of the panes.
    let sheen = smoothstep(0.55, 1.0, hash21(pane + 21.0)) * (0.5 + 0.5 * sin((p.x + p.y) * 0.8 + 9.0 * hash21(pane)));
    out.color = mix(out.color, hex(0xBFE4EC), 0.34 * sheen);
    return out;
}

// Panes between bars that fan out from a knob, and rings around it. Returns
// the distance to the nearest bar and the pane's number.
fn fan(p: vec2f, middle: vec2f, bars: f32, rings: f32) -> vec3f {
    let w = p - middle;
    let r = length(w);
    let turn = atan2(w.x, -w.y) / TAU * bars;
    let ring = r / rings;
    let bar = abs(turn - round(turn)) * TAU / bars * r - 0.24;
    let hoop = abs(ring - round(ring)) * rings - 0.22;
    return vec3f(min(bar, hoop), round(turn - 0.5), floor(ring + 0.5));
}

fn dome_edge(p: vec2f) -> f32 {
    // An ogee: a round shoulder that sweeps up to a point.
    let t = clamp((p.y + 49.5) / 49.5, 0.0, 1.0);
    let half = 33.5 * pow(sin(0.5 * PI * pow(t, 0.62)), 1.25);
    let d = abs(p.x) - half;
    return max(max(d * 0.8, p.y - GROUND), -49.5 - p.y);
}

fn wing_edge(p: vec2f) -> f32 {
    let w = vec2f(abs(p.x), p.y) - WING;
    let arch = select(abs(w.x) - 16.2, length(w) - 16.2, w.y < 0.0);
    return max(arch, p.y - GROUND);
}

fn label(under: Ink, p: vec2f, half: f32) -> Ink {
    let d = box(p, vec2f(half, 2.35), 1.0);
    var plate = ink(hex(0xF4F1DD));
    plate.height = 0.9;
    var out = over(under, iron(hex(0x3E5B50)), fill(d - 0.45));
    out = over(out, plate, fill(d));
    return out;
}

fn garden(p: vec2f) -> Ink {
    // Gravel, lawns, clipped hedges and a pool.
    let depth = p.y - GROUND;
    var out = ink(mix(hex(0x2F6446), hex(0x123A34), smoothstep(0.0, 26.0, depth)));
    out.color *= 0.86 + 0.28 * fbm(vec2f(p.x * 0.9, p.y * 2.6), 4);
    out.height = 0.35 + 0.1 * noise(p * vec2f(2.0, 4.0));
    out.rough = 0.7;
    let lamp = exp(-length(vec2f(p.x * 0.035, depth * 0.13)));
    out.color = mix(out.color, hex(0xE9C46F), 0.55 * lamp);
    // The path to the door widens towards the viewer.
    let path = abs(p.x) - 5.0 - 0.55 * depth;
    let stone = floor(vec2f(p.x * 0.5 / (1.0 + depth * 0.06), depth * 0.75));
    var flags = ink(mix(hex(0xD9C08E), hex(0x7C8576), smoothstep(0.0, 11.0, depth)) * (0.85 + 0.25 * hash21(stone)));
    flags.height = 0.42;
    out = over(out, flags, fill(path * 0.85));
    // Round topiaries on either side.
    for (var i = 0; i < 4; i++) {
        let side = select(-1.0, 1.0, i > 1);
        let k = f32(i % 2);
        let c = vec2f(side * (14.0 + 15.5 * k), GROUND + 4.2 + 1.6 * k);
        let w = p - c;
        let ball = length(w * vec2f(1.0, 1.05)) - 3.5 + 0.3 * noise(p * 2.2);
        let lit = clamp(0.5 - 0.10 * w.x * side - 0.16 * w.y, 0.0, 1.0);
        var bush = ink(mix(hex(0x0F3529), hex(0x6E9A4A), lit * (0.65 + 0.5 * noise(p * 2.6))));
        bush.height = 0.5 + 0.12 * max(3.5 - length(w), 0.0);
        bush.rough = 0.8;
        let pot = max(abs(w.x) - 1.9 + 0.18 * (w.y - 3.0), abs(w.y - 4.6) - 1.7);
        out = over(out, ink(mix(hex(0xC88A5A), hex(0x6E4030), smoothstep(-1.5, 1.8, w.x))), fill(pot));
        out = over(out, bush, fill(ball));
    }
    // The pool.
    let q = p - vec2f(0.0, 47.5);
    let rim = box(q, vec2f(66.0, 18.5), 3.0);
    let far_edge = 29.0 - p.y;
    var edge = ink(mix(hex(0xE6D3A6), hex(0x8A8F7E), smoothstep(0.0, 34.0, abs(p.x))));
    edge.height = 0.75;
    out = over(out, edge, fill(max(rim, far_edge)));
    let wave = 0.9 * sin(p.y * 2.6 + 3.0 * noise(vec2f(p.x * 0.09, p.y * 0.55))) * (0.4 + 0.05 * (p.y - 30.0));
    let mirrored = vec2f(p.x + wave * 1.2, 0.0);
    let lights = exp(-pow(mirrored.x / 24.0, 2.0)) + 0.5 * exp(-pow((abs(mirrored.x) - 38.0) / 9.0, 2.0));
    let bars = 0.72 + 0.28 * sin(mirrored.x * 1.15);
    var water = ink(mix(hex(0x0B2A35), hex(0x174D55), smoothstep(62.0, 30.0, p.y)));
    let glint = lights * bars * exp(-(p.y - 30.0) / 9.5);
    water.color = mix(water.color, hex(0xFFC76B), clamp(0.95 * glint, 0.0, 0.9));
    water.glow = hex(0xFFC76B) * glint * 0.3;
    let ripple = smoothstep(0.80, 0.98, sin(p.y * 3.1 + 5.0 * fbm(vec2f(p.x * 0.07, p.y * 0.4), 3)));
    water.color += hex(0x7FC4C4) * 0.10 * ripple;
    water.rough = 0.05;
    water.height = 0.18 + 0.05 * ripple * smoothstep(0.0, -5.0, box(p, HALF, 7.0));
    out = over(out, water, fill(30.4 - p.y));
    // Water lilies.
    for (var i = 0; i < 7; i++) {
        let n = f32(i);
        let c = vec2f(mix(-31.0, 33.0, hash1(n + 2.0)), 34.0 + 3.0 * hash1(n + 9.0));
        let w = (p - c) * vec2f(1.0, 2.1);
        let leaf = max(length(w) - mix(1.7, 2.6, hash1(n)), 0.35 - abs(w.y - 0.5 * w.x) - step(w.x, 0.0) * 9.0);
        var pad = ink(mix(hex(0x5E9A52), hex(0x1E5A42), smoothstep(-2.0, 2.0, w.y)));
        pad.height = 0.35;
        out = over(out, pad, fill(leaf));
        if i % 3 == 0 {
            let petal = length((p - c + vec2f(0.0, 0.7)) * vec2f(1.0, 1.4)) - 0.75 - 0.25 * cos(5.0 * atan2(p.y - c.y + 0.7, p.x - c.x));
            out = over(out, ink(hex(0xFFD9DF)), fill(petal));
        }
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    // Evening: green-blue above, a last band of rose at the horizon.
    let low = smoothstep(-62.5, GROUND, p.y);
    var sky = mix(mix(hex(0x0E2C4A), hex(0x2F7285), smoothstep(0.0, 0.6, low)), hex(0xF1B48E), smoothstep(0.55, 1.05, low));
    let cloud = fbm(vec2f(p.x * 0.026 + 6.0, p.y * 0.12), 5);
    sky = mix(sky, mix(hex(0x3E6C86), hex(0xF6C3A2), low), 0.55 * smoothstep(0.48, 0.72, cloud));
    var out = ink(sky);
    out.height = 0.2;
    let halo = exp(-max(dome_edge(p), 0.0) / 6.0);
    out.color += hex(0xFFCB78) * 0.20 * halo;
    out.glow = hex(0xFFC76B) * 0.16 * halo;
    let star = hash21(floor(p * 0.42));
    let at = (fract(p * 0.42) - 0.2 - 0.6 * hash22(floor(p * 0.42) + 4.0)) / 0.42;
    out = over(out, iron(hex(0xFFF6DA)), fill(length(at) - 0.10 - 0.8 * max(star - 0.8, 0.0)) * step(0.78, star) * step(p.y, -28.0) * step(box(p, HALF - 3.0, 5.0), 0.0));
    // Trees of the park behind.
    let trees = 2.0 - 11.0 * fbm(vec2f(p.x * 0.075 + 4.0, 1.0), 5) - 6.0 * smoothstep(20.0, 60.0, abs(p.x));
    out = over(out, ink(mix(hex(0x1D4A4E), hex(0x2B6460), fbm(p * 0.4, 3))), smoothstep(-0.4, 0.4, p.y - trees));

    if p.y > GROUND {
        out = garden(p);
    } else {
        // The wings stand behind the dome.
        let mirrored = vec2f(abs(p.x), p.y);
        let wing = wing_edge(p);
        let f = fan(mirrored, WING, 16.0, 4.35);
        let on = fill(wing);
        out = over(out, inside(p, f.yz + vec2f(40.0 * sign(p.x), 5.0)), on);
        out = over(out, iron(hex(0xEAF0E4)), fill(f.x) * on);
        out = over(out, iron(hex(0xF6F7EC)), line(wing + 0.55, 1.1));

        let dome = dome_edge(p);
        let g = fan(p, MAIN, 24.0, 5.6);
        let main = fill(dome);
        // Its shadow on what is behind.
        out.color *= mix(0.62, 1.0, smoothstep(0.0, 3.5, dome));
        out = over(out, inside(p, g.yz), main);
        let shell = main * step(p.y, 0.5);
        out = over(out, iron(hex(0xEAF0E4)), fill(g.x) * shell);
        out = over(out, iron(hex(0xF9F9EE)), line(dome + 0.7, 1.4));

        // Ground floor: tall panes under arches, with a cornice above.
        let hall = step(1.8, p.y);
        let bay = 5.55;
        let k = round(p.x / bay);
        let u = abs(p.x - k * bay);
        let front = main * hall;
        let arch = 2.2 - length(vec2f(u, max(6.6 - p.y, 0.0)));
        let spandrel = fill(arch) * front * step(p.y, 8.0);
        out = over(out, iron(hex(0xE6ECDF)), spandrel);
        out = over(out, iron(hex(0xF3F5EA)), fill(2.35 - u) * front);
        out = over(out, iron(hex(0xE6ECDF)), line(p.y - 12.2, 0.4) * front);
        let cornice = box(p - vec2f(0.0, 1.4), vec2f(35.6, 1.25), 0.5);
        out.color *= mix(0.7, 1.0, smoothstep(0.0, 1.6, cornice));
        out = over(out, iron(hex(0xF9F9EE)), fill(cornice));
        let dentil = abs(fract(p.x * 0.8) - 0.5) - 0.28;
        out = over(out, iron(hex(0x9DB3A4)), fill(max(dentil / 0.8, abs(p.y - 1.9) - 0.32)) * step(abs(p.x), 34.6));
        // The door.
        let door = max(abs(p.x) - 3.9, select(length(vec2f(p.x, p.y - 7.4)) - 3.9, 7.4 - p.y, p.y > 7.4));
        var light = ink(hex(0xFFF1C0));
        light.glow = hex(0xFFE09A) * 0.7;
        out = over(out, iron(hex(0xF9F9EE)), fill(door - 0.9));
        out = over(out, light, fill(door));
        out = over(out, iron(hex(0xE6ECDF)), max(line(p.x, 0.5), max(line(p.y - 7.4, 0.4), line(p.y - 12.4, 0.35))) * fill(door));
        // Plinth.
        out = over(out, ink(mix(hex(0xE8DDBE), hex(0x93998A), smoothstep(10.0, 60.0, abs(p.x)))), fill(GROUND - 1.5 - p.y) * step(abs(p.x), 55.2) * step(3.9, abs(p.x)));
        // The lantern's neck.
        out = over(out, iron(hex(0xF9F9EE)), fill(box(p - vec2f(0.0, -48.3), vec2f(1.1, 1.7), 0.4)));
    }

    // Collars of white iron around the knobs.
    let knobs = array(vec3f(MAIN, 11.5), vec3f(WING, 7.8), vec3f(-WING.x, WING.y, 7.8));
    for (var i = 0; i < 3; i++) {
        let c = knobs[i];
        let w = p - c.xy;
        let r = length(w);
        let ring = abs(r - c.z - 1.6) - 1.25;
        out.color *= mix(0.6, 1.0, smoothstep(0.0, 1.6, abs(r - c.z - 1.6) - 1.25));
        out = over(out, iron(hex(0xF9F9EE)), fill(ring));
        let a = atan2(w.x, -w.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * r;
        out = over(out, ink(hex(0x12362C)), fill(max(off - 0.24, abs(r - c.z - 1.7) - 0.7)) * step(abs(round(a)), 5.1));
    }
    out = label(out, p - vec2f(0.0, -11.2), 9.0);
    out = label(out, p - vec2f(-38.0, -1.9), 6.6);
    out = label(out, p - vec2f(38.0, -1.9), 7.6);
    // Still water under the lettering.
    let calm = smoothstep(37.0, 43.0, p.y);
    out.color = mix(out.color, hex(0x0A2B36), calm * 0.6);
    let plate = box(p - vec2f(-45.0, 38.5), vec2f(9.2, 15.5), 3.0);
    out.color = mix(out.color, hex(0x0A2B36), 0.86 * smoothstep(2.0, -1.0, plate));
    return out;
}
