// Brass wheels over a chart of the sky. All wheels have teeth of the same size
// and mesh: where two meet, a tooth of one points into a gap of the other.

const SUN: vec2f = vec2f(-8.0, -11.5);
const MODULE: f32 = 0.8;

fn brass(tone: f32) -> Ink {
    var i = ink(mix(hex(0x8A5A1E), hex(0xF2C46A), tone));
    i.foil = 1.0;
    i.rough = 0.24;
    return i;
}

// Darkens what lies under a part, down and to the right of it.
fn shade(under: Ink, d: f32, amount: f32) -> Ink {
    var out = under;
    let k = 1.0 - amount * smoothstep(2.6, -1.2, d);
    out.color *= k;
    out.glow *= k;
    return out;
}

// Distance to a wheel's outline. `teeth` over the radius is the same for all.
fn teeth(q: vec2f, radius: f32, turn: f32) -> f32 {
    let count = round(radius / MODULE * 2.0);
    let t = abs(fract((atan2(q.y, q.x) - turn) / TAU * count + 0.5) - 0.5);
    let r = length(q);
    let flank = (t - 0.25) * TAU * r / count;
    let top = r - radius - 0.8;
    let bottom = r - radius + 1.0;
    return max(top, min(bottom, flank * 0.93 + (r - radius) * 0.25));
}

// A spoked wheel. `turn` is the angle of one of its teeth.
fn wheel(under: Ink, p: vec2f, center: vec2f, radius: f32, turn: f32, spokes: f32, alloy: vec3f) -> Ink {
    let q = p - center;
    if length(q) > radius + 5.0 {
        return under;
    }
    let rim = 0.16 * radius + 1.6;
    let hub = 0.20 * radius + 1.0;
    let r = length(q);
    let outline = teeth(q, radius, turn);
    // Spokes that widen towards the rim.
    let s = abs(fract(atan2(q.y, q.x) / TAU * spokes + 0.13) - 0.5) * TAU / spokes * r;
    let spoke = s - 0.9 - 0.035 * r - 0.8 * smoothstep(radius - rim - 3.0, radius - rim, r);
    let window = max(max(r - radius + rim, hub - r), -spoke);
    let d = max(outline, -window);

    let below = teeth(q - vec2f(1.3, 1.8), radius, turn);
    let r2 = length(q - vec2f(1.3, 1.8));
    let s2 = abs(fract(atan2(q.y - 1.8, q.x - 1.3) / TAU * spokes + 0.13) - 0.5) * TAU / spokes * r2;
    let window2 = max(max(r2 - radius + rim, hub - r2), 0.9 + 0.035 * r2 - s2);
    var out = shade(under, max(below, -window2), 0.8);

    var metal = brass(1.0);
    metal.color = alloy;
    // Turned on a lathe.
    let turned = noise(vec2f(r * 4.0, 3.0));
    metal.color *= 0.85 + 0.25 * turned;
    metal.rough = 0.24 + 0.08 * turned;
    metal.height = 0.32 + 0.42 * smoothstep(0.0, -0.7, d);
    // Grooves along the rim and around the hub.
    let groove = min(abs(r - radius + rim * 0.45), abs(r - hub * 0.72));
    metal.height -= 0.25 * smoothstep(0.35, 0.05, groove);
    metal.color *= 1.0 - 0.55 * smoothstep(0.28, 0.08, groove);
    // Worn enamel dark at the edges.
    metal.color *= 0.62 + 0.38 * smoothstep(0.0, -0.45, d);
    out = over(out, metal, fill(d));
    // Steel arbor with a slot.
    var pin = ink(hex(0xC8D4EA));
    pin.foil = 1.0;
    pin.rough = 0.15;
    pin.height = 0.95 - 0.35 * smoothstep(0.4, 1.0, r / 1.7);
    pin.color *= 1.0 - 0.8 * fill(max(abs(dot(q, vec2f(0.8, 0.6))) - 0.22, r - 1.3));
    return over(out, pin, fill(r - 1.7));
}

fn at(orbit: f32, degrees: f32) -> vec2f {
    let a = radians(degrees);
    return SUN + orbit * vec2f(cos(a), sin(a));
}

