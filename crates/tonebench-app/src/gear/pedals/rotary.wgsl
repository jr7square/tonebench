// A night exposed for hours: the stars draw circles around the pole, where the main
// knob is. Mountains stand below, and a lake gives it all back.

const HUB: vec2f = vec2f(0.0, -19.5);
const SHORE: f32 = 34.0;

// The light of the sky at `p`, with the trails.
fn sky(p: vec2f) -> vec3f {
    let v = p - HUB;
    let r = length(v);
    let a = atan2(v.y, v.x) / TAU;
    // Dusk is left above the mountains.
    let low = smoothstep(-62.0, 30.0, p.y);
    var out = mix(hex(0x040B24), hex(0x0D3C78), low);
    out = mix(out, hex(0x2C9AC4), pow(low, 4.0) * 0.85);
    out += hex(0x1C4C9C) * 0.45 * exp(-r / 26.0);
    // The Milky Way has turned too, into broad soft bands.
    out *= 0.72 + 0.5 * fbm(vec2f(r * 0.10, 3.0), 3);
    // Rings of trails, thin and thick ones, each with a few stars.
    for (var k = 0; k < 3; k++) {
        let pitch = array(1.15, 1.9, 4.3)[k];
        let i = floor(r / pitch + 0.37 * f32(k));
        let seed = i * 7.13 + f32(k) * 91.7;
        let middle = (i + 0.5 - 0.37 * f32(k)) * pitch + (hash1(seed) - 0.5) * 0.4 * pitch;
        let count = 2.0 + floor(hash1(seed + 1.0) * 3.0) + floor(r / 45.0);
        let turn = (a + hash1(seed + 2.0)) * count;
        let along = fract(turn);
        let star = seed + 13.0 * (floor(turn) - count * floor(floor(turn) / count));
        // All were exposed for equally long.
        let long = 0.15 * count * (0.75 + 0.5 * hash1(star + 3.0));
        let ends = smoothstep(0.0, 0.02, along) * smoothstep(long, long - 0.02, along);
        let bright = pow(hash1(star + 4.0), 2.2) * array(0.95, 1.25, 1.5)[k];
        let wide = array(0.20, 0.30, 0.42)[k] * (0.7 + 0.6 * hash1(star + 5.0));
        let d = abs(r - middle);
        let core = fill(d - wide) + 0.22 * exp(-d * d / (wide * wide * 9.0));
        let hue = hash1(star + 6.0);
        var tint = mix(hex(0x4FB4FF), hex(0xE9F6FF), smoothstep(0.15, 0.75, hue));
        tint = mix(tint, hex(0xB9A8FF), smoothstep(0.86, 0.9, hue));
        // Each fades towards where it began.
        out += tint * bright * core * ends * (0.35 + 0.65 * along / long);
    }
    return out;
}

// Height of a chain of mountains at `x`.
fn peaks(x: f32, seed: f32, size: f32) -> f32 {
    return size * (ridged(vec2f(x * 0.021 + seed, seed), 5) - 0.35);
}

