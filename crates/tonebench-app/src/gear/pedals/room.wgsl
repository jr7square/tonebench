// A timbered loft at sunset. The big knob is the hub of its round window, whose
// light falls over the floorboards.

const EYE: vec2f = vec2f(0.0, -21.5);
const WALL: vec2f = vec2f(37.0, 29.0);
const PANE: f32 = 22.5;

fn boards(q: vec2f, wide: f32, seed: f32) -> vec3f {
    let id = floor(q.y / wide);
    let v = fract(q.y / wide);
    let tone = hash1(id + seed);
    let grain = fbm(vec2f(q.x * 0.06 + tone * 40.0, q.y * 1.1), 5);
    var c = mix(hex(0x5E2F16), hex(0xC27A3A), 0.20 + 0.45 * tone + 0.6 * (grain - 0.4));
    c *= 1.0 - 0.75 * smoothstep(0.07, 0.0, min(v, 1.0 - v));
    return c;
}

fn dusk(q: vec2f) -> vec3f {
    // Evening sky, hills and a low sun.
    let h = q.y / PANE;
    var c = mix(hex(0x35447E), hex(0xF28A5A), smoothstep(-1.0, 0.15, h));
    c = mix(c, hex(0xFFD98C), smoothstep(-0.05, 0.38, h));
    let bank = fbm(q * vec2f(0.05, 0.20) + 3.0, 5);
    c = mix(c, hex(0xFFB48C), smoothstep(0.52, 0.72, bank) * 0.75);
    let far = 6.5 + 2.6 * (fbm(vec2f(q.x * 0.12, 1.0), 4) - 0.5) * 2.0;
    c = mix(c, hex(0xA8506A), fill(far - q.y));
    let close = 11.0 + 5.0 * (fbm(vec2f(q.x * 0.10, 8.0), 4) - 0.5) * 2.0;
    return mix(c, hex(0x3A2348), fill(close - q.y));
}

