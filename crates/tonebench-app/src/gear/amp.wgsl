// An amplifier head: power tubes glow behind a window in black covering.

fn tube(p: vec2f, half: f32, tall: f32, seed: f32, out_: Ink) -> Ink {
    // `p` is measured from the middle of the base, y up.
    var out = out_;
    let glass = box(p - vec2f(0.0, 6.0 + 0.5 * tall), vec2f(half, 0.5 * tall), half * 0.92);
    let halo = exp(-max(glass, 0.0) / 9.0);
    out.color += hex(0xFF7A20) * halo * 0.02;
    out.glow += hex(0xFF6410) * halo * 0.16;
    let x = p.x / half;
    let inside = fill(glass);
    var g = ink(hex(0x140A08) + hex(0x7A2C08) * 0.10 * (1.0 - x * x));
    g.glow = hex(0xFF5A0C) * 0.22 * (1.0 - x * x);
    g.rough = 0.1;
    // Plates: grey metal boxes with a seam and cooling holes.
    let q = p - vec2f(0.0, 6.0 + 0.46 * tall);
    let plate = box(q, vec2f(half * 0.62, tall * 0.29), 1.0);
    let round_ = sqrt(max(1.0 - pow(p.x / (half * 0.64), 2.0), 0.0));
    var metal = ink(mix(hex(0x2E2A2C), hex(0x9A8E88), 0.25 + 0.75 * round_ * smoothstep(1.1, -0.6, x)));
    let hole = length(vec2f(p.x - half * 0.30 * sign(p.x), (fract(q.y / 5.0) - 0.5) * 5.0)) - 0.75;
    metal.glow = hex(0xFF4808) * (0.05 + 0.9 * fill(hole) + 0.25 * exp(-abs(q.x) * 1.5));
    metal.color = mix(metal.color, hex(0xFF9A40), fill(hole) * 0.15);
    metal.color *= 1.0 - 0.6 * fill(hole);
    metal.color *= 1.0 - 0.6 * line(p.x, 0.3);
    g = over(g, metal, fill(plate));
    // Heater wires above and below the plates.
    let wire = min(abs(length(q - vec2f(0.0, tall * 0.31)) - half * 0.30),
        max(abs(abs(p.x) - half * 0.22), abs(q.y + tall * 0.35) - tall * 0.06));
    let hot = exp(-wire * 2.6);
    g.color += hex(0x8A6048) * fill(wire - 0.25) + hex(0xFF6A10) * hot * 0.03;
    g.glow += hex(0xFFA040) * fill(wire - 0.3) * 0.9 + hex(0xFF5A08) * hot * 0.6;
    // Silver getter in the dome.
    let dome = smoothstep(tall * 0.80, tall * 0.98, p.y - 6.0);
    g = over(g, ink(mix(hex(0x3A3E46), hex(0xC8D0DC), smoothstep(0.5, -0.7, x))), dome * 0.85);
    // Reflections on the glass.
    let shine = smoothstep(0.10, 0.0, abs(x + 0.62)) * smoothstep(0.0, 6.0, p.y - 8.0) * smoothstep(tall, tall * 0.8, p.y);
    g.color += vec3f(0.55, 0.60, 0.70) * shine * 0.55;
    g.color += vec3f(0.12, 0.25, 0.55) * smoothstep(0.12, 0.0, abs(x - 0.80));
    g.height = 0.5 + 0.35 * sqrt(max(1.0 - x * x, 0.0));
    out = over(out, g, inside);
    out = over(out, ink(hex(0x8A6A58)), line(glass + 0.2, 0.35) * 0.6);
    // Base with a brass ring.
    let foot = box(p - vec2f(0.0, 4.0), vec2f(half * 0.92, 4.0), 1.0);
    var base = ink(mix(hex(0x050505), hex(0x3A3432), pow(max(1.0 - abs(x + 0.35), 0.0), 2.0)));
    out = over(out, base, fill(foot));
    var brass = ink(hex(0xD8A650));
    brass.foil = 1.0;
    brass.rough = 0.25;
    return over(out, brass, fill(max(foot, abs(p.y - 6.8) - 0.6)));
}

