// A limestone cave with a skylight. Drops gather at the tips of the stalactites
// and fall, one by one, into rings on a clear pool.

const WATER: f32 = -9.0;
const SKYLIGHT: vec2f = vec2f(17.0, -58.0);

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.2;
    out.height = 0.85;
    return out;
}

// How much of the skylight reaches a place.
fn sunlit(p: vec2f) -> f32 {
    let w = p - SKYLIGHT;
    // The beam leans to the left and widens on its way down.
    let along = w.y + 5.0;
    let across = w.x + 0.30 * along;
    let half = 8.0 + 0.16 * along;
    return smoothstep(half, half * 0.25, abs(across)) * step(0.0, along);
}

fn shade(under: Ink, d: f32, reach: f32, depth: f32) -> Ink {
    var out = under;
    out.color *= mix(depth, 1.0, smoothstep(0.0, reach, d));
    return out;
}

fn lime(tone: f32) -> vec3f {
    let deep = mix(hex(0x6B4530), hex(0xC8925A), smoothstep(0.0, 0.5, tone));
    return mix(deep, hex(0xFFEBC6), smoothstep(0.45, 1.0, tone));
}

// A stalactite: where it hangs, how long and how wide it is. Points up if `long` is
// negative.
fn stone(under: Ink, p: vec2f, at: vec2f, long: f32, wide: f32, near: f32) -> Ink {
    let t = (p.y - at.y) / long;
    if t < -0.12 || t > 1.05 {
        return under;
    }
    let k = clamp(1.0 - t, 0.0, 1.15);
    // It grew in rings, one over the other, and never quite straight.
    let ring = 0.055 * sin(t * abs(long) * 1.15 + 6.0 * noise(vec2f(at.x, t * 5.0)));
    let half = wide * (0.13 + 0.45 * k * k + 0.36 * k + 0.75 * pow(k, 9.0)) * (1.0 + ring) - 0.35 * smoothstep(0.9, 1.05, t) * wide;
    let bend = 0.5 * wide * (noise(vec2f(at.x * 3.1, t * 2.4)) - 0.5) * (1.0 - k);
    let x = p.x - at.x - bend;
    let across = x / max(half, 0.05);
    let d = max((abs(x) - half) * 0.95, (t - 1.03) * abs(long));
    // Its root melts into the rock it grew from.
    let grown = smoothstep(-0.06, 0.26, t);
    let gap = max(abs(x + 0.7) - half, (t - 1.0) * abs(long));
    var out = shade(under, max(gap, 0.0), 2.4, 1.0 - 0.42 * grown);
    let body = sqrt(max(1.0 - across * across, 0.0));
    let light = 0.24 + 0.46 * body + 0.34 * across * sign(SKYLIGHT.x - at.x + 0.01);
    let bands = 0.10 * sin(t * abs(long) * 1.15 + 6.0 * noise(vec2f(at.x, t * 5.0)) + 0.9);
    let grain = 0.16 * (fbm(vec2f(p.x * 1.5, p.y * 0.5) + at, 4) - 0.5);
    var rock = ink(lime(light + bands + grain));
    rock.color = mix(rock.color, hex(0x7FA39C), 0.55 * (1.0 - near));
    rock.color *= mix(0.86, 1.14, near) * (0.86 + 0.45 * sunlit(p));
    rock.height = 0.35 + 0.5 * body * near;
    rock.rough = 0.35;
    out = over(out, rock, fill(d) * grown);
    // Wet along one side.
    let wet = max(abs(across - 0.38 * sign(SKYLIGHT.x - at.x + 0.01)) - 0.10 - 0.08 * noise(vec2f(at.x, p.y * 0.5)), d + 0.12);
    return over(out, ink(hex(0xFFFDF0)), 0.32 * near * grown * fill(wet * max(half, 0.1)));
}

