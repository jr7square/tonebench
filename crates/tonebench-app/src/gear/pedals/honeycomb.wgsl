// Straight into the comb with the light behind it. The knobs sit in cells of
// their own and a bee crosses the rest.

// Half the distance between two cells.
const CELL: f32 = 7.6;

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.2;
    out.height = 0.9;
    return out;
}

// Distance to a hexagon standing on a corner, `r` from middle to side.
fn hexagon(p: vec2f, r: f32) -> f32 {
    let q = abs(p);
    return max(q.x, 0.5 * q.x + 0.8660254 * q.y) - r;
}

// Position in the nearest cell, and which one that is.
fn comb(p: vec2f) -> vec4f {
    let pitch = vec2f(1.0, 1.7320508) * 2.0 * CELL;
    let a = round(p / pitch);
    let b = floor(p / pitch) + 0.5;
    let pa = p - a * pitch;
    let pb = p - b * pitch;
    if dot(pa, pa) < dot(pb, pb) {
        return vec4f(pa, a);
    }
    return vec4f(pb, b);
}

const LIGHT: vec2f = vec2f(-14.0, 20.0);

fn cells_of_honey(p: vec2f) -> Ink {
    let c = comb(p - vec2f(1.5, 1.0));
    let q = c.xy;
    let h = hash22(c.zw * 2.0 + 11.0);
    let near = 1.15 * exp(-pow(distance(p, LIGHT) / 50.0, 1.7));
    // Wax, thick at the corners and soft at the rim.
    let d = hexagon(q, CELL - 0.75);
    let wall = clamp(d / 0.75, 0.0, 1.0);
    var wax = ink(mix(hex(0xB8650F), hex(0xFFD37A), wall) * (0.26 + 0.80 * near));
    wax.color *= 0.9 + 0.2 * noise(p * 1.7);
    wax.glow = hex(0xFFA62E) * 0.16 * near;
    wax.height = 0.75 + 0.25 * wall;
    wax.rough = 0.35;

    // Honey: deep at the walls, lit through the middle, and lowest there.
    let r = length(q) / CELL;
    let level = 0.75 + 0.5 * h.x;
    let depth = smoothstep(0.0, -4.5, d);
    var honey = ink(mix(hex(0x7A2C02), hex(0xF08A0C), depth) * (0.28 + 0.95 * near) * level);
    honey.color = mix(honey.color, hex(0xFFA812) * (0.22 + 0.72 * near), 0.75 * smoothstep(0.75, 0.0, length(q - vec2f(1.2, 1.8)) / CELL));
    honey.glow = mix(hex(0x9A3A00) * 0.15, hex(0xFF8A08) * 0.40, depth * smoothstep(0.95, 0.1, r)) * near * level * 0.95;
    honey.height = 0.35 - 0.2 * depth;
    honey.rough = 0.08;
    // The window it reflects, following the walls, and light gathered opposite.
    let rim = hexagon(q, CELL - 2.0);
    let upper = smoothstep(-0.1, 0.75, dot(normalize(q + 1e-4), normalize(vec2f(-0.6, -0.8))));
    honey.color += hex(0xFFF3CF) * line(rim, 0.5) * upper * upper * 0.6;
    let lower = smoothstep(0.35, 0.95, dot(normalize(q + 1e-4), normalize(vec2f(0.6, 0.8))));
    honey.color += hex(0xFFD860) * exp(-abs(hexagon(q, CELL - 1.7)) * 1.6) * lower * (0.12 + 0.5 * near);
    // A wet glint, a little different in each cell.
    let ray = atan2(q.y, q.x) + 2.35 + 0.5 * (h.x - 0.5);
    let glint = abs(length(q) - 4.0) + 1.6 * ray * ray;
    honey.color += hex(0xFFF6DC) * 0.7 * smoothstep(0.75, 0.15, glint);
    // A few bubbles.
    let bubble = distance(q, (h - 0.5) * 5.0) - 0.35 - 0.3 * h.y;
    honey.color += hex(0xFFE9A0) * line(bubble, 0.14) * step(0.55, h.x);

    // Some cells are closed with pale wax.
    if h.y > 0.86 {
        let bump = smoothstep(0.2, 0.8, fbm(q * 0.28 + h * 30.0, 3));
        honey = ink(mix(hex(0xD98E2C), hex(0xFFCF78), bump) * (0.30 + 0.62 * near) * mix(0.65, 1.0, depth));
        honey.height = 0.5 + 0.35 * depth + 0.12 * bump;
        honey.glow = hex(0xFFB040) * 0.10 * near;
        honey.rough = 0.6;
    }
    // The wall shades its upper left.
    honey.color *= mix(0.45, 1.0, smoothstep(0.0, -1.3, hexagon(q - vec2f(0.6, 0.8), CELL - 0.75)));
    return over(wax, honey, fill(d));
}

