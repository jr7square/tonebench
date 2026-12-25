// A speaker cabinet: the cone shows through a punched steel grille.

fn speaker(p: vec2f, radius: f32) -> Ink {
    let r = length(p) / radius;
    let a = atan2(p.y, p.x);
    // Baffle board.
    var out = ink(hex(0x0A0908) * (0.7 + 0.6 * fbm(p * 0.09, 4)));
    // Steel frame with bolts.
    var steel = ink(hex(0x8C9098));
    steel.foil = 1.0;
    steel.rough = 0.3;
    steel.height = 0.8;
    out = over(out, steel, fill((r - 1.0) * radius));
    let turn = PI / 4.0;
    let b = (fract(a / turn) - 0.5) * turn;
    let bolt = length(vec2f(cos(b), sin(b)) * r - vec2f(0.945, 0.0)) * radius;
    out = over(out, ink(hex(0x08080A)), fill(bolt - 1.9));
    out = over(out, steel, fill(bolt - 1.3));
    // Rolled rubber edge, light from the upper left.
    let light = dot(normalize(p + 1e-4), normalize(vec2f(-0.6, -0.8)));
    let roll = (r - 0.82) / 0.075;
    var rubber = ink(hex(0x101012) + vec3f(0.10, 0.10, 0.11) * pow(max(1.0 - abs(roll - 0.35 * light), 0.0), 3.0));
    out = over(out, rubber, fill((r - 0.895) * radius));
    // Paper cone: ribs and fibres, darker towards the middle.
    let slope = 0.5 - 0.5 * light;
    let rib = 0.5 + 0.5 * cos(r * radius * 1.1);
    let fibre = fbm(vec2f(a * 14.0, r * 3.0), 4);
    var cone = ink(mix(hex(0x2A211C), hex(0x8F7C68), pow(slope, 1.3)) * (0.35 + 0.85 * r) * (0.8 + 0.35 * fibre)
        * (0.86 + 0.14 * rib));
    cone.rough = 0.6;
    cone.glow = hex(0xFF7A22) * 0.17 * pow(r / 0.75, 4.0);
    out = over(out, cone, fill((r - 0.745) * radius));
    // Metal dust cap.
    let cap = (r - 0.27) * radius;
    out.color *= 1.0 - 0.6 * smoothstep(7.0, 0.0, cap);
    var gold = ink(hex(0xE2B468) * (0.75 + 0.45 * light * r / 0.27));
    gold.foil = 1.0;
    gold.rough = 0.2;
    gold.height = sqrt(max(1.0 - pow(r / 0.27, 2.0), 0.0));
    return over(out, gold, fill(cap));
}

// Distance to the nearest hole of a hexagonal pattern, less its radius.
fn holes(p: vec2f, pitch: f32, radius: f32) -> f32 {
    let cell = vec2f(pitch, pitch * 1.7320508);
    let a = (fract(p / cell) - 0.5) * cell;
    let b = (fract(p / cell + 0.5) - 0.5) * cell;
    return sqrt(min(dot(a, a), dot(b, b))) - radius;
}

fn paint(p: vec2f) -> Ink {
    let top = -HALF.y + 11.0;
    let bottom = HALF.y - 57.0;
    let middle = 0.5 * (top + bottom);
    let half = vec2f(HALF.x - 11.0, 0.5 * (bottom - top));
    let window = box(p - vec2f(0.0, middle), half, 6.0);
    var out = ink(vec3f(0.0));
    out.cover = 0.0;

    // As many speakers as fit side by side.
    let across = 2.0 * half.y - 9.0;
    let count = max(floor((2.0 * half.x) / (across + 5.0)), 1.0);
    let wide = 2.0 * half.x / count;
    let x = (fract((p.x + half.x) / wide) - 0.5) * wide;
    var inner = speaker(vec2f(x, p.y - middle), 0.5 * across);
    // Lamps behind the grille along the edge.
    let rim = exp(window / 9.0);
    inner.color += hex(0xFF7A22) * rim * 0.012;
    inner.glow += hex(0xFF6A14) * rim * 0.30;

    // The grille, and the shadow it throws on what is behind.
    let shade = holes(p + vec2f(-0.7, -0.9), 4.6, 2.05);
    inner.color *= mix(0.45, 1.0, smoothstep(0.5, -0.5, shade));
    let hole = holes(p, 4.6, 2.05);
    var steel = ink(hex(0x1B1B1F));
    steel.foil = 0.7;
    steel.rough = 0.35;
    steel.height = 0.4 + 0.5 * smoothstep(0.0, 0.5, hole);
    inner = over(inner, steel, 1.0 - fill(hole));
    inner.color *= 0.3 + 0.7 * smoothstep(0.0, 7.0, -box(p - vec2f(2.0, middle + 3.0), half, 6.0));
    out = over(out, inner, fill(window));

    var gold = ink(hex(0xDDB062));
    gold.foil = 1.0;
    gold.rough = 0.22;
    gold.height = 0.5 + 0.5 * smoothstep(1.6, 0.0, abs(window));
    out = over(out, gold, fill(abs(window) - 1.5));
    out = over(out, ink(hex(0x030303)), line(window + 1.9, 0.6));

    let c = HALF - abs(p);
    let guard = max(max(c.x, c.y) - 17.0, (c.x + c.y) - 23.0);
    let rivet = length(c - vec2f(8.0)) - 1.4;
    gold.height = 0.7 + 0.3 * smoothstep(0.2, -0.9, rivet);
    out = over(out, gold, fill(guard));
    out = over(out, ink(hex(0x050403)), line(rivet, 0.3) * fill(guard) * 0.8);
    out = over(out, ink(hex(0x050403)), line(guard, 0.35) * 0.8);
    return out;
}