fn above(p: vec2f) -> Ink {
    // The far wall, in shade: curtains of flowstone, hanging tier under tier.
    let sway = 2.2 * noise(vec2f(p.x * 0.07, p.y * 0.05)) + 0.8 * noise(p * 0.16);
    var fold = 0.0;
    var slope = 0.0;
    for (var i = 0; i < 2; i++) {
        let u = p.x * (0.36 + 0.31 * f32(i)) + sway * (1.0 + f32(i));
        let weight = 0.65 - 0.3 * f32(i);
        fold += weight * abs(sin(u));
        slope += weight * cos(u) * sign(sin(u));
    }
    let hem = p.y + 3.2 * fold + 5.0 * noise(vec2f(p.x * 0.06, 2.0));
    let tier = fract(hem / 13.0);
    let tone = 0.12 + 0.42 * fold + 0.16 * slope * sign(p.x - SKYLIGHT.x) * -1.0 + 0.20 * tier - 0.16 * smoothstep(0.12, 0.0, tier);
    let speck = fbm(p * 0.5, 4) - 0.5;
    let shaded = mix(hex(0x1E4650), hex(0x7FA093), smoothstep(0.05, 0.55, tone + 0.25 * speck));
    var out = ink(mix(shaded, hex(0xE9D3A6), smoothstep(0.45, 0.95, tone + 0.25 * speck)));
    out.height = 0.2 + 0.25 * fold;
    out.rough = 0.6;
    // Turquoise thrown up from the pool, in a net of light.
    let net = cells(p * vec2f(0.24, 0.42) + 1.2 * fbm(p * 0.13, 3));
    let up = exp(-(WATER - p.y) / 9.0);
    out.color += hex(0x54D6C8) * up * (0.16 + 0.42 * smoothstep(0.22, 0.0, net.y - net.x));

    // Distant stalactites, then a column on either side.
    for (var i = 0; i < 13; i++) {
        let r = hash22(vec2f(f32(i), 4.0));
        let x = -52.0 + 8.6 * f32(i) + 5.0 * r.x;
        out = stone(out, p, vec2f(x, -51.0 + 2.0 * r.y), 12.0 + 15.0 * r.y * r.x + 5.0 * r.x, 1.5 + 1.2 * r.y, 0.2);
    }
    out = stone(out, p, vec2f(-25.0, WATER + 1.0), -10.0, 2.8, 0.35);
    out = stone(out, p, vec2f(-19.0, WATER + 1.0), -6.0, 2.0, 0.35);
    out = stone(out, p, vec2f(27.0, WATER + 1.0), -12.0, 3.4, 0.45);

    // The beam, with a little dust in it.
    let sun = sunlit(p);
    let w = p - SKYLIGHT;
    let rays = 0.55 + 0.6 * noise(vec2f((w.x + 0.30 * w.y) / (9.0 + 0.16 * w.y) * 6.0, 3.0));
    let beam = sun * rays * mix(0.88, 0.62, smoothstep(-56.0, WATER, p.y));
    out.color = mix(out.color, hex(0xFFF6D8), beam);
    out.glow = hex(0xFFEBC0) * 0.14 * beam;

    // The roof: a mass of rock with a hole, through which one sees the day.
    let roof = -46.5 + 5.5 * (fbm(vec2f(p.x * 0.075, 5.0), 4) - 0.5) - 5.0 * exp(-pow(p.x / 26.0, 2.0)) + 0.0028 * p.x * p.x;
    let under_ = p.y - roof;
    let lumps = fbm(p * vec2f(0.12, 0.2) + 8.0, 5);
    let above_ = fbm((p + vec2f(-0.5, 0.9)) * vec2f(0.12, 0.2) + 8.0, 5);
    out = shade(out, max(under_, 0.0), 6.0, 0.58);
    var rock = ink(lime(0.46 + 0.30 * lumps + 2.0 * (lumps - above_)));
    rock.color *= 0.9;
    rock.height = 0.4 + 0.45 * lumps;
    rock.rough = 0.6;
    out = over(out, rock, fill(under_));
    let hole = length((p - SKYLIGHT - vec2f(0.0, 1.5)) * vec2f(0.72, 1.35)) - 8.2 - 3.4 * (fbm(p * 0.22 + 3.0, 4) - 0.5);
    out.color = mix(out.color, hex(0xFFF1CB), 0.75 * exp(-max(hole, 0.0) / 1.8));
    var day = ink(mix(hex(0x7CC8E8), hex(0xF2FBF4), smoothstep(-62.0, -50.0, p.y)));
    day.glow = hex(0xE8F6F0) * 0.22;
    day.height = 0.05;
    out = over(out, day, fill(hole));
    // Ferns around its edge.
    for (var i = 0; i < 17; i++) {
        let r = hash22(vec2f(f32(i), 71.0));
        let s = f32(i) / 16.0;
        let root = SKYLIGHT + vec2f(mix(-11.2, 11.2, s), 1.5 + 5.6 * sqrt(max(1.0 - pow(2.0 * s - 1.0, 2.0), 0.0)) - 0.8);
        var q = rot(mix(0.9, -0.9, s) + 0.9 * (r.x - 0.5)) * (p - root);
        q.x += 0.06 * q.y * q.y * (r.x - 0.5);
        let long = 3.0 + 3.6 * r.y;
        let u = q.y / long;
        let leaflet = abs(fract(q.y * 1.7 + 0.5 * abs(q.x)) - 0.5);
        let frond = max(abs(q.x) - 1.25 * sin(clamp(u, 0.0, 1.0) * PI * 0.9 + 0.3) * (0.35 + 1.3 * leaflet), max(-q.y, q.y - long));
        var leaf = ink(mix(hex(0x2F7A45), hex(0xB7DB72), 0.25 + 0.7 * r.x * (1.0 - u) + 0.25 * step(0.0, q.x)));
        leaf.height = 0.75;
        out = over(out, leaf, fill(frond));
    }

    // Those in front. The three long ones hang above the knobs.
    let group = array(
        vec4f(-51.0, -49.0, 25.0, 5.6), vec4f(-43.5, -52.0, 17.0, 3.4), vec4f(-24.5, -52.0, 14.0, 3.2),
        vec4f(-17.0, -54.0, 21.0, 3.0), vec4f(-9.0, -54.0, 12.0, 2.6), vec4f(8.0, -52.0, 10.0, 2.3),
        vec4f(27.0, -53.0, 17.0, 3.2), vec4f(44.0, -51.0, 15.0, 3.6), vec4f(52.0, -49.0, 27.0, 5.4),
        vec4f(-35.0, -53.0, 27.0, 4.8), vec4f(0.0, -55.0, 28.0, 4.6), vec4f(35.0, -53.0, 25.0, 4.7),
    );
    for (var i = 0; i < 12; i++) {
        let g = group[i];
        out = stone(out, p, g.xy, g.z, g.w, 1.0);
    }
    // Stalagmites on the banks.
    out = stone(out, p, vec2f(-50.0, WATER + 1.5), -17.0, 6.5, 0.9);
    out = stone(out, p, vec2f(-40.5, WATER + 1.5), -8.0, 4.0, 0.9);
    out = stone(out, p, vec2f(51.0, WATER + 1.5), -13.0, 7.0, 0.9);
    out = stone(out, p, vec2f(42.0, WATER + 1.5), -6.5, 3.6, 0.9);
    return out;
}