// The view above the shore.
fn view(p: vec2f) -> vec3f {
    var out = sky(p);
    // Three chains, bluer the farther away.
    for (var k = 0; k < 3; k++) {
        let f = f32(k);
        let foot = array(26.0, 30.0, 34.0)[k];
        let seed = array(5.1, 8.35, 14.2)[k];
        let sides = 0.55 + 0.75 * smoothstep(12.0, 62.0, abs(p.x));
        let top = foot - peaks(p.x, seed, array(40.0, 29.0, 16.0)[k]) * sides;
        let d = p.y - top;
        let slope = peaks(p.x + 0.8, seed, 30.0) - peaks(p.x - 0.8, seed, 30.0);
        let rock = fbm(vec2f(p.x * 0.22 + d * 0.16 * sign(slope), d * 0.10 + seed), 5);
        var stone = mix(array(hex(0x1D5A92), hex(0x0F3866), hex(0x061C3A))[k],
            array(hex(0x3F8FC4), hex(0x1F5C96), hex(0x0B2C54))[k], smoothstep(0.35, 0.65, rock));
        // Snow, on the side that the sky lights.
        let snow = smoothstep(0.42, 0.55, rock + 0.12 * sign(slope)) * smoothstep(13.0 - 3.0 * f, 0.0, d);
        stone = mix(stone, array(hex(0xA9DCF5), hex(0x86C2EA), hex(0x3C78AC))[k], snow * array(0.9, 0.85, 0.4)[k]);
        // Mist at its foot.
        stone = mix(stone, hex(0x3FA3CC), 0.45 * smoothstep(foot - 9.0, foot + 3.0, p.y) * (1.0 - 0.4 * f));
        out = mix(out, stone, fill(-d));
    }
    // Firs along the shore.
    for (var k = 0; k < 2; k++) {
        let pitch = array(3.1, 4.3)[k];
        let i = floor(p.x / pitch);
        for (var j = -1.0; j < 1.5; j += 1.0) {
            let n = i + j;
            let seed = n * 3.3 + 50.0 * f32(k);
            let at = (n + 0.5 + 0.5 * (hash1(seed) - 0.5)) * pitch;
            let tall = (3.0 + 7.0 * hash1(seed + 1.0)) * (0.35 + 0.85 * smoothstep(10.0, 60.0, abs(at)));
            let up = (SHORE - p.y) / tall;
            let bough = 0.72 + 0.28 * fract(up * 5.0 + 0.2);
            let half = 0.24 * tall * (1.0 - up) * bough;
            out = mix(out, array(hex(0x06203C), hex(0x020C1C))[k], fill(max(abs(p.x - at) - half, -up * tall)) * step(up, 1.0));
        }
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    let v = p - HUB;
    let r = length(v);
    var color: vec3f;
    if p.y < SHORE {
        color = view(p);
    } else {
        // Ripples get wider towards the viewer.
        let near = (p.y - SHORE) / (HALF.y - SHORE);
        let wave = noise(vec2f(p.x * 0.10, p.y * mix(3.4, 1.3, near))) - 0.5;
        let fine = noise(vec2f(p.x * 0.35 + 9.0, p.y * 4.0)) - 0.5;
        let from_ = vec2f(p.x + (6.0 * wave + 2.0 * fine) * (0.3 + near), SHORE - (p.y - SHORE) * 1.55 + 3.0 * wave * near);
        color = view(from_) * mix(0.75, 0.42, near) + hex(0x0A3560) * 0.35;
        color += hex(0x8FD6FF) * 0.35 * smoothstep(0.30, 0.45, wave + 0.35 * fine) * (0.3 + near);
        // Deep and calm behind the name.
        let calm = smoothstep(9.0, -7.0, box(p - vec2f(-28.0, 46.5), vec2f(32.0, 8.0), 6.0));
        color = mix(color, hex(0x05193A) + 0.12 * color, 0.86 * calm);
        color = mix(color, hex(0xA6E4FF), 0.5 * line(p.y - SHORE - 0.3, 0.5));
    }
    var out = ink(color);
    out.rough = 0.16;
    out.glow = max(color - 0.10, vec3f(0.0)) * 0.42;

    let dark = hex(0x041024);
    let silver = hex(0xCFE4F4);
    // Around the pole a dial of brushed steel.
    let dial = r - 20.5;
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 5.0, dial));
    out.glow *= mix(0.3, 1.0, smoothstep(0.0, 5.0, dial));
    let lip = (r - 19.0) / 1.5;
    let light = dot(v / max(r, 0.01), vec2f(-0.45, -0.89)) * lip;
    out = over(out, plated(mix(hex(0x24507C), hex(0xF2FAFF), smoothstep(-0.6, 0.7, light)), 0.6 + 0.4 * sqrt(max(1.0 - lip * lip, 0.0)), 0.15), fill(dial));
    out = knob_well(out, v, 13.0, 7.4, dark, silver);
    let knobs = array(vec3f(-55.0, -33.0, 6.6), vec3f(-55.0, -6.0, 6.6), vec3f(55.0, -46.5, 7.8), vec3f(55.0, -19.5, 7.6), vec3f(55.0, 7.5, 5.4));
    for (var i = 0; i < 5; i++) {
        out = knob_well(out, p - knobs[i].xy, 6.6, knobs[i].z, dark, silver);
    }
    // A fine frame.
    out = over(out, plated(silver, 0.85, 0.2), line(box(p, HALF - 2.6, 7.6), 0.5));
    return out;
}
