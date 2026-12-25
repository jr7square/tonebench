// An empty concert hall, seen from the stalls. Gold leaf, red velvet, and a piano
// that waits in the light of the stage.

const FLOOR: f32 = -8.0;

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.24;
    out.height = 0.8;
    return out;
}

fn gold(light: f32) -> Ink {
    return foil(mix(hex(0x6E3C10), hex(0xFFD78A), clamp(light, 0.0, 1.0)));
}

// The opening of the stage: straight sides under a flat arch.
fn opening(p: vec2f, half: f32, spring: f32, rise: f32) -> f32 {
    let q = vec2f(p.x / half, min(p.y - spring, 0.0) / rise);
    let l = length(q);
    let arch = (l - 1.0) * mix(half, rise, abs(q.y) / max(l, 0.001));
    return select(abs(p.x) - half, arch, p.y < spring);
}

// Velvet in folds: brightness for a place across them.
fn fold(x: f32) -> f32 {
    let w = 0.5 + 0.5 * sin(x);
    return 0.18 + 0.75 * w * w + 0.14 * sin(2.0 * x + 1.0);
}

fn piano(p: vec2f) -> vec3f {
    // Distances: body, lid with its prop, legs and pedals.
    let body = max(box(p - vec2f(0.0, -5.6), vec2f(8.2, 1.15), 0.4), -(p.x + 8.4));
    let tail = p.x - 1.0;
    let lid_a = vec2f(-7.2, -6.9);
    let lid_b = vec2f(7.6, -13.4);
    // The lid is a wing: straight along the hinge, curved at the edge.
    let along = clamp((p.x - lid_a.x) / (lid_b.x - lid_a.x), 0.0, 1.0);
    let upper = mix(lid_a.y, lid_b.y, along) - 0.9 * sin(along * PI);
    let lower = mix(lid_a.y, lid_b.y, along) + 0.55 + 1.5 * along * along;
    let lid = max(max(upper - p.y, p.y - lower), max(lid_a.x - p.x, p.x - lid_b.x - 0.5));
    let prop = segment(p, vec2f(2.6, -6.6), vec2f(4.6, -11.4)) - 0.16;
    let leg = min(min(box(p - vec2f(-6.6, -2.4), vec2f(0.55, 2.3), 0.2), box(p - vec2f(6.2, -2.4), vec2f(0.5, 2.3), 0.2)), box(p - vec2f(1.4, -2.4), vec2f(0.45, 2.3), 0.2));
    let lyre = box(p - vec2f(-3.6, -2.7), vec2f(0.5, 1.9), 0.3);
    return vec3f(min(body, lid), min(prop, min(leg, lyre)), tail);
}

