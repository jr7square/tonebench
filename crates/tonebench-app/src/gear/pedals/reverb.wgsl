// One pointed arch behind the other, each further away and nearer the light.

const FLOOR: f32 = 20.0;

// Distance to a pointed arch standing on y = base.
fn arch(p: vec2f, half: f32, spring: f32, base: f32) -> f32 {
    let q = vec2f(abs(p.x), p.y);
    if q.y > spring {
        return max(q.x - half, q.y - base);
    }
    // Two circles, each centred on the opposite side.
    let r = half * 1.75;
    return distance(q, vec2f(half - r, spring)) - r;
}

fn paint(p: vec2f) -> Ink {
    // Outside: stars over deep blue enamel.
    var out = ink(mix(hex(0x0B0E2C), hex(0x1D2560), smoothstep(-60.0, 60.0, p.y)) * (0.75 + 0.5 * fbm(p * 0.05, 5)));
    let c = floor(p / 5.0);
    let h = hash22(c + 3.0);
    let star = distance(p / 5.0, c + 0.15 + 0.7 * h) * 5.0;
    let size = 0.10 + 0.25 * h.x * h.x;
    out.color += vec3f(0.8, 0.75, 0.6) * fill(star - size) * step(0.35, h.y);

    let light = vec2f(0.0, -4.0);
    for (var i = 0; i < 9; i++) {
        let depth = pow(0.735, f32(i));
        // All arches shrink towards the light.
        let q = (p - light) / depth;
        let half = 27.0;
        let d = arch(q, half, -6.0, 900.0) * depth;
        let near = f32(i) / 8.0;
        if i == 0 {
            let wide = arch(q, half + 3.4, -6.0, 900.0);
            var stone = ink(hex(0xC79C4C) * 0.9);
            stone.foil = 1.0;
            stone.rough = 0.26;
            stone.height = 0.75 + 0.2 * smoothstep(1.7, 0.0, abs(wide + 1.7));
            out = over(out, stone, fill(wide));
            out = over(out, ink(hex(0x05060F)), line(wide + 1.7, 0.45));
        }
        // Everything within this arch is a bay further on.
        let glow = pow(near, 1.6);
        let deep = mix(hex(0x0A0D2B), hex(0x4C6FE0), glow);
        var wall = ink(deep * (0.55 + 0.6 * fbm(q * 0.16 + f32(i) * 7.0, 5)));
        // Stone courses on the walls.
        let course = abs(fract(q.y / 6.0) - 0.5) * 6.0;
        wall.color *= 1.0 - 0.35 * fill(0.18 - (3.0 - course)) ;
        wall.height = 0.55 - 0.5 * near;
        wall.glow = mix(hex(0x10208A), hex(0x9CC4FF), near) * pow(near, 2.0) * 0.5;
        out = over(out, wall, fill(d));
        // Shadow the arch in front throws on it.
        let inner = smoothstep(5.0 * depth, 0.0, -d) * fill(d);
        out.color *= 1.0 - 0.7 * inner;
        out.glow *= 1.0 - 0.5 * inner;
        // Ribs: a bright edge facing the light.
        var rib = ink(mix(hex(0x7A5A2A), hex(0xFFF0C8), pow(near, 0.8)));
        rib.foil = 0.8 * (1.0 - near);
        rib.rough = 0.25;
        rib.height = 0.8;
        rib.glow = mix(hex(0x203A9A), hex(0xDDEBFF), near) * near * 0.75;
        out = over(out, rib, line(d + 1.1 * depth, 1.1 * depth));
        out = over(out, rib, line(d + 3.2 * depth, 0.45 * depth) * 0.8);
    }
    // The light itself, and its rays.
    let v = p - light;
    let r = length(v);
    let inside = fill(arch(v, 27.0, -6.0, 900.0));
    let rays = pow(fbm(vec2f(atan2(v.x, -v.y) * 5.0, 3.0), 3), 2.0);
    let burst = exp(-r / 5.5) * 1.3 + 0.42 * exp(-r / 15.0) * rays * 2.0;
    out.color += vec3f(0.75, 0.86, 1.0) * burst * 0.6 * inside;
    out.glow += vec3f(0.55, 0.75, 1.0) * burst * inside;

    // Its reflection along polished tiles.
    if p.y > FLOOR {
        let depth = 14.0 / (p.y - light.y);
        let tile = vec2f(p.x * depth, 60.0 * depth);
        let checks = step(0.5, fract(0.5 * (floor(tile.x / 2.2 + 0.5) + floor(tile.y / 3.0))));
        var ground = ink(mix(hex(0x080A1C), hex(0x2A3570), checks) * (0.6 + 0.5 * fbm(p * 0.2, 4)));
        ground.rough = 0.15;
        let path = exp(-abs(p.x) / (3.0 + 0.30 * (p.y - FLOOR))) * (0.5 + 0.7 * fbm(vec2f(p.x * 0.1, p.y * 0.9), 4));
        ground.color += hex(0x7FA4FF) * path * 0.5;
        ground.glow = hex(0x6A96FF) * path * 0.6 * smoothstep(62.0, 20.0, p.y);
        out = over(out, ground, inside * smoothstep(0.0, 1.5, p.y - FLOOR));
        out.color *= mix(1.0, 0.22, inside * smoothstep(14.0, 4.0, abs(p.y - 25.5)));
        out.glow *= mix(1.0, 0.0, inside * smoothstep(12.0, 5.0, abs(p.y - 25.5)));
    }

    // Scale marks.
    let knobs = array(vec3f(-45.0, -38.5, 10.0), vec3f(45.0, -38.5, 10.0), vec3f(-45.0, -9.5, 7.5),
        vec3f(45.0, -9.5, 7.5), vec3f(-45.0, 16.5, 7.5), vec3f(45.0, 16.5, 7.5), vec3f(45.0, 41.5, 7.5));
    for (var i = 0; i < 7; i++) {
        let q = p - knobs[i].xy;
        let a = atan2(q.x, -q.y) / (PI / 6.0);
        let near = round(a);
        let off = abs(a - near) * (PI / 6.0) * length(q);
        var gold = ink(hex(0xE8C98A));
        gold.foil = 1.0;
        gold.rough = 0.2;
        gold.height = 0.8;
        out = over(out, gold, fill(max(off - 0.2, abs(length(q) - knobs[i].z - 1.9) - 0.6)) * step(abs(near), 5.1));
    }
    return out;
}
