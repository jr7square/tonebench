// A stairwell seen from the top floor. Every turn is a copy of the one above it,
// smaller and nearer the light, so everything lies on one logarithmic spiral.

const EYE: vec2f = vec2f(0.0, -16.5);
// How much smaller each floor is.
const FLOOR: f32 = 1.72;
const STEPS: f32 = 26.0;

fn paint(p: vec2f) -> Ink {
    let v = p - EYE;
    let r = max(length(v), 0.5);
    let a = atan2(v.y, v.x);
    // Counts floors: 0 at the eye, more towards the viewer.
    let down = log(r / 14.6) / log(FLOOR);
    let spiral = down - a / TAU;
    let level = floor(spiral);
    // Across the flight, from the handrail to the wall.
    let u = spiral - level;
    // How far up this place is, without the jump at the seam.
    let near = clamp(down / 3.0, 0.0, 1.0);
    let scale = r * log(FLOOR);

    let walk = a * STEPS / TAU + 0.55 * u;
    let id = floor(walk);
    let s = walk - id;
    let veins = fbm(v * (3.2 / pow(r, 0.72)) + level * 7.0, 5);

    // Marble treads: each is lit along its nose and dark at the riser above.
    let stone = mix(hex(0xB98F78), hex(0xFFF0DA), smoothstep(0.25, 0.75, veins));
    let tread = mix(0.20, 1.0, smoothstep(0.0, 0.8, s)) * mix(1.0, 0.08, smoothstep(0.86, 0.97, s));
    // Daylight from a window above, on one side of the well.
    let day = 0.32 + 0.80 * smoothstep(-0.7, 1.0, cos(a + 2.25));
    var out = ink(stone * tread * day * mix(0.42, 1.0, near));
    out.height = 0.30 + 0.45 * s;
    out.rough = 0.24;
    // Lamplight from the bottom reaches the risers.
    let warm = exp(-max(r - 14.0, 0.0) / 17.0);
    out.color += hex(0xFF9A3C) * warm * (0.25 + 0.55 * s);
    out.glow = hex(0xFF8A2C) * warm * (0.18 + 0.5 * s) + hex(0xFFB070) * 0.05 * tread;
    // A runner of midnight blue carpet, edged with gold thread.
    let carpet = abs(u - 0.56) - 0.115;
    var cloth = ink(mix(hex(0x07102E), hex(0x1F4C9C), tread) * day * (0.75 + 0.5 * noise(v * 3.0)) * mix(0.6, 1.0, near));
    cloth.rough = 0.8;
    cloth.height = 0.35 + 0.45 * s;
    cloth.glow = hex(0xFF5A20) * warm * 0.25;
    out = over(out, cloth, fill(carpet * scale));
    out = over(out, plated(hex(0xE9BE74) * (0.4 + 0.6 * tread), 0.6, 0.3), fill((abs(carpet + 0.022) - 0.008) * scale));

    // Shade of the flight above, along the wall.
    let under = smoothstep(0.70, 0.98, u);
    out.color *= 1.0 - 0.88 * under;
    out.glow *= 1.0 - 0.8 * under;
    // Balusters stand between the well and the treads.
    let post = a * STEPS * 2.0 / TAU;
    let gap = abs(post - floor(post) - 0.5) / (STEPS * 2.0) * TAU * r;
    let railing = step(0.085, u) * step(u, 0.27);
    out.color *= mix(1.0, 0.45, smoothstep(0.30, 0.22, u));
    var iron = plated(hex(0x3A2A22) + hex(0xE0A050) * warm, 0.7, 0.3);
    out = over(out, iron, railing * fill(gap - 0.16 - 0.010 * r));
    // The handrail: a round bar of polished brass.
    let bar = (u - 0.055) / 0.055;
    let up = bar * dot(normalize(v), vec2f(-0.45, -0.89));
    var rail = plated(mix(hex(0x6A3A14), hex(0xFFE2A4), smoothstep(-0.5, 0.75, up)) * mix(0.75, 1.0, near), sqrt(max(1.0 - bar * bar, 0.0)), 0.16);
    rail.glow = hex(0xFFA040) * warm * 0.5;
    out = over(out, rail, fill((abs(bar) - 1.0) * 0.055 * scale));
    out = over(out, ink(hex(0x0C0508)), fill((abs(u - 0.120) - 0.007) * scale));

    // The hall at the bottom, where the light is.
    let hall = r - 16.2;
    var bottom = ink(hex(0xFFD090));
    bottom.glow = mix(hex(0xFF7A1C), hex(0xFFE9B8), smoothstep(18.0, 12.0, r));
    out = over(out, bottom, fill(hall));
    out = over(out, plated(hex(0xF2CE8A), 0.9, 0.16), line(hall, 1.1));
    out = over(out, ink(hex(0x140A0C)), fill(r - 13.6));

    // Everything sinks into the dark behind the name and the controls.
    let calm = smoothstep(12.0, 21.0, p.y);
    out.color *= mix(1.0, 0.16, calm);
    out.glow *= mix(1.0, 0.22, calm);
    out.height = mix(out.height, 0.4, calm);

    let dark = hex(0x120A10);
    let gold = hex(0xEBC27C);
    // The big knob's name.
    let tab = box(v - vec2f(0.0, 16.8), vec2f(6.6, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(gold, 0.9, 0.2), line(tab, 0.5));
    let knobs = array(vec3f(-47.0, -42.5, 11.4), vec3f(47.0, -42.5, 9.2), vec3f(-49.0, 38.5, 6.6), vec3f(-25.0, 38.5, 8.8), vec3f(-1.0, 38.5, 5.4));
    for (var i = 0; i < 5; i++) {
        out = knob_well(out, p - knobs[i].xy, 6.8, knobs[i].z, dark, gold);
    }
    return out;
}