// The arm that carries a planet.
fn arm(under: Ink, p: vec2f, orbit: f32, degrees: f32) -> Ink {
    let q = rot(-radians(degrees)) * (p - SUN);
    let taper = 1.5 - 0.7 * clamp(q.x / orbit, 0.0, 1.0);
    let d = max(abs(q.y) - taper, max(12.0 - q.x, q.x - orbit));
    let q2 = rot(-radians(degrees)) * (p - SUN - vec2f(1.8, 2.6));
    let d2 = max(abs(q2.y) - taper, max(12.0 - q2.x, q2.x - orbit));
    var out = shade(under, d2, 0.7);
    var metal = brass(0.95);
    metal.rough = 0.16;
    metal.height = 0.62 + 0.36 * smoothstep(0.0, -1.0, d);
    metal.color *= 0.6 + 0.4 * smoothstep(0.0, -0.4, d);
    return over(out, metal, fill(d));
}

struct Ball { n: vec3f, light: f32, edge: f32 }

fn ball(p: vec2f, center: vec2f, radius: f32) -> Ball {
    let v = (p - center) / radius;
    let r = length(v);
    let n = vec3f(v, sqrt(max(1.0 - r * r, 0.0)));
    let light = max(dot(n, normalize(vec3f(-0.55, -0.62, 0.56))), 0.0);
    return Ball(n, light, (r - 1.0) * radius);
}

// Polished stone or enamel in a brass cup.
fn planet(under: Ink, p: vec2f, center: vec2f, radius: f32, color: vec3f, b: Ball) -> Ink {
    var out = shade(under, length(p - center - vec2f(0.22, 0.34) * radius - 1.0) - radius, 0.85);
    var cup = brass(0.9);
    cup.height = 0.7;
    out = over(out, cup, fill(b.edge - 0.55));
    let spark = pow(saturate(dot(b.n, normalize(vec3f(-0.42, -0.50, 0.76)))), 60.0);
    var stone = ink(color * (0.07 + 1.05 * b.light) + vec3f(1.0, 0.95, 0.85) * spark * 0.8);
    stone.glow = color * b.light * 0.16;
    stone.rough = 0.16;
    stone.height = 0.7 + 0.3 * b.n.z;
    return over(out, stone, fill(b.edge));
}

fn plate(under: Ink, p: vec2f, half: vec2f) -> Ink {
    let d = box(p, half, half.y);
    var out = shade(under, box(p - vec2f(0.8, 1.2), half, half.y), 0.6);
    var dark = ink(hex(0x060A1C));
    dark.height = 0.5;
    out = over(out, dark, fill(d));
    var rim = brass(1.0);
    rim.height = 0.9;
    return over(out, rim, line(d, 0.45));
}

fn stars(p: vec2f, scale: f32, seed: f32) -> f32 {
    let q = p / scale + seed;
    let c = floor(q);
    let h = hash22(c);
    let d = distance(q, c + 0.2 + 0.6 * h) * scale;
    return step(0.45, hash21(c + 5.0)) * (fill(d - 0.10 - 0.22 * h.x * h.x) + 0.25 * exp(-d * 3.5));
}