fn paint(p: vec2f) -> Ink {
    let m = vec2f(abs(p.x), p.y);
    let glow = exp(-length((p - vec2f(0.0, -20.0)) * vec2f(0.8, 1.0)) / 26.0);

    // Walls in dark crimson with a damask that repeats.
    let tile = vec2f(abs(fract(p.x / 7.0) - 0.5) * 7.0, (fract(p.y / 9.0 + 0.5 * floor(p.x / 7.0)) - 0.5) * 9.0);
    let leaf = min(abs(length(tile * vec2f(1.0, 0.62)) - 1.9), abs(length(tile - vec2f(0.0, 0.9)) - 0.8));
    var out = ink(hex(0x4A0F1A) * (0.45 + 1.4 * glow));
    out.color = mix(out.color, hex(0x8E2B2C) * (0.4 + 1.4 * glow), 0.55 * fill(leaf - 0.22));
    out.height = 0.3;

    // Ceiling: ribs of gold that fan out from the arch, with coffers between.
    let hub = p - vec2f(0.0, -22.0);
    let hr = length(hub * vec2f(0.72, 1.0));
    if hr > 31.0 && p.y < -44.0 {
        let beam = atan2(hub.x, -hub.y) / 0.17;
        let across = abs(beam - round(beam)) * 0.17 * hr;
        let ring = (hr - 31.0) / 4.6;
        let up = abs(ring - round(ring)) * 4.6;
        let edge = min(across, up);
        var coffer = ink(mix(hex(0x2B1024), hex(0x7A3A22), exp(-(hr - 31.0) / 7.0)));
        coffer.height = 0.25;
        out = over(out, coffer, 1.0);
        out = over(out, gold(0.35 + 0.5 * glow + 0.3 * smoothstep(0.8, 0.2, edge)), fill(edge - 0.55));
        let rose = length(vec2f((abs(beam - floor(beam) - 0.5)) * 0.17 * hr, (fract(ring) - 0.5) * 4.6));
        let petals = rose - 0.9 - 0.25 * cos(8.0 * atan2(fract(ring) - 0.5, beam - floor(beam) - 0.5));
        out = over(out, gold(0.75), fill(petals));
    }

    // Three tiers of boxes on either side.
    for (var i = 0; i < 3; i++) {
        let y = -39.0 + 15.0 * f32(i);
        // They bulge towards the middle, and the lower ones reach further.
        let q = m - vec2f(48.0 - 1.2 * f32(i), y);
        let room = max(box(q - vec2f(0.0, -4.6), vec2f(9.6, 4.8), 4.0), q.y);
        let deep = smoothstep(-9.0, 0.0, q.y);
        var dark = ink(mix(hex(0x1C060C), hex(0x5B1A1C), deep * 0.6 + 0.5 * exp(-length(q - vec2f(0.0, -5.0)) / 3.0)));
        dark.height = 0.15;
        out = over(out, dark, fill(room));
        let drape = max(room, 6.4 - abs(q.x) + 0.32 * (q.y + 6.0));
        out = over(out, ink(hex(0xB3202C) * fold(q.x * 3.1)), fill(drape));
        out = over(out, gold(0.7), line(room, 0.55));
        // The parapet: a curved band with panels and a rail.
        let sag = 0.018 * q.x * q.x;
        let band = max(abs(q.y - 2.2 + sag) - 2.3, abs(q.x) - 11.2);
        out.color *= mix(0.45, 1.0, smoothstep(0.0, 2.6, abs(q.y - 5.6 + sag) + 4.0 * step(11.2, abs(q.x)) + 3.0 * step(q.y, 4.4)));
        var cream = ink(mix(hex(0xE9C993), hex(0x7C4623), smoothstep(-4.0, 11.0, q.x)) * (0.55 + 0.6 * glow + 0.25));
        cream.height = 0.7;
        out = over(out, cream, fill(band));
        let unit = (fract(q.x / 5.6 + 0.5) - 0.5) * 5.6;
        let panel = box(vec2f(unit, q.y - 2.3 + sag), vec2f(2.1, 1.25), 0.5);
        out = over(out, ink(hex(0x8F1F27)), fill(max(panel, band + 0.3)));
        out = over(out, gold(0.85), line(panel, 0.32) * fill(band));
        out = over(out, gold(0.95), fill(max(min(abs(q.y + 0.1 + sag), abs(q.y - 4.5 + sag)) - 0.35, abs(q.x) - 11.4)));
        // Two small lamps on each.
        let lamp = length(vec2f(abs(q.x + 0.4) - 5.6, q.y - 0.4 + sag)) ;
        var bulb = ink(hex(0xFFF3CF));
        bulb.glow = hex(0xFFD082);
        bulb.height = 1.0;
        out.color += hex(0xFFB65C) * 0.75 * exp(-lamp / 1.5);
        out.glow += hex(0xFFB65C) * 0.45 * exp(-lamp / 1.9);
        out = over(out, bulb, fill(lamp - 0.62));
    }

    // The stage.
    let hole = opening(p, 26.0, -36.0, 14.5);
    let frame = max(hole - 5.4, p.y - FLOOR);
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, max(hole - 5.4, 0.0) + 5.0 * step(FLOOR, p.y)));
    if frame < 0.6 {
        // Gold mouldings around it: an egg-and-dart between two beads.
        let run = select(p.y, atan2(p.x, -(p.y + 36.0)) * 24.0, p.y < -36.0);
        let egg = length(vec2f((fract(run / 2.6) - 0.5) * 2.6, (hole - 2.7) * 1.0) * vec2f(1.15, 0.8)) - 0.95;
        let bead = length(vec2f((fract(run / 1.15) - 0.5) * 1.15, hole - 4.7)) - 0.42;
        let lit = 0.42 + 0.35 * glow + 0.25 * sin(hole * 1.9 + 0.6);
        out = over(out, gold(lit), fill(frame));
        out = over(out, gold(0.98), max(fill(egg), fill(bead)));
        out = over(out, ink(hex(0x4A230B)), line(egg - 0.25, 0.25) + line(hole - 1.2, 0.3) + line(hole - 4.0, 0.25));
    }
    let inside = max(hole, p.y - FLOOR);
    if inside < 0.6 {
        // Wooden shell behind the stage, in tall panels, lit from above.
        let x = p.x / 5.2;
        let seam = abs(x - round(x)) * 5.2;
        let grain = 0.8 + 0.35 * noise(vec2f(p.x * 2.4, p.y * 0.12));
        var wood = ink(mix(hex(0xF2B567), hex(0x8A4A1E), clamp(abs(p.x) / 26.0, 0.0, 1.0)) * grain);
        wood.color *= mix(0.55, 1.0, smoothstep(0.1, 0.6, seam)) * mix(0.62, 1.15, smoothstep(-52.0, -16.0, p.y));
        wood.height = 0.2;
        // Cones of light.
        for (var i = 0; i < 3; i++) {
            let from_ = vec2f(-11.0 + 11.0 * f32(i), -53.0);
            let q = p - from_;
            let aim = -0.40 * f32(i - 1) * 0.62;
            let off = abs(q.x - aim * q.y) - 0.13 * q.y;
            wood.color += hex(0xFFE2A0) * 0.17 * smoothstep(1.2, -3.0, off);
        }
        wood.glow = hex(0xFFC070) * 0.10;
        // Boards of the stage, and the pool of light on them.
        let depth = (p.y + 14.5) / 6.5;
        let boards = abs(fract(p.x / (3.0 + 3.0 * depth) + 0.5) - 0.5);
        var stage = ink(hex(0xC97F3C) * mix(0.75, 1.0, smoothstep(0.02, 0.08, boards)) * (0.45 + 1.1 * exp(-length((p - vec2f(0.0, -11.0)) * vec2f(0.9, 3.4)) / 12.0)));
        stage.rough = 0.15;
        stage.height = 0.3;
        wood = over(wood, stage, fill(-14.5 - p.y));
        // The piano, with its reflection.
        let at = p - vec2f(-0.6, -10.2);
        let image = piano(vec2f(at.x, -at.y * 1.25));
        wood.color *= 1.0 - 0.5 * fill(min(image.x, image.y)) * step(0.0, at.y);
        let shape = piano(at);
        var black = ink(mix(hex(0x1A1012), hex(0x050304), smoothstep(-13.0, 0.0, at.y)));
        black.rough = 0.08;
        black.height = 0.8;
        wood = over(wood, black, fill(min(shape.x, shape.y)));
        wood = over(wood, foil(hex(0xFFD48A)), line(shape.x + 0.1, 0.24) * step(at.y, -5.2));
        let keys = max(abs(at.x + 7.6) - 1.5, abs(at.y + 6.4) - 0.28);
        wood = over(wood, ink(hex(0xFFF7E4)), fill(keys));
        let stool = min(box(at - vec2f(-12.4, -3.6), vec2f(2.0, 0.5), 0.3), max(abs(abs(at.x + 12.4) - 1.4) - 0.2, abs(at.y + 1.8) - 1.8));
        wood = over(wood, black, fill(stool));

        // Velvet: gathered at the sides, in swags above.
        let hem = 17.0 + 5.5 * smoothstep(-44.0, -22.0, p.y) - 2.2 * smoothstep(-22.0, -12.0, p.y);
        let side = hem - m.x;
        let gather = m.x + 0.30 * m.x * sin((p.y + 22.0) * 0.045);
        var velvet = ink(hex(0xC4202E) * fold(gather * 2.7) * (0.55 + 0.75 * glow));
        velvet.rough = 0.7;
        velvet.height = 0.45 + 0.35 * sin(gather * 2.7);
        wood.color *= mix(0.55, 1.0, smoothstep(0.0, 2.5, side));
        wood = over(wood, velvet, fill(side));
        wood = over(wood, gold(0.9), line(side + 0.3, 0.55));
        wood = over(wood, gold(0.95), fill(max(abs(p.y + 22.4) - 0.7, side - 0.2)));
        let unit = (fract(p.x / 13.0 + 0.5) - 0.5) * 13.0;
        let swag = p.y + 44.2 + 0.085 * unit * unit;
        let drop_ = fold((p.y + 50.0 + 0.10 * unit * unit) * 2.3);
        var pelmet = ink(hex(0xC4202E) * drop_ * (0.6 + 0.6 * glow));
        pelmet.rough = 0.7;
        pelmet.height = 0.8;
        wood.color *= mix(0.5, 1.0, smoothstep(0.0, 2.5, swag));
        wood = over(wood, pelmet, fill(swag));
        let fringe = 0.6 + 0.4 * sin(p.x * 11.0);
        wood = over(wood, gold(fringe), fill(abs(swag + 0.2) - 0.75));
        out = over(out, wood, fill(inside));
    }
    // Edge of the stage, with footlights.
    let lip = box(p - vec2f(0.0, FLOOR + 1.1), vec2f(33.0, 1.4), 0.4);
    out = over(out, gold(0.35 + 0.5 * exp(-abs(p.x) / 20.0)), fill(lip));
    let foot = length(vec2f((fract(p.x / 4.0) - 0.5) * 4.0, p.y - FLOOR - 0.3));
    var spark = ink(hex(0xFFF0C4));
    spark.glow = hex(0xFFCE80);
    let row_ = step(abs(p.x), 28.0);
    out.color += hex(0xFFC070) * 0.5 * exp(-foot / 0.9) * row_;
    out = over(out, spark, fill(foot - 0.5) * row_);

    // Rows of seats, larger towards us.
    var dim = ink(hex(0x22070D));
    dim.height = 0.2;
    out = over(out, dim, fill(FLOOR + 2.6 - p.y));
    for (var i = 0; i < 6; i++) {
        let n = f32(i);
        let y = -1.0 + 3.1 * n + 0.42 * n * n;
        let wide = 4.0 + 0.95 * n;
        let bow = 0.0011 * p.x * p.x * (6.0 - n) * 0.5;
        let x = p.x / wide + 0.5 * step(0.5, fract(n * 0.5));
        let seat = vec2f((fract(x) - 0.5) * wide, p.y - y + bow);
        let tall = 1.9 + 0.55 * n;
        let back = box(seat - vec2f(0.0, tall), vec2f(0.44 * wide, tall), 0.30 * wide);
        out.color *= mix(0.4, 1.0, smoothstep(0.0, 1.5, max(back, 0.0) + 3.0 * step(seat.y, 0.0)));
        let sheen = exp(-max(-back, 0.0) / (0.5 + 0.12 * n)) * smoothstep(1.4 * tall, 0.0, seat.y);
        var cloth = ink(mix(hex(0x6E1019), hex(0xD8413F), sheen) * mix(1.0, 0.42, n / 5.0) * (0.75 + 0.35 * exp(-abs(p.x) / 30.0)));
        cloth.rough = 0.75;
        cloth.height = 0.4 + 0.08 * n;
        out = over(out, cloth, fill(max(back, seat.y - 2.0 * tall)));
        out = over(out, gold(0.75 - 0.08 * n), line(back + 0.05, 0.22) * step(seat.y, tall) * 0.8);
    }

    // The dark under the balcony we sit on, for the name.
    let rail = 33.4 - 0.0016 * p.x * p.x;
    out.color *= mix(0.4, 1.0, smoothstep(0.0, 3.0, rail - p.y));
    let fine = fbm(p * vec2f(0.08, 0.5), 4);
    var front = ink(mix(hex(0x4C101A), hex(0x220509), smoothstep(33.0, 62.0, p.y)) * (0.85 + 0.3 * fine));
    front.height = 0.5;
    out = over(out, front, fill(rail - p.y));
    out = over(out, gold(0.75 + 0.2 * cos(p.x * 0.05)), fill(abs(p.y - rail) - 0.75));
    out = over(out, gold(0.6), line(p.y - rail - 2.2, 0.25));

    let halves = array(9.9, 12.9, 10.7, 6.2);
    for (var i = 0; i < 4; i++) {
        let v = p - vec2f(-40.5 + 27.0 * f32(i), 13.5);
        let len = length(v);
        let label = box(v - vec2f(0.0, 12.0), vec2f(halves[i], 2.5), 2.5);
        let plate = min(len - 9.8, label);
        out.color *= mix(0.4, 1.0, smoothstep(0.0, 2.6, plate));
        var dark = ink(hex(0x26070D));
        dark.height = 0.7;
        out = over(out, dark, fill(plate));
        out = over(out, gold(0.95), line(plate, 0.6));
        let a = atan2(v.x, -v.y) / (PI / 6.0);
        let off = distance(v, len * vec2f(sin(round(a) * PI / 6.0), -cos(round(a) * PI / 6.0)));
        out = over(out, gold(1.0), fill(max(off, abs(len - 8.5)) - 0.38) * step(abs(round(a)), 5.1));
    }
    return out;
}
