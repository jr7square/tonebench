// Down into an organ speaker's cabinet: a pair of brass horns turns so fast that
// they trail through the lamplight. Walnut and a brass bezel surround the opening.

const HUB: vec2f = vec2f(0.0, -15.5);
const OPEN: f32 = 42.5;

// One horn along +x: distance to its outline and position across it.
fn horn(q: vec2f) -> vec2f {
    let t = clamp((q.x - 9.0) / 30.0, 0.0, 1.0);
    let half = 3.6 + 3.0 * t + 10.5 * pow(t, 4.0);
    return vec2f(max((abs(q.y) - half) * mix(0.95, 0.5, t * t), max(7.0 - q.x, q.x - 39.0)), q.y / half);
}

fn paint(p: vec2f) -> Ink {
    let v = p - HUB;
    let r = length(v);

    // Walnut, figured around the opening.
    let warp = fbm(p * vec2f(0.016, 0.05) + 4.0, 4);
    let ring = fract(p.y * 0.055 + 2.6 * warp + 0.10 * fbm(p * vec2f(0.04, 0.5), 3));
    let pores = fbm(p * vec2f(0.12, 2.6), 4);
    var wood = mix(hex(0x3A1608), hex(0x9C4F1E), smoothstep(0.0, 0.55, ring) * smoothstep(1.0, 0.65, ring));
    wood = mix(wood, hex(0xD98A3E), 0.30 * smoothstep(0.55, 0.8, warp));
    var out = ink(wood * (0.62 + 0.6 * pores));
    out.rough = 0.2;
    out.height = 0.55;
    // The cabinet's edges.
    let edge = box(p, HALF - 3.6, 3.0);
    out = over(out, plated(hex(0xE6B868), 0.9, 0.2), line(edge, 0.55));
    out.color *= mix(1.0, 0.45, smoothstep(0.0, 2.6, edge));

    out.color *= mix(0.25, 1.0, smoothstep(47.0, 54.0, r));
    if r < OPEN + 1.0 {
        // The chamber: felt walls and the light of valves below.
        let a = atan2(v.y, v.x);
        let slats = 0.6 + 0.4 * smoothstep(0.1, 0.3, abs(fract(a / TAU * 48.0) - 0.5));
        let wall = smoothstep(30.0, 42.0, r);
        var pit = ink(mix(hex(0x240A04), hex(0x0A0302), wall) * slats);
        pit.height = 0.0;
        pit.glow = hex(0xFF6A14) * (0.50 * exp(-r / 15.0) + 0.10 * (1.0 - wall));
        out = over(out, pit, fill(r - OPEN));
        // Where the horns were a moment ago, dimmer the longer ago.
        for (var k = 9; k >= 0; k--) {
            let late = f32(k) / 9.0;
            var q = rot(0.42 + late * 0.95) * v;
            let flip = select(-1.0, 1.0, q.x > 0.0);
            q *= flip;
            let d = horn(q);
            let u = d.y;
            let t = clamp((q.x - 9.0) / 30.0, 0.0, 1.0);
            let spun = 0.86 + 0.28 * fbm(vec2f(q.x * 2.4, 2.0), 3);
            // The tube's side towards the lamp is bright.
            let up = u * flip;
            var brass = mix(hex(0x5A2A08), hex(0xF3B84E), smoothstep(0.75, -0.55, up));
            brass = mix(brass, hex(0xFFF3CC), exp(-pow((up + 0.42) / 0.16, 2.0)) * 0.95);
            brass = mix(brass, hex(0xC96A1E), smoothstep(0.55, 0.95, up) * 0.6);
            // Inside the bell it is dark and warm.
            let mouth = length(vec2f((q.x - 38.6) / 3.4, q.y / 16.2)) - 1.0;
            brass = mix(brass, hex(0x2C0C04), fill(mouth * 3.4) * 0.9);
            var tube = plated(brass * spun, 0.45 + 0.5 * sqrt(max(1.0 - u * u, 0.0)), 0.17);
            tube.glow = hex(0xFF8A24) * (0.10 + 0.10 * late);
            let rim_ = line(mouth * 3.4, 1.0) * step(q.x, 39.4);
            tube.color = mix(tube.color, hex(0xFFE9B0), rim_);
            let seen = select(0.23 * pow(1.0 - late, 1.4), 1.0, k == 0);
            // Shadow into the pit.
            if k == 0 {
                let s = horn(q + rot(0.42) * vec2f(-2.0, -3.5) * flip);
                out.color *= 1.0 - 0.7 * smoothstep(2.5, -1.0, s.x) * step(r, OPEN);
                out.glow *= 1.0 - 0.6 * smoothstep(2.5, -1.0, s.x) * step(r, OPEN);
            }
            out = over(out, tube, fill(max(d.x, r - OPEN)) * seen);
            _ = t;
        }
        // The pulley between them.
        out = over(out, plated(hex(0xC98A3A) * (0.7 + 0.5 * step(0.5, fract(r * 0.8))), 0.8, 0.2), fill(r - 15.4));
        out.color *= mix(1.0, 0.3, smoothstep(OPEN - 6.0, OPEN, r));
        out.glow *= mix(1.0, 0.4, smoothstep(OPEN - 6.0, OPEN, r));
    }
    // A fat brass bezel with screws.
    let lip = (r - 45.2) / 3.0;
    let up = dot(v / max(r, 0.01), vec2f(-0.45, -0.89)) * lip;
    let shine = mix(hex(0x5E300C), hex(0xFFE5A6), smoothstep(-0.5, 0.6, up));
    out = over(out, plated(shine, sqrt(max(1.0 - lip * lip, 0.0)), 0.16), fill(abs(r - 45.2) - 3.0));
    out = over(out, ink(hex(0x120603)), line(r - 48.4, 0.6));
    for (var i = 0; i < 8; i++) {
        let o = (f32(i) + 0.5) * TAU / 8.0;
        let s = v - vec2f(cos(o), sin(o)) * 45.2;
        out = over(out, ink(hex(0x2A1206)), fill(length(s) - 1.35));
        out = over(out, plated(hex(0xF8D890), 0.9, 0.2), fill(length(s) - 1.0));
        out = over(out, ink(hex(0x2A1206)), fill(box(rot(o * 3.0) * s, vec2f(0.9, 0.16), 0.0)));
    }

    let gold = hex(0xEFC47A);
    let dark = hex(0x140805);
    let hub = r - 12.6;
    out = over(out, ink(dark), fill(hub));
    out = over(out, plated(hex(0xFFE0A0), 0.95, 0.16), line(hub, 0.9));
    let tab = box(v - vec2f(0.0, 14.9), vec2f(6.8, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(gold, 0.95, 0.2), line(tab, 0.5));
    let knobs = array(vec3f(-57.0, -42.5, 6.6), vec3f(57.0, -42.5, 7.8), vec3f(57.0, -12.5, 7.6), vec3f(57.0, 17.5, 5.4));
    for (var i = 0; i < 4; i++) {
        out = knob_well(out, p - knobs[i].xy, 6.6, knobs[i].z, dark, gold);
    }
    // A plate for the switch, and one for the name.
    let plate = min(box(p - vec2f(-57.0, -9.5), vec2f(8.0, 13.0), 2.5), box(p - vec2f(-28.0, 47.0), vec2f(34.0, 8.0), 2.5));
    out.color *= mix(0.4, 1.0, smoothstep(0.0, 3.0, plate));
    out = over(out, ink(dark), fill(plate));
    out = over(out, plated(gold, 0.95, 0.2), line(plate + 0.9, 0.45));
    return out;
}