fn paint(p: vec2f) -> Ink {
    let s = p - SUN;
    let r = length(s);
    let angle = atan2(s.y, s.x);

    // Night, with a chart engraved in gold.
    let haze = fbm(p * 0.03 + 4.0, 5);
    var sky = mix(hex(0x030719), hex(0x0E2558), smoothstep(0.30, 0.75, haze) * smoothstep(95.0, 20.0, r));
    sky += hex(0x1E4C9A) * 0.35 * exp(-r * 0.035);
    var out = ink(sky);
    out.rough = 0.3;
    out.glow = hex(0x2A62C8) * 0.10 * exp(-r * 0.03);
    let star = stars(p, 5.0, 0.0) + 1.3 * stars(p, 9.0, 21.0);
    out.color += hex(0xDCE8FF) * star;
    out.glow += hex(0xBFD4FF) * star * 0.4;
    var gold = brass(0.85);
    gold.height = 0.62;
    let ray = abs(fract(angle / TAU * 24.0) - 0.5) * TAU / 24.0 * r;
    out = over(out, gold, 0.30 * fill(abs(ray - PI / 24.0 * r) - 0.05) * step(26.0, r));

    // Orbits, the outer one a scale of degrees.
    let orbits = array(30.0, 39.5, 49.0, 58.5);
    for (var i = 0; i < 4; i++) {
        out = over(out, gold, line(r - orbits[i], 0.34));
    }
    let degree = abs(fract(angle / TAU * 120.0) - 0.5) * TAU / 120.0 * r;
    let mark = PI / 120.0 * r - degree;
    let fifth = step(abs(fract(angle / TAU * 24.0 + 0.5) - 0.5), 0.11);
    let band = max(66.0 - r, r - 66.0 - mix(1.6, 3.2, fifth));
    out = over(out, gold, fill(max(abs(mark) - 0.13, band)));
    out = over(out, gold, line(r - 65.6, 0.35) + line(r - 70.0, 0.5));

    let gilt = hex(0xF6C96C);
    let copper = hex(0xE08A52);
    let steel = hex(0xA9BCD8);

    // Great wheels far behind, only just in the light.
    var deep = wheel(out, p, vec2f(-62.0, 26.0), 40.0, 0.1, 8.0, gilt);
    deep = wheel(deep, p, vec2f(63.0, -58.0), 32.0, 0.3, 7.0, gilt);
    deep.color = mix(deep.color, hex(0x0C2358), 0.80);
    deep.glow *= 0.5;
    out = over(out, deep, 0.85);

    // The train of wheels. Angles are those of the lines between them.
    let a = SUN;
    let b = a + 42.4 * vec2f(cos(-0.72), sin(-0.72));
    let c = a + 37.6 * vec2f(cos(2.62), sin(2.62));
    let d = a + 40.8 * vec2f(cos(0.86), sin(0.86));
    let e = b + 28.0 * vec2f(cos(0.62), sin(0.62));
    // Radii are multiples of half the module, so each has whole teeth.
    out = wheel(out, p, e, 9.6, 0.62 + PI + PI / 24.0, 4.0, steel);
    out = wheel(out, p, b, 18.4, -0.72 + PI + PI / 46.0, 5.0, copper);
    out = wheel(out, p, c, 13.6, 2.62 + PI + PI / 34.0, 5.0, copper);
    out = wheel(out, p, d, 16.8, 0.86 + PI + PI / 42.0, 6.0, steel);
    out = wheel(out, p, a, 24.0, -0.72, 6.0, gilt);

    // The sun's light on the brass.
    let warmth = exp(-max(r - 15.0, 0.0) * 0.11);
    out.color += hex(0xFF9A2A) * 0.10 * warmth;
    out.glow += hex(0xFFA63C) * (0.42 * warmth + 0.10 * exp(-r * 0.05) * pow(0.5 + 0.5 * cos(angle * 24.0), 3.0));

    // Arms from the lowest to the highest.
    let mercury = at(30.0, 190.0);
    let venus = at(39.5, 128.0);
    let earth = at(39.5, -72.0);
    let mars = at(49.0, 158.0);
    let jupiter = at(58.5, 14.0);
    let saturn = at(49.0, -142.0);
    out = arm(out, p, 58.5, 14.0);
    out = arm(out, p, 49.0, -142.0);
    out = arm(out, p, 39.5, -72.0);
    out = arm(out, p, 49.0, 158.0);
    out = arm(out, p, 30.0, 190.0);

    // Mercury, Mars and the blue earth with its moon.
    var g = ball(p, mercury, 2.9);
    out = planet(out, p, mercury, 2.9, hex(0xC9CDD6), g);
    g = ball(p, mars, 4.4);
    out = planet(out, p, mars, 4.4, mix(hex(0xD8562E), hex(0x7E2A1C), smoothstep(0.4, 0.7, fbm(g.n.xy * 2.4 + 3.0, 4))), g);
    let moonring = length(p - earth) - 9.0;
    out = shade(out, abs(length(p - earth - vec2f(1.0, 1.4)) - 9.0) - 0.4, 0.5);
    out = over(out, brass(1.0), line(moonring, 0.55));
    g = ball(p, earth, 5.6);
    let land = smoothstep(0.50, 0.54, fbm(g.n.xy * 1.9 + 7.3, 5));
    let cloud = smoothstep(0.54, 0.72, fbm(vec2f(g.n.x * 2.0, g.n.y * 4.5) + 1.7, 5));
    out = planet(out, p, earth, 5.6, mix(mix(hex(0x1C6FD0), hex(0x4FA254), land), hex(0xF4F8FF), cloud), g);
    let moon = earth + 9.0 * vec2f(cos(0.5), sin(0.5));
    g = ball(p, moon, 1.7);
    out = planet(out, p, moon, 1.7, hex(0xE6E2D8), g);

    // Jupiter's bands.
    g = ball(p, jupiter, 9.0);
    let lat = (rot(0.2) * g.n.xy).y + 0.05 * (fbm(g.n.xy * vec2f(3.0, 9.0), 4) - 0.5);
    let bands = 0.5 + 0.5 * sin(lat * 13.0 + 0.8) * cos(lat * 5.0);
    out = planet(out, p, jupiter, 9.0, mix(hex(0xA85B34), hex(0xF7DDB4), smoothstep(0.2, 0.75, bands)), g);

    // Saturn: the ring passes behind the ball and in front of it.
    let q = rot(-0.38) * (p - saturn);
    let rho = length(vec2f(q.x, q.y / 0.34));
    let grade = length(vec2f(q.x, q.y / (0.34 * 0.34))) / max(rho, 0.5);
    let flat = max(8.6 - rho, rho - 13.4) / grade;
    var ring = brass(1.0);
    ring.color = mix(ring.color, hex(0xFFEBCB), 0.5);
    ring.color *= 1.0 - 0.7 * fill((abs(rho - 11.4) - 0.35) / grade);
    ring.height = 0.95;
    out = shade(out, length(vec2f(q.x - 1.0, (q.y - 2.4) / 0.34)) - 13.4, 0.35);
    out = over(out, ring, fill(flat));
    g = ball(p, saturn, 6.6);
    let stripe = 0.5 + 0.5 * sin((rot(-0.38) * g.n.xy).y * 17.0);
    let globe = planet(out, p, saturn, 6.6, mix(hex(0xD9A860), hex(0xF8E3B0), stripe), g);
    out = over(out, globe, fill(g.edge - 0.55));
    out = over(out, ring, fill(flat) * step(0.0, q.y));

    // Venus last, in front of the wheels.
    out = arm(out, p, 39.5, 128.0);
    g = ball(p, venus, 5.0);
    out = planet(out, p, venus, 5.0, mix(hex(0xE9B872), hex(0xFFF0CF), fbm(g.n.xy * vec2f(1.4, 3.4) + 2.0, 4)), g);

    // The dial around the sun, engraved with a scale.
    out = shade(out, length(s - vec2f(1.0, 1.6)) - 20.4, 0.7);
    var dial = ink(hex(0x070C22));
    dial.height = 0.75;
    out = over(out, dial, fill(r - 20.2));
    var bezel = brass(1.0);
    bezel.height = 1.0 - 0.3 * abs(r - 20.0);
    out = over(out, bezel, line(r - 20.0, 1.3));
    let turn = atan2(s.x, -s.y) / (PI / 12.0);
    let near = round(turn);
    let long = step(abs(near - 2.0 * round(near * 0.5)), 0.1);
    let tick = max(abs(turn - near) * (PI / 12.0) * r - 0.2, abs(r - 17.9) - mix(0.5, 0.95, long));
    var lit = ink(hex(0xFFD88A));
    lit.glow = hex(0xFFC050) * 0.45;
    out = over(out, lit, fill(tick) * step(abs(near), 10.1));
    out = plate(out, s - vec2f(0.0, 19.8), vec2f(8.6, 2.7));

    // The base plate with the name, held by two screws.
    let foot = p.y - 34.0;
    var base = ink(hex(0x070C22) + hex(0x10204C) * 0.35 * fbm(vec2f(p.x * 0.05, p.y * 1.5), 3));
    base.height = 0.6;
    out.color *= 1.0 - 0.55 * smoothstep(-3.5, 0.0, foot);
    out = over(out, base, fill(-foot));
    var edge = brass(1.0);
    edge.height = 0.95;
    out = over(out, edge, line(foot, 0.9));
    out = over(out, gold, line(foot - 1.7, 0.25));
    return out;
}
