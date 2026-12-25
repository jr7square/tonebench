// A waterfall in a rain forest: it drops between mossy cliffs into a green pool, with
// tree ferns on both sides and a faint bow of light in the spray.

const LIP: f32 = -42.0;
const POOL: f32 = 17.0;

fn rock(p: vec2f, seed: f32) -> Ink {
    // Blocks of basalt, broken and set back from each other.
    let w = p + 3.0 * (vec2f(fbm(p * 0.13 + seed, 4), fbm(p * 0.13 + seed + 8.0, 4)) - 0.5);
    let c = cells(w * vec2f(0.17, 0.085) + seed);
    let edge = c.y - c.x;
    let next = cells((w + vec2f(0.8, 1.2)) * vec2f(0.17, 0.085) + seed);
    let facing = saturate(0.45 + 2.2 * (next.x - c.x));
    let grain = fbm(p * vec2f(0.9, 0.55) + seed, 5);
    var i = ink(mix(hex(0x0A1417), hex(0x5C716C), facing * (0.35 + 0.9 * grain)));
    i.color *= mix(0.35, 1.0, smoothstep(0.0, 0.16, edge));
    // Moss on what faces up.
    let moss = smoothstep(0.50, 0.68, fbm(p * vec2f(0.12, 0.16) + seed + 3.0, 5) + 0.25 * (facing - 0.5));
    let tufts = fbm(p * 1.9 + seed, 4);
    let green = mix(hex(0x0A2A14), hex(0x74A836), saturate(facing * 0.7 + 1.5 * (tufts - 0.45)));
    i.color = mix(i.color, green, moss);
    i.height = 0.25 + 0.4 * facing + 0.2 * grain * moss;
    i.rough = mix(0.45, 0.95, moss);
    return i;
}

// Hanging water: 0 to 1, and how bright a strand is.
fn strands(p: vec2f, speed: f32) -> f32 {
    let bend = 0.7 * (noise(vec2f(p.x * 0.3, p.y * 0.05)) - 0.5);
    let fine = fbm(vec2f((p.x + bend) * 1.7, p.y * 0.045 * speed), 5);
    let broad = fbm(vec2f((p.x + bend) * 0.5 + 9.0, p.y * 0.03 * speed), 3);
    return 0.55 * fine + 0.45 * broad;
}

// A frond of a tree fern, from `p` = 0 towards `angle`, hanging at its end.
fn frond(under: Ink, p: vec2f, angle: f32, long: f32, sag: f32, tone: f32) -> Ink {
    let q = rot(-angle) * p;
    let t = q.x / long;
    if t < 0.0 || t > 1.0 {
        return under;
    }
    let y = q.y - sag * long * t * t;
    let wide = long * 0.17 * pow(sin(PI * pow(t, 0.62)), 0.7) + 0.03;
    let along = t * long / 0.62 - abs(y) * 0.8;
    let leaf = abs(fract(along) - 0.5) * 2.0;
    let blade = max(abs(y) - wide * (0.85 + 0.15 * hash1(floor(along))), (leaf - 0.86 + 0.5 * abs(y) / wide) * 0.31);
    let d = min(blade, abs(y) - 0.13);
    let shade = saturate(0.55 - 0.35 * sign(y) + 0.35 * (0.5 - leaf) + 0.25 * t);
    var green = ink(mix(hex(0x082012), mix(hex(0x3F8A34), hex(0xC4E064), tone), shade * (0.5 + 0.5 * tone)));
    green.height = 0.85;
    green.rough = 0.55;
    var out = under;
    out.color *= mix(0.70, 1.0, smoothstep(0.0, 1.0, d + 0.25));
    return over(out, green, fill(d));
}

