// A steam engine's governor: when it turns too fast the balls fly out, lift the
// sleeve and close the valve. Morning light falls into the engine house.

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.2;
    out.height = 0.85;
    return out;
}

// Polished metal turned round: `x` runs from -1 to 1 across it.
fn rod(tint: vec3f, x: f32) -> Ink {
    let c = clamp(x, -1.0, 1.0);
    let light = 0.30 + 1.0 * pow(max(1.0 - abs(c + 0.38), 0.0), 1.6) + 0.45 * pow(max(c, 0.0), 5.0);
    var out = foil(tint * light);
    out.height = 0.5 + 0.45 * sqrt(1.0 - c * c);
    return out;
}

fn shade(under: Ink, d: f32, reach: f32) -> Ink {
    var out = under;
    out.color *= mix(0.38, 1.0, smoothstep(0.0, reach, d));
    return out;
}

const BRASS: vec3f = vec3f(0.80, 0.46, 0.13);
const STEEL: vec3f = vec3f(0.62, 0.66, 0.68);

// Distance to a gear with `count` teeth.
fn gear(p: vec2f, radius: f32, count: f32, depth: f32) -> f32 {
    let r = length(p);
    let a = atan2(p.y, p.x) * count / TAU;
    let tooth = (abs(fract(a) - 0.5) - 0.25) * TAU / count * r;
    let slope = tooth + (r - radius) * 0.32;
    return max(r - radius - 0.5 * depth, min(max(slope, r - radius - 0.5 * depth), r - radius + 0.5 * depth));
}

fn link_(under: Ink, p: vec2f, a: vec2f, b: vec2f, half: f32) -> Ink {
    let along = normalize(b - a);
    let across = dot(p - a, vec2f(-along.y, along.x)) * sign(along.x + 0.0001);
    let d = segment(p, a, b) - half;
    var out = shade(under, d, 1.6);
    return over(out, rod(STEEL, across / half), fill(d));
}

fn pin(under: Ink, p: vec2f, r: f32) -> Ink {
    var out = over(under, foil(BRASS * 1.1), fill(length(p) - r));
    out = over(out, ink(hex(0x2A1A0C)), line(length(p) - r * 0.55, 0.2));
    return out;
}

