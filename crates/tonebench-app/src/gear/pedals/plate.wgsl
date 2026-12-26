// A steel sheet hung by springs. It rings, and sand strewn over it gathers where
// the sheet stands still, as Ernst Chladni found.

const EYE: vec2f = vec2f(0.0, -24.0);
const SHEET: vec2f = vec2f(56.0, 29.5);

// How far the sheet swings at a place, from -1 to 1.
fn swing(p: vec2f) -> f32 {
    let q = p - EYE;
    let r = length(q);
    let star = cos(8.0 * atan2(q.y, q.x)) * smoothstep(9.0, 24.0, r);
    return 0.5 * (cos(0.34 * r + 0.6) + 0.72 * star * cos(0.115 * r - 1.6));
}

fn paint(p: vec2f) -> Ink {
    let v = p - EYE;
    // The case: dark steel with riveted seams.
    let brushed = fbm(vec2f(p.x * 0.05, p.y * 3.0), 4);
    var out = plated(mix(hex(0x0C1319), hex(0x2A3A46), brushed), 0.45, 0.36);
    out.foil = 0.6;

    let d = box(v, SHEET, 1.5);
    // The hollow behind the sheet, lit from below by its lamp.
    let hollow = box(v, SHEET + 4.6, 5.0);
    var back = ink(hex(0x04080B));
    back.height = 0.0;
    back.glow = hex(0x2FC4E8) * 0.55 * exp(-max(d, 0.0) / 2.2);
    out = over(out, back, fill(hollow));
    out = over(out, plated(hex(0xB9CCD6), 0.95, 0.18), line(hollow - 0.9, 1.5));

    // The sheet, blued by heat where it was welded to its springs.
    let motion = swing(p);
    let slope = vec2f(swing(p + vec2f(0.4, 0.0)) - motion, swing(p + vec2f(0.0, 0.4)) - motion) / 0.4;
    // Its waves tilt it towards and away from the light.
    let facing = dot(slope, vec2f(0.45, 0.89)) * 3.2;
    let corner = length(max(abs(v) - SHEET + vec2f(26.0, 20.0), vec2f(0.0))) / 26.0;
    var steel = mix(hex(0x7FA3B5), hex(0xE6F1F5), smoothstep(-0.5, 0.65, facing));
    steel = mix(steel, hex(0x2C4C78), smoothstep(0.1, -0.75, facing) * 0.75);
    steel = mix(steel, mix(hex(0xD98A3C), hex(0x6A3FA0), smoothstep(0.55, 0.95, corner)), smoothstep(0.35, 0.85, corner) * 0.75);
    steel = mix(steel, hex(0x2F7FD0), smoothstep(0.9, 1.1, corner) * 0.7);
    steel *= 0.82 + 0.30 * fbm(vec2f(p.x * 0.12, p.y * 4.0), 4);
    // Light runs across the sheet in one broad band.
    steel *= 0.62 + 0.65 * exp(-pow((v.x * 0.8 + v.y * 1.3 + 14.0) / 26.0, 2.0));
    var sheet = plated(steel, 0.55 + 0.18 * motion, 0.20);
    sheet.glow = hex(0x57D8FF) * 0.05 * (1.0 + motion);
    // Its shadow in the case.
    out = over(out, sheet, fill(d));
    out = over(out, plated(hex(0xF4FBFF), 0.9, 0.15), line(d + 0.4, 0.5));

    // Sand: dense along the still lines, and a few grains that still hop.
    let still = abs(motion) / max(length(slope), 0.06);
    let cell = floor(p / 0.62);
    let h = hash22(cell);
    let grain = distance(p / 0.62, cell + 0.2 + 0.6 * h) * 0.62;
    let dense = smoothstep(1.5, 0.15, still + 1.1 * (h.x - 0.5));
    let stray = step(0.988, hash21(cell + 9.0)) * 0.8;
    let there = fill(d + 1.6) * max(dense * step(h.y, 0.30 + 0.9 * dense), stray);
    var sand = ink(mix(hex(0xE8A63E), hex(0xFFF0B8), h.x) * (0.75 + 0.45 * h.y));
    sand.height = 0.95;
    sand.rough = 0.7;
    sand.glow = hex(0xFFB640) * 0.16;
    // Its shadow makes the lines stand up.
    out.color *= 1.0 - 0.38 * smoothstep(3.0, 0.8, still) * fill(d + 1.6);
    out = over(out, sand, there * fill(grain - 0.40));

    // Springs from the corners to the frame.
    for (var i = 0; i < 4; i++) {
        let s = vec2f(f32(1 - 2 * (i & 1)), f32(1 - (i & 2)));
        let q = (v - s * (SHEET + vec2f(-4.0, -3.6))) * s;
        let along = dot(q, vec2f(0.70710678));
        let across = dot(q, vec2f(0.70710678, -0.70710678));
        out = over(out, ink(hex(0x05080A)), fill(length(q) - 2.1));
        out = over(out, plated(hex(0xF3F7FA), 0.95, 0.16), line(length(q) - 2.1, 0.7));
        let coil = abs(fract(along * 0.85 + across * 0.16) - 0.5) * 2.0;
        let wire = max(abs(across) - 1.5, abs(along - 4.0) - 4.4);
        out = over(out, plated(mix(hex(0x141C22), hex(0xF2F8FC), coil), 0.9, 0.18), fill(wire));
    }
    // Rivets below, away from the controls.
    for (var i = 0; i < 2; i++) {
        let s = p - vec2f(f32(2 * i - 1) * 66.0, 56.0);
        out = over(out, plated(hex(0xC2D2DB), 0.95, 0.2), fill(length(s) - 1.5));
    }

    let dark = hex(0x070D12);
    let rim = hex(0xCFE2EC);
    // The exciter, bolted to the middle of the sheet.
    let r = length(v);
    out.color *= mix(0.5, 1.0, smoothstep(14.0, 18.0, r));
    out = over(out, ink(dark), fill(r - 13.8));
    out = over(out, plated(rim, 0.95, 0.16), line(r - 13.8, 1.0));
    var ring = ink(hex(0x7FE8FF));
    ring.glow = hex(0x4FD8FF) * 0.8;
    out = over(out, ring, line(r - 12.6, 0.5));
    let tab = box(v - vec2f(0.0, 16.3), vec2f(8.0, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(rim, 0.9, 0.2), line(tab, 0.5));
    let halves = array(5.4, 9.8, 6.6, 5.6, 5.4);
    for (var i = 0; i < 5; i++) {
        out = knob_well(out, p - vec2f(-54.0 + 27.0 * f32(i), 23.0), 6.8, halves[i], dark, rim);
    }
    return out;
}
