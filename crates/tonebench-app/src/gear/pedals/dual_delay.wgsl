// Two sets of rings on dark water. The left ones are closer together.

const LEFT: vec2f = vec2f(-34.0, -28.5);
const RIGHT: vec2f = vec2f(34.0, -28.5);

fn rings(p: vec2f, at: vec2f, gap: f32) -> f32 {
    let r = distance(p, at);
    return sin(TAU * r / gap) * exp(-0.026 * max(r - 11.0, 0.0)) * smoothstep(9.0, 15.0, r);
}

fn water(p: vec2f) -> f32 {
    return rings(p, LEFT, 6.0) + rings(p, RIGHT, 8.0) + 0.5 * (fbm(p * vec2f(0.05, 0.12), 4) - 0.5);
}

fn paint(p: vec2f) -> Ink {
    let calm = smoothstep(16.0, 0.0, p.y);
    let h = water(p);
    let slope = (h - water(p + vec2f(-0.6, -0.8))) * calm;
    let deep = mix(hex(0x0F4568), hex(0x061A2E), smoothstep(-62.0, 30.0, p.y));
    var c = deep * (1.0 + 0.15 * h * calm);
    c += mix(hex(0x3FD0E0), hex(0xF2B663), smoothstep(-16.0, 16.0, p.x)) * 0.62 * pow(max(slope, 0.0), 1.3);
    c *= 1.0 - 0.45 * clamp(-slope, 0.0, 1.0);
    var out = ink(c);
    out.height = 0.4 + 0.07 * h * calm;
    out.rough = 0.18;
    out.glow = mix(hex(0x2FC8E0), hex(0xFFB457), smoothstep(-16.0, 16.0, p.x)) * 0.20 * pow(max(slope, 0.0), 1.5);
    // Still places for the lettering around the two centres.
    for (var k = 0; k < 2; k++) {
        let at = select(RIGHT, LEFT, k == 0);
        let q = p - at - vec2f(0.0, 15.2);
        out.color = mix(out.color, hex(0x07203A), 0.88 * smoothstep(2.0, -1.0, box(q, vec2f(9.5, 2.6), 2.4)));
        out.glow *= 1.0 - smoothstep(2.0, -1.0, box(q, vec2f(9.5, 2.6), 2.4));
    }
    return out;
}