fn paint(p: vec2f) -> Ink {
    // Brick wall in English bond, darker towards the floor.
    let row = floor(p.y / 3.1);
    let header = step(abs(row / 2.0 - round(row / 2.0)), 0.1);
    let wide = mix(8.4, 4.2, header);
    let col = p.x / wide + 0.25 * header + 0.5 * step(abs(row / 4.0 - round(row / 4.0)), 0.1);
    let cell = vec2f(floor(col), row);
    let joint = min(min(fract(col), 1.0 - fract(col)) * wide, min(fract(p.y / 3.1), 1.0 - fract(p.y / 3.1)) * 3.1);
    let tone = hash21(cell + 40.0);
    var clay = mix(hex(0x5A261C), hex(0x9A4A30), tone) * (0.75 + 0.5 * fbm(p * 0.9 + cell, 4));
    var out = ink(mix(hex(0x2F1D18), clay, smoothstep(0.12, 0.34, joint)));
    out.height = 0.25 + 0.3 * smoothstep(0.1, 0.5, joint);
    out.rough = 0.8;

    // The window: a round arch with a stone frame.
    let from_ = vec2f(p.x, min(p.y + 32.0, 0.0));
    let arch = max(length(from_) - 24.0, p.y - 4.0);
    let light = exp(-max(arch, 0.0) / 11.0);
    out.color *= mix(0.40, 1.15, light);
    out.color += hex(0xFFD9A0) * 0.07 * light;
    let stone_of = select(p.y / 5.0, atan2(p.x, -(p.y + 32.0)) * 24.0 / 5.4, p.y < -32.0);
    let block = abs(fract(stone_of + 0.5) - 0.5) * 5.0;
    var stone = ink(hex(0xCDB690) * (0.7 + 0.4 * noise(p * 1.4)) * mix(0.55, 1.0, smoothstep(0.05, 0.3, block)));
    stone.height = 0.75;
    stone.rough = 0.7;
    out = over(out, stone, fill(arch - 3.6));
    let dawn = smoothstep(-56.0, 2.0, p.y);
    var sky = ink(mix(mix(hex(0x9CC9DC), hex(0xE9F0DE), smoothstep(0.0, 0.6, dawn)), hex(0xFFE2A9), smoothstep(0.5, 1.0, dawn)));
    // Steam drifts by outside, and there are hills.
    let steam = fbm(p * vec2f(0.055, 0.08) + 3.0, 5);
    sky.color = mix(sky.color, hex(0xFFFDF4), 0.8 * smoothstep(0.48, 0.72, steam));
    let hill = -7.0 - 3.0 * sin(p.x * 0.10 + 1.0) - 1.6 * noise(vec2f(p.x * 0.35, 1.0));
    sky.color = mix(sky.color, mix(hex(0x8FB3A2), hex(0xD9D9A8), smoothstep(-10.0, 3.0, p.y)), 0.85 * fill(hill - p.y));
    sky.glow = hex(0xFFF0CF) * 0.10;
    sky.height = 0.1;
    sky.rough = 0.1;
    out = over(out, sky, fill(arch));
    // Glazing bars: upright, across and a fan above.
    let upright = min(abs(abs(p.x) - 8.2), abs(abs(p.x) - 16.4));
    let across = abs(fract((p.y + 32.0) / 12.0 + 0.5) - 0.5) * 12.0;
    let r = length(p + vec2f(0.0, 32.0));
    let fan = atan2(p.x, -(p.y + 32.0)) / (PI / 6.0);
    let spoke = max(abs(fan - round(fan)) * (PI / 6.0) * r, 9.0 - r);
    let bars = select(min(upright, across), min(min(spoke, abs(r - 9.0)), abs(p.y + 32.0)), p.y < -32.0);
    var iron = ink(hex(0x1C3A34));
    iron.height = 0.5;
    out = over(out, iron, fill(max(bars - 0.45, arch)));
    out = over(out, iron, line(arch + 0.6, 1.2));

    // A flywheel stands half hidden behind it all.
    let f = p - vec2f(0.0, 34.0);
    let fr = length(f);
    var green = rod(hex(0x2F6A58), (fr - 41.0) / 3.4);
    green.foil = 0.25;
    out = shade(out, abs(fr - 41.0) - 3.4, 2.5);
    out = over(out, green, fill(abs(fr - 41.0) - 3.4));
    out = over(out, foil(BRASS), line(abs(fr - 41.0) - 2.5, 0.3));

    // The base plate of cast iron, below which the name stands.
    let plate_y = 31.0;
    // Spindle and its bearing.
    out = shade(out, abs(p.x - 0.6) - 1.5 + 50.0 * step(p.y, -56.0), 2.0);
    out = over(out, rod(STEEL, p.x / 1.5), fill(max(abs(p.x) - 1.5, -56.0 - p.y)));

    // Paths of the balls, engraved into the light.
    let top = vec2f(0.0, -50.0);
    let swing = distance(vec2f(abs(p.x), p.y), top + vec2f(2.4, 0.0));
    let angle = atan2(abs(p.x) - 2.4, p.y - top.y);
    let ball = top + vec2f(2.4, 0.0) + 31.0 * vec2f(sin(0.66), cos(0.66));
    let path = max(abs(swing - 31.0) - 0.16, abs(angle - 0.62) - 0.42);
    let dash = abs(fract(angle * 11.0) - 0.5) - 0.3;
    out = over(out, foil(hex(0x8A5A20)), fill(path) * step(dash, 0.0));

    // Upper arms with the balls, lower links to the sleeve.
    let q = vec2f(abs(p.x), p.y);
    let side = sign(p.x + 0.0001);
    let knee = mix(top + vec2f(2.4, 0.0), ball, 0.56);
    let sleeve = vec2f(3.4, -15.5);
    out = link_(out, vec2f(q.x, q.y), knee, sleeve, 0.85);
    out = link_(out, vec2f(q.x, q.y), top + vec2f(2.4, 0.0), ball, 1.05);
    out = pin(out, q - knee, 1.5);
    let b = vec2f(p.x - side * ball.x, p.y - ball.y);
    let l = length(b);
    out = shade(out, length(b - vec2f(0.9, 1.6)) - 6.6, 3.0);
    // A polished ball mirrors the window above and the dark floor below.
    let n = b / 6.6;
    let up = -n.y * 0.8 - n.x * 0.35;
    var sphere = foil(mix(hex(0x5A2C08), hex(0xF1B24A), smoothstep(-0.75, 0.55, up)));
    sphere.color = mix(sphere.color, hex(0x3A1C06), 0.35 * smoothstep(0.07, 0.0, abs(up + 0.12 - 0.35 * dot(n, n) + 0.2)));
    let glare = max(box(rot(0.4) * (b - vec2f(-2.0, -2.5)), vec2f(1.3, 1.5), 0.6), 0.0);
    sphere.color = mix(sphere.color, hex(0xFFF6DC), 0.9 * (1.0 - smoothstep(0.0, 0.5, glare)));
    sphere.color *= mix(0.6, 1.0, smoothstep(1.0, 0.75, length(n)));
    sphere.height = 0.45 + 0.5 * sqrt(max(1.0 - dot(n, n), 0.0));
    sphere.rough = 0.12;
    out = over(out, sphere, fill(l - 6.6));

    // Collar on top with a finial.
    let collar = box(p - top, vec2f(4.4, 2.3), 0.7);
    out = shade(out, collar, 1.6);
    out = over(out, rod(BRASS, p.x / 4.4), fill(collar));
    out = pin(out, q - top - vec2f(2.4, 0.0), 1.1);
    out = over(out, rod(BRASS, p.x / 2.2), fill(length((p - vec2f(0.0, -55.0)) * vec2f(1.0, 0.85)) - 2.2));
    // Sleeve with its groove, and the fork that takes its lift to the valve.
    let body = box(p - vec2f(0.0, -13.0), vec2f(4.8, 4.0), 0.7);
    out = shade(out, body, 1.8);
    out = over(out, rod(BRASS, p.x / 4.8), fill(body));
    out = over(out, ink(hex(0x3B200A)), fill(max(abs(p.y + 11.6) - 0.75, body)));
    out = pin(out, q - sleeve, 1.1);
    let lever = max(abs(p.y + 11.6 + 0.045 * (p.x - 4.0)) - 0.65, abs(p.x - 15.5) - 12.5);
    out = shade(out, lever, 1.4);
    out = over(out, rod(STEEL, (p.y + 11.6 + 0.045 * (p.x - 4.0)) / 0.65), fill(lever));
    out = pin(out, p - vec2f(27.5, -12.6), 1.4);
    let down = max(abs(p.x - 27.5) - 0.5, max(-12.0 - p.y, p.y - plate_y));
    out = over(out, rod(STEEL, (p.x - 27.5) / 0.5), fill(down));

    // Bevel wheel on the spindle, seen from the side.
    let t = clamp((p.y + 6.6) / 4.4, 0.0, 1.0);
    let cone = max(abs(p.x) - mix(6.5, 10.0, t), abs(p.y + 4.4) - 2.2);
    out = shade(out, cone, 2.0);
    var bevel = rod(BRASS, p.x / 10.0);
    let teeth = sin(asin(clamp(p.x / mix(6.5, 10.0, t), -1.0, 1.0)) * 22.0);
    bevel.color *= 0.62 + 0.5 * smoothstep(-0.3, 0.3, teeth);
    out = over(out, bevel, fill(cone));
    out = over(out, rod(BRASS, p.x / 4.0), fill(box(p - vec2f(0.0, -7.6), vec2f(4.0, 1.4), 0.4)));

    // The wheel that drives it, with the ratio on its hub.
    let g = p - vec2f(0.0, 10.5);
    let wheel = gear(rot(0.05) * g, 13.6, 36.0, 2.0);
    out = shade(out, wheel, 2.4);
    let gr = length(g);
    let turned = 0.65 + 0.4 * pow(abs(cos(atan2(g.y, g.x) - 0.8)), 3.0) + 0.05 * sin(gr * 24.0);
    var disc = foil(BRASS * 1.25 * turned);
    out = over(out, disc, fill(wheel));
    out = over(out, ink(hex(0x3B200A)), line(gr - 11.6, 0.35));

    // Cast-iron floor plate for the name.
    out = shade(out, max(plate_y - p.y, 0.0), 3.0);
    let grit = 0.86 + 0.25 * fbm(p * 1.6, 4);
    var cast_ = ink(mix(hex(0x1D4239), hex(0x0E2621), smoothstep(plate_y, 62.0, p.y)) * grit);
    cast_.rough = 0.55;
    cast_.height = 0.45;
    out = over(out, cast_, fill(plate_y - p.y));
    let border = box(p - vec2f(0.0, 46.4), vec2f(56.0, 13.2), 2.0);
    out = over(out, foil(BRASS), line(border, 0.45));
    out = over(out, rod(BRASS, (p.y - plate_y) / 0.8), fill(abs(p.y - plate_y) - 0.8));
    let rivet = length(vec2f(abs(p.x) - 53.3, abs(p.y - 46.4) - 10.5)) - 1.1;
    out = over(out, foil(BRASS * 1.2), fill(rivet));

    let knobs = array(
        vec4f(-43.0, -36.5, 9.5, 7.6), vec4f(43.0, -36.5, 9.5, 9.0), vec4f(-43.0, -2.5, 7.5, 9.0),
        vec4f(43.0, -2.5, 7.5, 9.8), vec4f(0.0, 10.5, 7.0, 7.4),
    );
    for (var i = 0; i < 5; i++) {
        let k = knobs[i];
        let v = p - k.xy;
        let len = length(v);
        let label = box(v - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.5), 0.9);
        let plate = min(len - k.z - 2.6, label);
        out = shade(out, plate, 2.4);
        var dark = ink(hex(0x10211D));
        dark.height = 0.85;
        out = over(out, dark, fill(plate));
        out = over(out, foil(BRASS * 1.3), line(plate, 0.6));
        let a = atan2(v.x, -v.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * len;
        out = over(out, foil(hex(0xFFE0A2)), fill(max(off - 0.18, abs(len - k.z - 1.4) - 0.55)) * step(abs(round(a)), 5.1));
    }
    return out;
}