// A dark cell for a knob: `k.z` from middle to side.
fn socket(under: Ink, p: vec2f, k: vec4f) -> Ink {
    let w = p - k.xy;
    let d = hexagon(w, k.z);
    var out = under;
    out.color *= mix(0.35, 1.0, smoothstep(0.0, 4.5, d));
    out.glow *= smoothstep(0.0, 3.0, d);
    var base = ink(hex(0x1C0D05) * (1.0 + 0.5 * exp(d / 2.0)));
    base.height = 0.2;
    out = over(out, base, fill(d));
    out = over(out, foil(hex(0xFFCB66)), line(d + 0.1, 1.1));
    out = over(out, foil(hex(0xB9781F)), line(d + 1.5, 0.3));
    let r = length(w);
    let a = atan2(w.x, -w.y) / (PI / 6.0);
    let off = abs(a - round(a)) * (PI / 6.0) * r;
    return over(out, foil(hex(0xFFE0A0)), fill(max(off - 0.2, abs(r - k.w - 1.6) - 0.65)) * step(abs(round(a)), 5.1));
}

fn ellipse(p: vec2f, r: vec2f) -> f32 {
    let k = length(p / r);
    return (k - 1.0) * k / max(length(p / (r * r)), 1e-3);
}

const BEE: vec2f = vec2f(29.5, -36.5);
const BEE_SIZE: f32 = 1.25;

// Outline of a wing along +y from its root: narrow, then broad and round.
fn wing(q: vec2f, long: f32, wide: f32) -> f32 {
    let t = clamp(q.y / long, 0.0, 1.0);
    let w = wide * pow(sin(PI * pow(t, 0.62)), 0.7);
    return max(abs(q.x - 0.12 * wide * sin(PI * t)) - w, abs(q.y - 0.5 * long) - 0.5 * long) * 0.8;
}

fn wing_ink(under: Ink, q: vec2f, long: f32, wide: f32) -> Ink {
    let d = wing(q, long, wide);
    if d > 0.5 {
        return under;
    }
    var glass = under;
    glass.color = mix(under.color * 0.75, hex(0xFFF2D2), 0.42 + 0.14 * sin(q.y * 0.6 + q.x));
    glass.glow = under.glow * 0.6;
    glass.height = 0.8;
    glass.rough = 0.12;
    var out = over(under, glass, fill(d));
    var vein = ink(hex(0x4A2208));
    vein.height = 0.95;
    // Veins run out from the root and are joined across.
    let fan = q.x / (0.35 + 0.65 * smoothstep(0.0, 0.7, q.y / long)) / wide;
    let ribs = min(abs(fan + 0.45), min(abs(fan), abs(fan - 0.42))) * wide * 0.8;
    let joints = min(abs(q.y - long * (0.52 + 0.10 * fan)), abs(q.y - long * (0.76 - 0.08 * fan)));
    let net = min(ribs, joints);
    out = over(out, vein, 0.8 * line(net, 0.16) * fill(d + 0.1));
    return over(out, vein, line(d + 0.12, 0.3));
}

