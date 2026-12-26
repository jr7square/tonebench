// The top of a guitar: spruce, an inlaid rosette, six strings over the soundhole
// and the rosewood bridge that holds them. Two of the strings are shaking.

const HOLE: vec2f = vec2f(0.0, -25.5);
const BRIDGE: f32 = 7.0;

fn paint(p: vec2f) -> Ink {
    let v = p - HOLE;
    let r = length(v);
    let a = atan2(v.y, v.x);

    // Two halves of one board, mirrored at the seam.
    let x = abs(p.x) + 1.2 * fbm(vec2f(p.y * 0.018, 3.0), 3);
    let line_ = x * 0.62 + 0.45 * fbm(vec2f(x * 0.4, p.y * 0.012), 4);
    let grain = pow(abs(fract(line_) - 0.5) * 2.0, 3.0);
    let silk = fbm(vec2f(x * 0.35, p.y * 0.45 + 0.3 * x), 4);
    var wood = mix(hex(0xE8A650), hex(0xA85A1C), 0.75 * grain);
    wood *= 0.78 + 0.45 * silk;
    // Sunburst towards the edges.
    let edge = box(p, HALF, 8.0);
    let burst = smoothstep(-34.0, -1.0, edge);
    wood = mix(wood, mix(hex(0x7A2408), hex(0x160604), smoothstep(0.45, 1.0, burst)), burst * 0.95);
    var out = ink(wood);
    out.rough = 0.18;
    out.height = 0.5 - 0.08 * grain;

    // The rosette: rings of ebony and pearl around a band of marquetry.
    let ring = r - 25.0;
    if r > 17.0 && r < 33.5 {
        out = over(out, ink(hex(0x140A06)), fill(abs(ring) - 7.6));
        // A band of pointed stars.
        let n = 20.0;
        let turn = a / TAU * n;
        let cell = (turn - floor(turn) - 0.5) * TAU * r / n;
        let w = vec2f(cell, ring);
        let star = abs(w.x) + abs(w.y) - 3.5 + 0.9 * min(abs(w.x), abs(w.y));
        let pearl = noise(p * 0.45 + 7.0 * hash1(floor(turn)));
        var shell = plated(mix(mix(hex(0x6FE0CC), hex(0xF2A6D0), pearl), hex(0xF7FFF4), 0.40), 0.7, 0.14);
        shell.foil = 0.7;
        shell.glow = shell.color * 0.10;
        out = over(out, shell, fill(star));
        let dart = abs(abs(w.x) - TAU * r / n * 0.5) + abs(w.y) - 2.0;
        out = over(out, ink(hex(0xC8351F)), fill(dart));
        // Rope of light and dark wood on both sides.
        for (var k = -1; k < 2; k += 2) {
            let rope = ring - 5.0 * f32(k);
            let twist = fract(a / TAU * 72.0 + rope * 0.28);
            out = over(out, ink(mix(hex(0xF1CD8A), hex(0x5A2410), step(0.5, twist))), fill(abs(rope) - 0.9));
            out = over(out, plated(hex(0xF4D48C), 0.7, 0.2), fill(abs(ring - 7.3 * f32(k)) - 0.45));
        }
    }
    // The soundhole, with a warm glow from inside the box.
    var inside = ink(hex(0x120503));
    inside.height = 0.0;
    inside.color += hex(0x7A2A0A) * smoothstep(-6.0, 17.0, v.y) * 0.5;
    inside.glow = hex(0xFF7A20) * (0.08 + 0.42 * smoothstep(-2.0, 18.0, v.y)) * smoothstep(17.6, 12.0, r);
    out = over(out, inside, fill(r - 17.0));
    out.color *= 1.0 - 0.6 * smoothstep(4.0, 0.0, 17.0 - r) * step(r, 17.0) * step(v.y, 4.0);

    // Bridge of rosewood.
    let bridge = box(p - vec2f(0.0, 22.0), vec2f(46.0, 13.5), 5.0);
    out.color *= mix(0.30, 1.0, smoothstep(0.0, 6.0, bridge + 1.5));
    let rose = fbm(vec2f(p.x * 0.05, p.y * 0.9 + 1.5 * fbm(p * 0.05, 3)), 5);
    var block = ink(mix(hex(0x1C0A07), hex(0x5E2415), smoothstep(0.3, 0.75, rose)));
    block.height = 0.95;
    block.rough = 0.22;
    out = over(out, block, fill(bridge));
    out = over(out, plated(hex(0xE9C179), 1.0, 0.2), line(bridge + 1.6, 0.45));
    // The saddle, a strip of bone.
    out = over(out, ink(hex(0xF6EBD0)), fill(box(p - vec2f(0.0, 11.6), vec2f(28.0, 0.75), 0.6)));

    // Strings, thickest first. They sound between the top and the saddle.
    for (var i = 0; i < 6; i++) {
        let at = -22.5 + 9.0 * f32(i);
        let thick = 0.72 - 0.09 * f32(i);
        let span = clamp((p.y + 74.0) / 85.6, 0.0, 1.0);
        let on = step(p.y, 12.0);
        let shakes = array(0.0, 2.4, 0.0, 0.0, 2.9, 0.0)[i];
        let swing = shakes * abs(sin(span * PI * 3.0));
        // Shadow on what lies below; the hole swallows it.
        let drop = smoothstep(1.4, 0.0, abs(p.x - at - 1.5) - thick - swing * 0.4) * step(17.0, r);
        out.color *= 1.0 - 0.42 * drop * on;
        // Where it swings, it is a veil that is brightest at its turning points.
        if shakes > 0.0 {
            let u = abs(p.x - at) / max(swing, 0.05);
            let veil = step(u, 1.0) * (0.13 + 0.38 * pow(u, 5.0)) * on;
            var blur = ink(hex(0xFFE9B8));
            blur.glow = hex(0xFFC860) * 0.45;
            blur.height = 0.8;
            out = over(out, blur, veil);
            let sides = abs(abs(p.x - at) - swing) - 0.17;
            var turn_ = plated(hex(0xFFF0C8), 1.0, 0.15);
            turn_.glow = hex(0xFFD070) * 0.55;
            out = over(out, turn_, fill(sides) * on);
        } else {
            let wound = 0.75 + 0.25 * step(0.5, fract(p.y * 0.9)) * step(f32(i), 2.5);
            let side = (p.x - at) / thick;
            out = over(out, plated(mix(hex(0xFFE7B4), hex(0x8A5A24), smoothstep(-0.4, 1.0, side)) * wound, 1.0, 0.16), fill(abs(p.x - at) - thick) * on);
        }
    }

    // Lacquer catches a window.
    let window = smoothstep(0.0, 14.0, p.x + p.y * 0.55 + 62.0) * smoothstep(20.0, 6.0, p.x + p.y * 0.55 + 62.0);
    out.color += vec3f(0.10, 0.085, 0.06) * window;

    // The big knob covers the middle of the hole.
    let gold = hex(0xEFCB84);
    let dark = hex(0x170806);
    let hub = r - 13.2;
    out = over(out, ink(dark), fill(hub));
    out = over(out, plated(gold, 0.95, 0.16), line(hub, 0.9));
    let tab = box(v - vec2f(0.0, 15.8), vec2f(6.6, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(gold, 0.95, 0.2), line(tab, 0.5));
    let knobs = array(vec3f(-35.0, 18.5, 7.8), vec3f(-12.0, 18.5, 8.8), vec3f(12.0, 18.5, 6.6), vec3f(35.0, 18.5, 5.4));
    for (var i = 0; i < 4; i++) {
        out = knob_well(out, p - knobs[i].xy, 6.6, knobs[i].z, dark, gold);
    }
    out.color *= mix(1.0, 0.45, smoothstep(37.5, 41.0, p.y));
    return out;
}
