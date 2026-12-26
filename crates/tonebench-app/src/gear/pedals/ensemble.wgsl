// Three rings of different metals. Each passes over and under the others in turn,
// so that none can be taken away without the rest falling apart.

const EYE: vec2f = vec2f(0.0, -19.5);
const RING: f32 = 20.5;
const APART: f32 = 13.0;
const THICK: f32 = 3.7;

fn paint(p: vec2f) -> Ink {
    let v = p - EYE;
    let r = length(v);
    let a = atan2(v.y, v.x);

    // Engine-turned enamel: fine rings under deep blue glass, bright towards the light.
    let wave = r + 0.55 * sin(a * 36.0);
    let cut = abs(fract(wave / 1.9) - 0.5) * 2.0;
    let sheen = pow(0.5 + 0.5 * cos(2.0 * a + 0.9 + cut * 0.5), 4.0);
    let deep = smoothstep(82.0, 18.0, r);
    var out = plated(mix(hex(0x060A2E), hex(0x2D3FC4), deep * (0.22 + 0.78 * sheen)), 0.4 + 0.10 * cut, 0.26);
    out.foil = 0.65;
    out.glow = hex(0x2A3CFF) * exp(-r / 24.0) * 0.32 * (0.4 + 0.6 * sheen);

    // Shadows of the rings on the enamel.
    var shade = 0.0;
    for (var i = 0; i < 3; i++) {
        let o = -PI / 2.0 + f32(i) * TAU / 3.0;
        let q = v - vec2f(cos(o), sin(o)) * APART - vec2f(1.6, 3.2);
        shade = max(shade, smoothstep(THICK + 3.4, THICK - 1.0, abs(length(q) - RING)));
    }
    out.color *= 1.0 - 0.80 * shade;
    out.glow *= 1.0 - 0.80 * shade;

    // The rings, lowest first.
    var depth = array(-9.0, -9.0, -9.0);
    var rings: array<Ink, 3>;
    var there = array(0.0, 0.0, 0.0);
    let tints = array(hex(0xFFC45E), hex(0xDCE6F5), hex(0xF58C7C));
    let shades = array(hex(0x5E2C08), hex(0x232C44), hex(0x5C1420));
    for (var i = 0; i < 3; i++) {
        let o = -PI / 2.0 + f32(i) * TAU / 3.0;
        let q = v - vec2f(cos(o), sin(o)) * APART;
        let l = length(q);
        let u = (l - RING) / THICK;
        let round = sqrt(max(1.0 - u * u, 0.0));
        let turn = atan2(q.y, q.x) - o;
        depth[i] = -sin(3.0 * turn) * 1.4;
        there[i] = fill((abs(u) - 1.0) * THICK);
        // A tube mirrors a bright sky above, a dark horizon and the glow below.
        let out_ = q / max(l, 0.01);
        let up = u * dot(out_, vec2f(-0.45, -0.89));
        let brushed = 0.95 + 0.10 * fbm(vec2f(u * 2.0, turn * 2.0), 2);
        var tone = mix(shades[i], tints[i], smoothstep(-0.35, 0.45, up));
        tone = mix(tone, vec3f(1.0, 0.98, 0.94), smoothstep(0.42, 0.66, up) * smoothstep(0.98, 0.74, up) * 0.85);
        tone = mix(tone, tints[i] * 0.75, smoothstep(-0.55, -0.9, up));
        // Along the light, the crown of the tube shines instead.
        let level = 1.0 - abs(dot(out_, vec2f(-0.45, -0.89)));
        tone = mix(tone, tints[i] * (0.35 + 0.9 * smoothstep(0.55, 0.0, abs(u + 0.15))), level * 0.75);
        rings[i] = plated(tone * brushed, 0.35 + 0.6 * round, 0.16);
        rings[i].glow = tints[i] * 0.05;
        // It dips into the shade of the one above.
        for (var k = 1; k < 3; k++) {
            let j = (i + k) % 3;
            let oj = -PI / 2.0 + f32(j) * TAU / 3.0;
            let w = v - vec2f(cos(oj), sin(oj)) * APART;
            let other = -sin(3.0 * (atan2(w.y, w.x) - oj)) * 1.4;
            let below = step(depth[i], other) * smoothstep(THICK + 2.6, THICK - 0.6, abs(length(w) - RING));
            rings[i].color *= 1.0 - 0.75 * below;
        }
    }
    for (var pass_ = 0; pass_ < 3; pass_++) {
        // Draw them by height, which only differs where they cross.
        var pick = 0;
        for (var i = 1; i < 3; i++) {
            if depth[i] < depth[pick] {
                pick = i;
            }
        }
        out = over(out, rings[pick], there[pick]);
        depth[pick] = 99.0;
    }

    // A hub of light for the big knob, seen between the rings.
    let hub = r - 14.0;
    out.glow += hex(0x6F86FF) * exp(-max(hub, 0.0) / 3.0) * 0.45 * step(0.0, hub);
    out = over(out, ink(hex(0x070922)), fill(hub));
    out = over(out, plated(hex(0xDCE0FF), 0.95, 0.15), line(hub, 1.0));
    let tick = a / (PI / 6.0);
    let off = abs(tick - floor(tick + 0.5)) * (PI / 6.0) * r;
    out = over(out, plated(hex(0xDCE0FF), 0.8, 0.2), fill(max(off - 0.22, abs(r - 12.2) - 0.7)));

    let calm = smoothstep(20.0, 27.0, p.y);
    out.color *= mix(1.0, 0.35, calm);
    out.glow *= mix(1.0, 0.3, calm);
    let dark = hex(0x070922);
    let rim = hex(0xC9D0FF);
    let tab = box(v - vec2f(0.0, 15.3), vec2f(6.6, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(rim, 0.9, 0.2), line(tab, 0.5));
    let knobs = array(vec3f(-49.0, -42.5, 7.8), vec3f(-49.0, -13.5, 6.6), vec3f(-49.0, 15.5, 5.4), vec3f(49.0, -42.5, 9.8), vec3f(49.0, -13.5, 7.6));
    for (var i = 0; i < 5; i++) {
        out = knob_well(out, p - knobs[i].xy, 6.8, knobs[i].z, dark, rim);
    }
    return out;
}