fn leg(q: vec2f, a: vec2f, b: vec2f, c: vec2f, e: vec2f) -> f32 {
    return min(segment(q, a, b) - 0.62, min(segment(q, b, c) - 0.5, segment(q, c, e) - 0.27));
}

fn bee(under: Ink, p: vec2f) -> Ink {
    // Head towards -y, everything mirrored over the middle.
    let q = rot(-0.62) * (p - BEE) / BEE_SIZE;
    if dot(q, q) > 760.0 {
        return under;
    }
    let m = vec2f(abs(q.x), q.y);
    var out = under;
    // Shadow, from a light at the upper left.
    let s = rot(-0.62) * (p - BEE - vec2f(1.6, 2.4)) / BEE_SIZE;
    let shade = min(ellipse(s - vec2f(0.0, 8.5), vec2f(5.4, 10.0)), length(s + vec2f(0.0, 4.0)) - 5.4);
    out.color *= mix(0.3, 1.0, smoothstep(-1.0, 2.5, shade));
    out.glow *= mix(0.3, 1.0, smoothstep(-1.0, 2.5, shade));

    let legs = min(leg(m, vec2f(3.0, -6.0), vec2f(7.0, -9.5), vec2f(8.4, -14.0), vec2f(7.4, -17.0)),
        min(leg(m, vec2f(3.5, -3.0), vec2f(9.0, -3.5), vec2f(12.8, -1.0), vec2f(14.6, 1.8)),
            leg(m, vec2f(3.0, 0.5), vec2f(7.8, 5.0), vec2f(10.0, 11.5), vec2f(9.4, 16.0))));
    let feelers = min(segment(m, vec2f(1.0, -13.0), vec2f(2.8, -16.4)), segment(m, vec2f(2.8, -16.4), vec2f(6.0, -19.4))) - 0.3;
    var dark = ink(hex(0x1A0B05) + hex(0x8A4A18) * 0.6 * smoothstep(-0.1, -0.5, legs));
    dark.height = 0.8;
    dark.rough = 0.25;
    out = over(out, dark, fill(min(legs, feelers)));
    // Pollen on the hind legs.
    let pollen = ellipse(m - vec2f(9.4, 9.6), vec2f(1.5, 2.4)) + 0.4 * (noise(m * 2.6) - 0.5);
    var dust = ink(mix(hex(0xE08A00), hex(0xFFE05A), noise(m * 2.2)));
    dust.height = 0.95;
    out = over(out, dust, fill(pollen));

    // Abdomen: bands that bend around it.
    let a = q - vec2f(0.0, 8.6);
    let belly = ellipse(a, vec2f(5.1 * (1.0 - 0.018 * a.y), 9.8));
    if belly < 0.6 {
        let x = a.x / 5.1;
        let round = sqrt(max(1.0 - x * x, 0.0));
        let band = (a.y + 8.8 - 1.1 * (1.0 - round)) / 3.1;
        let f = fract(band);
        let black = smoothstep(0.52, 0.58, f) + step(5.0, band);
        let fuzz = noise(a * vec2f(3.6, 0.9));
        var shell = ink(mix(mix(hex(0xE48A10), hex(0xFFD060), fuzz * round), hex(0x170A05), clamp(black, 0.0, 1.0)));
        shell.color *= 0.35 + 0.75 * round;
        // A long soft highlight on the lit side.
        let shine = exp(-pow((a.x + 1.9) / 1.0, 2.0)) * smoothstep(9.0, 3.0, abs(a.y));
        shell.color += hex(0xFFE9C0) * 0.28 * shine;
        // Each plate overlaps the next.
        shell.color *= 1.0 - 0.6 * smoothstep(0.90, 1.0, f);
        shell.height = 0.6 + 0.4 * round;
        shell.rough = 0.25;
        out = over(out, shell, fill(belly));
    }

    // Wings, half open.
    let hind = rot(0.75) * vec2f(m.x - 3.2, m.y + 1.0);
    out = wing_ink(out, hind, 13.0, 2.7);
    let fore = rot(1.12) * vec2f(m.x - 3.2, m.y + 4.0);
    out = wing_ink(out, fore, 19.0, 3.4);

    // Thorax, all fur.
    let t = q + vec2f(0.0, 4.4);
    let r = length(t * vec2f(1.0, 0.95));
    // Short hairs in rings that lie over each other like thatch.
    let angle = atan2(t.y, t.x) + 0.25 * (noise(t * 0.9) - 0.5);
    let row = r / 1.5 + noise(vec2f(angle * 7.0, 3.0)) * 0.9;
    let turn = angle * (6.0 + 5.0 * floor(row)) + 17.0 * floor(row);
    let tuft = noise(vec2f(turn, floor(row))) * (0.45 + 0.75 * fract(row));
    let thorax = r - 4.9 - 1.0 * (tuft - 0.4);
    let lit = clamp(0.62 - 0.09 * dot(rot(0.62) * t, vec2f(0.6, 0.8)) - 0.02 * r, 0.0, 1.0);
    var fur = ink(mix(hex(0x5A2A08), hex(0xFFCB62), clamp(tuft * 1.1 * lit + 0.25 * lit, 0.0, 1.0)));
    fur.color = mix(fur.color, hex(0x2A1206), 0.75 * smoothstep(2.6, 1.0, r + tuft));
    fur.height = 0.75 + 0.25 * smoothstep(5.0, 0.0, r);
    fur.rough = 0.7;
    out = over(out, fur, fill(thorax));

    // Head with its two great eyes.
    let face = ellipse(q + vec2f(0.0, 11.4), vec2f(3.5, 2.7));
    var skull = ink(mix(hex(0x1E0E06), hex(0xA8641E), 0.6 * noise(q * vec2f(3.0, 2.0)) * smoothstep(0.2, -1.8, face)));
    skull.height = 0.85;
    out = over(out, skull, fill(face));
    let e = rot(0.35) * (m - vec2f(2.7, -11.6));
    let eye = ellipse(e, vec2f(1.15, 2.1));
    var lens = ink(hex(0x120604) + hex(0x7A3A16) * smoothstep(0.0, -1.0, eye));
    lens.color += hex(0xFFF2DA) * fill(ellipse(e - vec2f(-0.3, -0.7), vec2f(0.3, 0.6))) * 0.8;
    lens.height = 0.95;
    lens.rough = 0.08;
    return over(out, lens, fill(eye));
}

fn paint(p: vec2f) -> Ink {
    var out = cells_of_honey(p);
    // Below, the comb runs into dark honey that carries the name.
    let edge = 33.0 + 2.4 * sin(p.x * 0.10 + 0.6) + 1.2 * sin(p.x * 0.23 + 2.0);
    let into = max(p.y - edge, -6.0);
    out.color *= mix(0.4, 1.0, smoothstep(0.0, -5.0, into));
    var pool = ink(mix(hex(0x5A2204), hex(0x240D03), smoothstep(0.0, 9.0, into)));
    pool.color += hex(0xFFB53A) * 0.9 * exp(-into / 0.8) + hex(0xE07A10) * 0.35 * exp(-into / 3.0);
    pool.glow = hex(0xFF9A1E) * 0.35 * exp(-into / 2.2);
    pool.height = 0.55 + 0.35 * smoothstep(0.0, 3.0, into);
    pool.rough = 0.08;
    out = over(out, pool, fill(-into));

    out = socket(out, p, vec4f(-27.0, -29.5, 22.5, 15.0));
    out = socket(out, p, vec4f(29.0, 5.5, 19.0, 9.0));
    return bee(out, p);
}