fn paint(p: vec2f) -> Ink {
    let v = p - EYE;
    // One vanishing point, behind the window.
    let k = max(abs(v.x) / WALL.x, abs(v.y) / WALL.y);
    let is_side = abs(v.x) / WALL.x > abs(v.y) / WALL.y;
    let r = length(v);
    var out = ink(vec3f(0.0));
    out.rough = 0.38;
    if k < 1.0 {
        out.color = boards(vec2f(v.y, v.x), 6.2, 3.0) * 0.55;
        // Posts and a cross beam hold the wall up.
        let post = min(abs(abs(v.x) - 34.0) - 2.6, abs(v.y + 25.6) - 2.4);
        out.color = mix(out.color, boards(select(v, v.yx, abs(v.y + 25.6) > 2.4), 5.4, 21.0) * 0.85, fill(post));
        out.color *= 1.0 - 0.5 * smoothstep(2.6, 0.0, post) * step(0.0, post);
        out.height = 0.4 + 0.3 * fill(post);
    } else {
        // Depth runs from the wall towards the viewer.
        let z = 60.0 / k;
        if is_side {
            out.color = boards(vec2f(z * 2.0, v.y / k), 7.2, 5.0 + sign(v.x)) * mix(0.62, 0.26, smoothstep(1.0, 1.9, k));
        } else if v.y < 0.0 {
            // Rafters under the roof.
            out.color = boards(vec2f(z * 2.0, v.x / k), 7.0, 11.0) * 0.32;
            let beam = abs(fract(z / 15.0) - 0.5) * 15.0 - 5.3;
            out.color = mix(out.color, boards(vec2f(v.x / k, z), 8.0, 17.0) * 0.72, step(0.0, beam));
            out.height = select(0.3, 0.8, beam > 0.0);
        } else {
            out.color = boards(vec2f(z * 2.0, v.x / k), 6.4, 1.0) * 0.72;
            out.rough = 0.2;
            // The window's light on the floor, with the shadow of its spokes.
            let q = vec2f(v.x / k, (z - 45.0) * 1.7) / vec2f(17.0, 19.0);
            let l = length(q);
            let bars = min(abs(q.x), abs(q.y));
            let lit = smoothstep(1.05, 0.95, l) * smoothstep(0.03, 0.07, bars) * smoothstep(0.03, 0.07, abs(l - 0.55));
            out.color += hex(0xFFA552) * lit * 0.55;
            out.glow = hex(0xFF9A40) * lit * 0.42;
        }
        // Corners of the room are dark.
        let corner = abs(abs(v.x) / WALL.x - abs(v.y) / WALL.y);
        out.color *= mix(0.30, 1.0, smoothstep(0.0, 0.16, corner));
    }
    out.color *= mix(0.35, 1.0, smoothstep(0.0, 0.07, abs(k - 1.0)));

    // Two lanterns on hooks.
    for (var i = 0; i < 2; i++) {
        let q = p - vec2f(f32(2 * i - 1) * 50.0, -34.0);
        let glow = exp(-length(q) / 7.0);
        out.color += hex(0xFFA850) * glow * 0.50;
        out.glow += hex(0xFF9430) * glow * 0.75;
        out = over(out, ink(hex(0x150A06)), fill(abs(q.x) - 0.35) * step(q.y, -6.0));
        let cage = box(q, vec2f(3.6 - 0.10 * q.y, 5.6), 1.0);
        var glass = ink(hex(0xFFD888));
        glass.glow = mix(hex(0xFF8A20), hex(0xFFF2C0), exp(-length(q * vec2f(1.0, 0.65)) / 1.7));
        out = over(out, glass, fill(cage));
        out = over(out, plated(hex(0xB57A38), 0.95, 0.25), max(line(cage, 0.9), fill(abs(q.x) - 0.35) * fill(cage)));
        out = over(out, plated(hex(0xB57A38), 0.95, 0.25), fill(box(q + vec2f(0.0, 6.2), vec2f(3.0, 1.2), 0.8)));
    }

    // Beams of sunlight through the dusty air.
    let ray = fbm(vec2f(atan2(v.x, abs(v.y) + 4.0) * 7.0, 2.0), 3);
    let beam = smoothstep(0.42, 0.75, ray) * exp(-max(r - PANE, 0.0) / 22.0) * smoothstep(-6.0, 12.0, v.y);
    out.color += hex(0xFFB868) * beam * 0.26;
    out.glow += hex(0xFFA850) * beam * 0.24;

    // The window.
    let edge = r - PANE;
    let sky = dusk(v);
    var pane = ink(sky);
    pane.glow = sky * 0.62;
    pane.height = 0.2;
    pane.rough = 0.1;
    out.color *= mix(0.4, 1.0, smoothstep(2.0, 6.0, edge));
    out = over(out, pane, fill(edge));
    let a = atan2(v.y, v.x);
    let spoke = abs(fract(a / TAU * 8.0) - 0.5) * TAU / 8.0 * r;
    let mullion = min(min(TAU / 16.0 * r - spoke, abs(r - 17.4) - 0.0), 99.0) - 0.75;
    let wood = boards(vec2f(a * 20.0, r), 3.0, 31.0) * 0.9;
    var frame = ink(wood);
    frame.height = 0.85;
    out = over(out, frame, fill(max(mullion, edge)));
    // The frame is a ring of bent oak, with a bright upper edge.
    let lip = (r - 24.6) / 2.6;
    let up = dot(v / max(r, 0.01), vec2f(-0.45, -0.89)) * lip;
    frame.color = mix(hex(0x3A1A0A), hex(0xE09A50), smoothstep(-0.6, 0.7, up)) * (0.8 + 0.4 * fbm(vec2f(a * 14.0, r * 2.0), 4));
    frame.height = 0.6 + 0.4 * sqrt(max(1.0 - lip * lip, 0.0));
    out = over(out, frame, fill(abs(r - 24.6) - 2.6));

    let calm = smoothstep(10.0, 16.0, p.y);
    out.color *= mix(1.0, 0.24, calm);
    out.glow *= mix(1.0, 0.25, calm);
    let dark = hex(0x150A06);
    let brass = hex(0xE3B06A);
    out = over(out, ink(dark), fill(r - 12.6));
    out = over(out, plated(brass, 0.95, 0.18), line(r - 12.6, 1.0));
    let tab = box(v - vec2f(0.0, 14.9), vec2f(8.0, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(brass, 0.95, 0.2), line(tab, 0.5));
    let halves = array(5.6, 5.4, 7.6, 9.8, 6.6, 5.4);
    for (var i = 0; i < 6; i++) {
        out = knob_well(out, p - vec2f(-52.5 + 21.0 * f32(i), 22.0), 6.2, halves[i], dark, brass);
    }
    return out;
}