fn tree_fern(under: Ink, p: vec2f, size: f32, foot: f32, lean: f32, seed: f32, tone: f32) -> Ink {
    var out = under;
    // Stem.
    let stem = p.x - lean * p.y * p.y * 0.004;
    let scales = noise(vec2f(stem * 2.2, p.y * 1.5));
    var bark = ink(mix(hex(0x120D0A), hex(0x7A5836), saturate(0.5 - 0.35 * stem + 0.8 * (scales - 0.5))));
    bark.height = 0.6 + 0.2 * scales;
    bark.rough = 0.95;
    out = over(out, bark, fill(abs(stem) - 0.075 * size - 0.3 * scales) * step(0.0, p.y) * step(p.y, foot));
    for (var i = 0; i < 17; i++) {
        let f = f32(i);
        let h = hash22(vec2f(f, seed));
        // Fans out from below upwards, so that the upper ones lie on top.
        let side = select(-1.0, 1.0, i % 2 == 0);
        let up = f / 16.0;
        let angle = select(PI, 0.0, side > 0.0) - side * (-0.35 + 1.55 * up + 0.15 * (h.x - 0.5));
        out = frond(out, p, angle, size * (0.85 + 0.3 * h.y) * (1.0 - 0.15 * up), side * (0.42 - 0.12 * up), saturate(tone + 0.35 * (up - 0.5) + 0.2 * (h.y - 0.5)));
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    // Forest and sky above the lip.
    var out = ink(mix(hex(0xE4F6E4), hex(0x7FC0B4), smoothstep(-62.0, -36.0, p.y)));
    out.height = 0.05;
    for (var i = 0; i < 3; i++) {
        let f = f32(i);
        let top = -56.0 + 4.0 * f + 9.0 * (fbm(vec2f(p.x * (0.07 + 0.03 * f) + 7.0 * f, f), 5) - 0.5) + 0.006 * p.x * p.x * (f - 2.4);
        let leaves = fbm(p * (0.7 - 0.12 * f) + 11.0 * f, 5);
        var wood = ink(mix(hex(0x0C3A2C), hex(0x9CCB6A), saturate(1.9 * (leaves - 0.30))));
        wood.color = mix(wood.color, hex(0xBFE6D2), 0.60 - 0.30 * f);
        wood.height = 0.1 + 0.2 * leaves;
        wood.rough = 0.9;
        out = over(out, wood, fill(top - 1.4 * (leaves - 0.5) - p.y));
    }

    // The rock behind the water, then the cliffs beside it.
    let rough = fbm(vec2f(p.y * 0.10, 2.0), 4) - 0.5;
    let rough2 = fbm(vec2f(p.y * 0.10, 12.0), 4) - 0.5;
    let left = -12.0 - 0.045 * (p.y - LIP) + 5.0 * rough;
    let right = 11.0 + 0.055 * (p.y - LIP) + 5.0 * rough2;
    var back = rock(p, 5.0);
    back.color *= 0.55;
    out = over(out, back, fill(LIP - 1.0 - p.y));

    // The fall.
    let hang = p.y - LIP;
    let inside = max(left - 0.5 - p.x, p.x - right - 0.5);
    let strand = strands(p, 1.0);
    let thick = smoothstep(0.30, 0.52, strand + 0.10 * smoothstep(8.0, -6.0, inside + 6.0) - 0.0012 * hang);
    let side = saturate(0.5 + 0.035 * (p.x + 3.0));
    var water = ink(mix(hex(0x3F8F9C), hex(0xF6FFFC), smoothstep(0.36, 0.62, strand)));
    water.color *= mix(1.05, 0.80, side);
    water.color += 0.10 * smoothstep(5.0, 0.0, abs(hang - 1.0));
    water.height = 0.3 + 0.5 * strand;
    water.rough = 0.25;
    water.glow = hex(0xBFF6FF) * 0.05 * smoothstep(0.5, 0.65, strand);
    // Curved over the lip.
    let lip = LIP + 1.2 * noise(vec2f(p.x * 0.3, 1.0)) - 0.02 * (p.x + 1.0) * (p.x + 1.0) * 0.2;
    out = over(out, water, fill(inside) * fill(lip - p.y) * max(thick, 0.35 * smoothstep(20.0, 0.0, hang)));
    // A ledge splits it, and foam jumps from there.
    let ledge = -9.0 + 2.6 * noise(vec2f(p.x * 0.28, 4.0)) + 0.12 * p.x;
    let spill = p.y - ledge;
    let foam = fbm(p * vec2f(0.9, 0.7) + 3.0, 4);
    var white = ink(mix(hex(0xA6D6DA), hex(0xFFFFFF), foam));
    white.height = 0.7;
    white.rough = 0.8;
    let stone = smoothstep(0.52, 0.62, noise(vec2f(p.x * 0.24 + 5.0, 2.0))) * smoothstep(-0.3, 0.4, spill) * smoothstep(5.0 + 4.0 * foam, 2.0, spill);
    var wet = rock(p * 1.4, 31.0);
    wet.rough = 0.2;
    out = over(out, wet, stone * fill(inside + 1.0) * 0.92);
    out = over(out, white, fill(inside) * smoothstep(1.5, 0.0, abs(spill + 0.4) - 0.9 * foam) * 0.8);

    for (var s = -1; s <= 1; s += 2) {
        let edge = select(p.x - left, right - p.x, s > 0);
        var cliff = rock(p, select(17.0, 43.0, s > 0));
        cliff.color *= mix(1.15, 0.75, smoothstep(0.0, 34.0, edge * -1.0));
        cliff.color *= mix(0.6, 1.0, smoothstep(0.0, 3.0, -edge));
        let brow = LIP - 1.0 - 0.10 * abs(p.x) + 6.0 * (fbm(vec2f(p.x * 0.09, f32(s)), 4) - 0.5);
        out.color *= mix(0.55, 1.0, smoothstep(0.0, 3.0, max(edge, brow - p.y)));
        out = over(out, cliff, fill(max(edge, brow - p.y)));
        // Thin side falls over the rock.
        let x = select(-19.0, 20.5, s > 0) + 1.4 * sin(p.y * 0.13 + f32(s));
        let thread = abs(p.x - x) - 0.35 - 0.012 * max(p.y + 20.0, 0.0);
        let runs = smoothstep(0.38, 0.6, fbm(vec2f(p.x * 1.6, p.y * 0.10), 4));
        out = over(out, water, smoothstep(0.7, -0.4, thread) * runs * smoothstep(-24.0, -20.0, p.y) * 0.9);
    }

    // The pool, with rings that run away from the fall.
    let deep = p.y - POOL - 0.4 * sin(p.x * 0.2);
    if deep > -0.5 {
        let near = saturate(deep / 45.0);
        let q = vec2f((p.x + 1.0) * mix(0.75, 0.40, near), deep * 1.6);
        let r = length(q);
        let wave = fbm(vec2f(p.x * 0.09, deep * (0.95 - 0.5 * near)) + 0.3 * fbm(p * 0.15, 3), 5);
        let rings = 0.5 + 0.5 * sin(r * 0.95 - 5.0 * wave);
        var pool = ink(mix(hex(0x5CC4B4), hex(0x073A3E), smoothstep(0.0, 0.62, near + 0.35 * (wave - 0.5))));
        // Cliffs mirrored at the sides, the fall in the middle.
        let mirror_ = smoothstep(9.0, 26.0, abs(p.x + 4.0 * (wave - 0.5)));
        pool.color = mix(pool.color, hex(0x0D3A24) * (0.7 + 0.9 * wave), 0.65 * mirror_ * (1.0 - 0.5 * near));
        pool.color += hex(0xDFFFF6) * 0.40 * smoothstep(0.60, 1.0, rings * (0.5 + wave)) * exp(-r * 0.045);
        pool.rough = 0.1;
        pool.height = 0.15 + 0.2 * rings * exp(-r * 0.03);
        out = over(out, pool, smoothstep(-0.3, 0.5, deep));
        // Foam under the fall.
        let boil = exp(-length(vec2f((p.x + 1.0) * 0.085, deep * 0.26)) * 1.4);
        out = over(out, white, smoothstep(0.35, 0.75, boil + 0.7 * (foam - 0.5)));
    }
    // Boulders on the shore.
    let stones = array(vec4f(-33.0, 20.0, 9.0, 5.5), vec4f(-20.0, 18.5, 5.0, 3.0), vec4f(24.0, 18.5, 5.5, 3.4), vec4f(37.0, 21.0, 9.5, 6.0));
    for (var i = 0; i < 4; i++) {
        let c = stones[i];
        let q = (p - c.xy) / c.zw + 0.30 * (vec2f(fbm(p * 0.22 + f32(i), 3), fbm(p * 0.22 + 9.0, 3)) - 0.5);
        let d = (length(q) - 1.0) * c.w;
        let flat_ = max(d, p.y - c.y - 0.55 * c.w);
        out.color *= mix(0.5, 1.0, smoothstep(0.0, 2.2, max(length(q * vec2f(1.0, 0.8)) - 1.0, 0.0) * c.w));
        var b = rock(p * 0.9, 60.0 + f32(i));
        b.color *= 0.35 + 1.0 * saturate(0.5 - 0.75 * q.y - 0.2 * q.x);
        b.height = 0.6 + 0.2 * saturate(-q.y);
        out = over(out, b, fill(flat_));
    }

    // Spray, and a faint bow in it.
    let puff = fbm(p * 0.09 + 0.6 * fbm(p * 0.17, 3), 5);
    let spray = exp(-length((p - vec2f(0.0, POOL - 1.0)) * vec2f(0.075, 0.105))) * (0.35 + 1.3 * puff);
    out.color = mix(out.color, hex(0xE6F8F4), saturate(spray * 0.95 - 0.10));
    let bow = length((p - vec2f(-2.0, 27.0)) * vec2f(1.0, 1.05)) - 25.0;
    if abs(bow) < 2.4 {
        let hue = bow / 4.8 + 0.5;
        let band = saturate(vec3f(1.6 - abs(hue - 1.0) * 3.0, 1.35 - abs(hue - 0.55) * 3.2, 1.6 - abs(hue - 0.12) * 3.4));
        out.color += band * 0.16 * smoothstep(2.4, 1.0, abs(bow)) * smoothstep(20.0, 4.0, p.y) * smoothstep(-26.0, -6.0, p.x) * (0.5 + puff);
    }
    // Sun from the upper left.
    let ray = fbm(vec2f(atan2(p.x + 60.0, p.y + 95.0) * 11.0, 1.0), 3);
    out.color += hex(0xF4FFD0) * 0.16 * smoothstep(0.45, 0.75, ray) * smoothstep(30.0, -40.0, p.y);

    out = tree_fern(out, p - vec2f(-36.0, 1.0), 15.0, 22.0, 1.0, 4.0, 0.62);
    out = tree_fern(out, p - vec2f(39.5, 10.0), 12.0, 14.5, -1.0, 9.0, 0.55);
    // Ferns in the corners, close to us.
    out = tree_fern(out, p - vec2f(-46.0, 60.0), 19.0, 0.0, 0.0, 14.0, 0.25);
    out = tree_fern(out, p - vec2f(47.0, 61.0), 18.0, 0.0, 0.0, 19.0, 0.25);

    // A quiet place for the name.
    let name = box(p - vec2f(0.0, 30.2), vec2f(33.0, 5.5), 5.5);
    let quiet = 1.0 - smoothstep(-3.5, 6.0, name);
    out.color = mix(out.color, hex(0x052A2E), 0.78 * quiet);
    out.height = mix(out.height, 0.12, quiet);

    // Wet stones around the controls.
    let places = array(vec4f(-29.0, -28.5, 10.0, 6.8), vec4f(29.0, -40.5, 7.5, 11.5), vec4f(31.0, -8.5, 7.5, 6.8));
    for (var i = 0; i < 3; i++) {
        let c = places[i];
        let q = p - c.xy;
        let r = length(q);
        let label = box(q - vec2f(0.0, c.z + 4.8), vec2f(c.w, 2.5), 2.5);
        let d = min(r - c.z - 2.9, label);
        out.color *= mix(0.40, 1.0, smoothstep(0.0, 3.4, min(length(q - vec2f(0.8, 1.6)) - c.z - 2.9, box(q - vec2f(0.6, c.z + 6.0), vec2f(c.w, 2.5), 2.5))));
        var slate = ink(mix(hex(0x0C2A2E), hex(0x1F5256), fbm(p * vec2f(0.4, 0.9) + 20.0, 4)));
        slate.height = 0.7;
        slate.rough = 0.2;
        out = over(out, slate, fill(d));
        var rim = ink(hex(0xBFEDE4));
        rim.foil = 0.9;
        rim.rough = 0.2;
        rim.height = 0.85;
        out = over(out, rim, line(d, 0.45));
        let turn = atan2(q.x, -q.y) / (PI / 6.0);
        let off = abs(turn - round(turn)) * (PI / 6.0) * r;
        // Drops for marks.
        out = over(out, rim, fill(length(vec2f(off, r - c.z - 1.5)) - 0.36) * step(abs(round(turn)), 5.1));
    }
    return out;
}