fn paint(p: vec2f) -> Ink {
    let top = -HALF.y + 11.0;
    let bottom = HALF.y - 57.0;
    let middle = 0.5 * (top + bottom);
    let half = vec2f(HALF.x - 11.0, 0.5 * (bottom - top));
    let window = box(p - vec2f(0.0, middle), half, 6.0);

    // Bare covering outside.
    var out = ink(vec3f(0.0));
    out.cover = 0.0;

    // The chassis behind the tubes.
    let q = vec2f(p.x, bottom - 5.0 - p.y);
    let depth = smoothstep(0.0, 14.0, -window);
    var room = ink(mix(hex(0x050304), hex(0x1C0E0A), depth) * (0.7 + 0.6 * fbm(p * 0.08, 4)));
    let vent = box(vec2f((fract(p.x / 7.0) - 0.5) * 7.0, p.y - top - 13.0), vec2f(1.4, 7.0), 1.4);
    room.color *= 1.0 - 0.8 * fill(vent);
    room.color += hex(0x201410) * line(vent, 0.3) * 0.5;
    room.glow = hex(0xFF4A08) * 0.10 * exp(-pow((q.y - 20.0) / 22.0, 2.0)) * depth;
    // Two big tubes on each side, small ones between.
    let pitch = 27.0;
    let span = floor((HALF.x - 28.0) / pitch);
    let k = clamp(round(p.x / pitch), -span, span);
    for (var i = -1; i <= 1; i++) {
        let n = k + f32(i);
        if abs(n) > span {
            continue;
        }
        let big = abs(n) >= 2.0;
        let size = select(vec2f(6.4, 25.0), vec2f(10.0, 43.0), big);
        room = tube(vec2f(p.x - n * pitch, q.y), size.x, size.y, n, room);
    }
    // Polished rail they stand on.
    var rail = ink(hex(0xB8864A));
    rail.foil = 1.0;
    rail.rough = 0.3;
    room = over(room, rail, fill(abs(q.y + 0.6) - 0.9));
    room.color *= mix(1.0, 0.35, smoothstep(-0.8, -4.0, q.y));
    // Shadow of the frame on the glass, and a slanted reflection.
    room.color *= 0.25 + 0.75 * smoothstep(0.0, 7.0, -box(p - vec2f(2.0, middle + 3.0), half, 6.0));
    let slant = p.x + 0.55 * p.y;
    room.color += vec3f(0.030, 0.036, 0.05)
        * (smoothstep(0.4, -0.4, abs(slant + HALF.x * 0.45) - 13.0) + smoothstep(0.4, -0.4, abs(slant + HALF.x * 0.12) - 4.0));
    out = over(out, room, fill(window));

    // Gold frame with a dark groove.
    var gold = ink(hex(0xDDB062));
    gold.foil = 1.0;
    gold.rough = 0.22;
    gold.height = 0.5 + 0.5 * smoothstep(1.6, 0.0, abs(window));
    out = over(out, gold, fill(abs(window) - 1.5));
    out = over(out, ink(hex(0x030303)), line(window + 1.9, 0.6));

    // Metal corners.
    let c = HALF - abs(p);
    let guard = max(max(c.x, c.y) - 17.0, (c.x + c.y) - 23.0);
    let rivet = length(c - vec2f(8.0)) - 1.4;
    gold.height = 0.7 + 0.3 * smoothstep(0.2, -0.9, rivet);
    out = over(out, gold, fill(guard));
    out = over(out, ink(hex(0x050403)), line(rivet, 0.3) * fill(guard) * 0.8);
    out = over(out, ink(hex(0x050403)), line(guard, 0.35) * 0.8);
    return out;
}