fn drop_(under: Ink, p: vec2f, size: f32) -> Ink {
    // Round below, drawn out above.
    let up = clamp(-p.y / (2.6 * size), 0.0, 1.0);
    let half = size * select(sqrt(max(1.0 - p.y * p.y / (size * size), 0.0)), pow(1.0 - up, 1.3), p.y < 0.0);
    let d = max(abs(p.x) - half, max(p.y - size, -p.y - 2.6 * size));
    var water = ink(mix(hex(0xE9FFFB), hex(0x2BA7AE), smoothstep(-1.2, 1.0, (p.x - p.y) / size)));
    water.glow = hex(0xA8FFF2) * 0.25;
    water.height = 1.0;
    water.rough = 0.05;
    var out = over(under, water, fill(d));
    return over(out, ink(vec3f(1.0)), fill(length(p - vec2f(-0.3, -0.1) * size) - 0.28 * size));
}

fn paint(p: vec2f) -> Ink {
    var out: Ink;
    let down = p.y - WATER;
    let centres = array(vec3f(-35.0, 2.5, 8.0), vec3f(0.0, 5.5, 10.0), vec3f(35.0, 2.5, 8.0));
    if down < 0.0 {
        out = above(p);
    } else {
        // Rings run out from the drops; they tilt the surface.
        var slope = 0.0;
        for (var i = 0; i < 3; i++) {
            let c = centres[i];
            let r = length((p - c.xy) * vec2f(1.0, 1.55));
            slope += sin(r * 1.75) * exp(-r / 17.0) * smoothstep(6.0, 12.0, r);
        }
        let calm = fbm(vec2f(p.x * 0.06, 8.0 * log(down + 4.0)), 4) - 0.5;
        let from_ = vec2f(p.x + 1.1 * slope + 2.0 * calm, WATER - 1.05 * down + 1.4 * slope - 0.3);
        let mirror = above(vec2f(from_.x, max(from_.y, -61.0)));
        // Clear water over pale sand, deeper in the middle.
        let q = p + vec2f(1.6, 1.2) * slope;
        let depth = smoothstep(3.0, 24.0, down) * (1.0 - 0.45 * smoothstep(22.0, 54.0, abs(p.x)));
        var bed = mix(hex(0x9FEBDA), hex(0x1FA5AD), depth);
        bed = mix(bed, hex(0x0F7C8E), 0.55 * smoothstep(0.45, 0.75, fbm(q * vec2f(0.05, 0.10) + 2.0, 4)));
        let warp = 1.5 * fbm(q * 0.10 + 4.0, 3);
        let net = cells(q * vec2f(0.15, 0.27) + warp);
        let fine = cells(q * vec2f(0.27, 0.46) + warp + 9.0);
        let lit = smoothstep(0.17, 0.0, net.y - net.x) + 0.5 * smoothstep(0.16, 0.0, fine.y - fine.x);
        bed += hex(0xC8FFF0) * 0.42 * lit * (0.45 + 0.75 * exp(-length((p - vec2f(-3.0, -4.0)) * vec2f(0.6, 1.0)) / 16.0));
        out = ink(mix(bed, mirror.color, 0.50 * exp(-down / 11.0) + 0.07));
        out.color = mix(out.color, hex(0xFFFBE4), 0.65 * exp(-length((p - vec2f(1.5, WATER + 1.0)) * vec2f(0.8, 2.6)) / 9.0));
        out.color *= 1.0 + 0.35 * slope;
        out.height = 0.3 + 0.12 * slope;
        out.rough = 0.08;
        out.glow = hex(0x59E3D3) * 0.05 * lit;
        // The edge of the water against the wall.
        out.color = mix(out.color, hex(0xE9FFF2), 0.6 * exp(-down / 0.35));
    }
    // Crests of the rings.
    for (var i = 0; i < 3; i++) {
        let c = centres[i];
        let r = length((p - c.xy) * vec2f(1.0, 1.55));
        for (var k = 0; k < 4; k++) {
            let at = c.z + 7.5 + 3.4 * f32(k) + 0.45 * f32(k * k);
            let d = (r - at) / mix(1.0, 1.55, abs(p.y - c.y) * 1.55 / max(r, 0.01));
            out = over(out, foil(hex(0xF0FFF8)), line(d, 0.42 - 0.07 * f32(k)) * (0.85 - 0.18 * f32(k)) * step(0.4, down));
        }
        // On its way down from the tip.
        let tip = array(-26.0, -27.0, -28.0)[i];
        out = drop_(out, p - vec2f(c.x, tip + 1.6), 0.8);
        out = drop_(out, p - vec2f(c.x + 0.1, tip + array(10.0, 13.5, 7.0)[i]), 1.25);
    }
    // One has just landed: a crown and a bead.
    let s = p - vec2f(-17.0, -3.5);
    let sr = length(s * vec2f(1.0, 2.6));
    out = over(out, foil(hex(0xF0FFF8)), (line((sr - 3.0) / 1.7, 0.35) + 0.6 * line((sr - 5.4) / 1.7, 0.28)) * step(WATER + 0.3, p.y));
    let jet = max(abs(s.x) - 0.25 - 0.28 * smoothstep(-2.2, 0.4, s.y), max(-s.y - 2.6, s.y - 0.4));
    out = over(out, ink(hex(0xD6FFF6)), fill(jet));
    out = drop_(out, s + vec2f(0.0, 4.2), 0.62);

    // The near bank: worn limestone steps, for the name.
    let bank = 31.0 + 2.2 * (fbm(vec2f(p.x * 0.05, 3.0), 4) - 0.5) + 1.2 * sin(p.x * 0.055 + 0.6);
    let into = p.y - bank;
    let grain = fbm(p * 0.11 + 6.0, 5);
    let lean = fbm((p + vec2f(-0.5, 0.7)) * 0.11 + 6.0, 5);
    let pits = cells(p * 0.55 + 2.0 * noise(p * 0.4)).x;
    let fleck = fbm(p * 0.9, 3);
    out = shade(out, max(-into, 0.0), 2.4, 0.66);
    var ledge = ink(mix(hex(0xF7E6C2), hex(0xE4C794), smoothstep(0.35, 0.7, grain) * 0.75) * (0.93 + 0.12 * fleck + 1.1 * (grain - lean)));
    ledge.color *= 1.0 - 0.20 * smoothstep(0.24, 0.08, pits) * step(0.52, noise(p * 0.12));
    // Wet where the water laps at it.
    ledge.color = mix(ledge.color, hex(0xB98F57), 0.45 * exp(-max(into, 0.0) / 2.2));
    // Fossil shells pressed into it, coiled like a spring.
    let seat = array(vec3f(-50.0, 38.5, 2.9), vec3f(9.0, 56.6, 2.2), vec3f(24.0, 36.6, 2.0));
    var coil = 0.0;
    for (var i = 0; i < 3; i++) {
        let v = p - seat[i].xy;
        let l = length(v) / seat[i].z;
        let a = atan2(v.y, v.x) / TAU;
        let turn = log(max(l, 0.02)) / 0.62 - a;
        let seam = abs(fract(turn) - 0.5) * 0.62 * l * seat[i].z;
        let rib = abs(fract(a * 26.0) - 0.5);
        let shell = (l - 1.0) * seat[i].z;
        ledge.color *= 1.0 - fill(shell) * (0.22 * smoothstep(0.35, 0.1, rib) + 0.05);
        coil = max(coil, max(line(seam, 0.24) * fill(shell), line(shell, 0.3)));
    }
    ledge.color = mix(ledge.color, hex(0x9C7443), 0.8 * coil);
    let layer = (into - 1.6 * (fbm(vec2f(p.x * 0.04, 9.0), 3) - 0.5)) / 9.0;
    ledge.color *= mix(0.86, 1.0, smoothstep(0.0, 0.5, abs(layer - round(layer)) * 9.0) + step(layer, 0.4));
    ledge.color = mix(ledge.color, hex(0xFFF9E4), 0.8 * exp(-max(into, 0.0) / 0.6));
    ledge.height = 0.75 + 0.1 * grain - 0.25 * coil;
    ledge.rough = 0.7;
    out = over(out, ledge, fill(-into));

    // Knobs on discs of pale stone with a rim of brass.
    let halves = array(7.8, 7.8, 6.6);
    for (var i = 0; i < 3; i++) {
        let c = centres[i];
        let v = p - c.xy;
        let l = length(v);
        let label = box(v - vec2f(0.0, c.z + 4.8), vec2f(halves[i], 2.5), 2.5);
        let plate = min(l - c.z - 2.7, label);
        out = shade(out, plate, 2.6, 0.5);
        var pale = ink(hex(0xFBEFD3) * (0.96 + 0.06 * noise(p * 2.0)));
        pale.height = 0.75;
        out = over(out, pale, fill(plate));
        out = over(out, foil(hex(0xD79A4E)), line(plate, 0.5));
        let a = atan2(v.x, -v.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * l;
        out = over(out, ink(hex(0x0F5B66)), fill(max(off - 0.18, abs(l - c.z - 1.4) - 0.6)) * step(abs(round(a)), 5.1));
    }
    return out;
}
