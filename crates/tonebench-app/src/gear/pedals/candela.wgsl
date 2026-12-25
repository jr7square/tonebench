// An old laboratory after dark. A lamp glows on its brass stand, glassware on the
// shelves catches the light, and a small photocell on the bench looks at it.

const LAMP: vec2f = vec2f(0.0, -37.0);

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.85;
    return out;
}

fn brass(x: f32) -> Ink {
    // A turned column: `x` runs from -1 to 1 across it.
    let c = clamp(x, -1.0, 1.0);
    let light = 0.35 + 0.9 * pow(max(1.0 - abs(c + 0.35), 0.0), 1.5) + 0.35 * pow(max(c, 0.0), 6.0);
    var out = foil(hex(0xE8B25C) * light);
    out.height = 0.5 + 0.4 * sqrt(1.0 - c * c);
    return out;
}

// Glass filled with `liquid` up to the height `level`. `d` is its outline.
fn vessel(under: Ink, p: vec2f, d: f32, level: f32, liquid: vec3f) -> Ink {
    var out = under;
    let warm = exp(-distance(p, LAMP) / 40.0);
    var glass = ink(out.color * 0.8 + hex(0x9CC7B4) * 0.06);
    glass.rough = 0.1;
    glass.height = 0.6;
    out = over(out, glass, fill(d));
    let full = max(d + 0.5, level - p.y);
    var fluid = ink(liquid * (0.45 + 1.1 * warm) * (0.7 + 0.5 * smoothstep(-3.0, 0.0, d)));
    fluid.rough = 0.1;
    fluid.height = 0.6;
    fluid.glow = liquid * 0.10 * warm;
    out = over(out, fluid, fill(full));
    out = over(out, ink(liquid * 1.6 + 0.12), line(p.y - level, 0.25) * fill(d + 0.5));
    out = over(out, foil(mix(hex(0x6F9A8B), hex(0xFFE4B0), warm)), line(d, 0.3) * 0.85);
    return out;
}

fn flask(p: vec2f, s: f32) -> f32 {
    // Conical, foot at zero.
    let t = clamp(-p.y / (8.6 * s), 0.0, 1.0);
    let half = mix(4.0 * s, 1.15 * s, t);
    let cone = max(abs(p.x) - half, max(p.y, -p.y - 8.6 * s)) - 0.25;
    let neck = box(p - vec2f(0.0, -10.2 * s), vec2f(1.15 * s, 2.4 * s), 0.3);
    let lip = box(p - vec2f(0.0, -12.5 * s), vec2f(1.7 * s, 0.4 * s), 0.3);
    return min(min(cone, neck), lip);
}

fn round_flask(p: vec2f, s: f32) -> f32 {
    let ball = length(p - vec2f(0.0, -4.0 * s)) - 4.1 * s;
    let neck = box(p - vec2f(0.0, -9.6 * s), vec2f(1.05 * s, 3.4 * s), 0.3);
    let lip = box(p - vec2f(0.0, -12.9 * s), vec2f(1.6 * s, 0.4 * s), 0.3);
    return min(min(ball, neck), lip);
}

fn bottle(p: vec2f, s: f32) -> f32 {
    let body = box(p - vec2f(0.0, -4.4 * s), vec2f(2.7 * s, 4.4 * s), 1.0);
    let neck = box(p - vec2f(0.0, -9.8 * s), vec2f(1.0 * s, 1.8 * s), 0.3);
    let stopper = box(p - vec2f(0.0, -12.0 * s), vec2f(1.5 * s, 1.0 * s), 0.7);
    return min(min(body, neck), stopper);
}

fn paint(p: vec2f) -> Ink {
    let ray = distance(p, LAMP);
    // Panelled wall in bottle green.
    let board = p.x / 7.8;
    let groove = abs(board - round(board)) * 7.8;
    let paint_ = 0.8 + 0.35 * fbm(vec2f(p.x * 0.5, p.y * 0.05), 4);
    var out = ink(hex(0x1D4238) * paint_ * mix(0.45, 1.0, smoothstep(0.05, 0.5, groove)));
    out.color *= 0.22 + 2.6 * exp(-ray / 20.0);
    out.color += hex(0xFFB45A) * 0.55 * exp(-ray / 13.0);
    out.height = 0.3;

    // Two shelves on either side.
    for (var i = 0; i < 2; i++) {
        let y = -39.0 + 22.0 * f32(i);
        let shelf = box(vec2f(abs(p.x) - 38.0, p.y - y - 1.0), vec2f(17.0, 1.0), 0.3);
        out.color *= mix(0.35, 1.0, smoothstep(0.0, 5.0, max(shelf, 0.0) + 9.0 * step(p.y, y)));
        let grain = 0.65 + 0.6 * noise(vec2f(p.x * 0.3, p.y * 4.0));
        var wood = ink(hex(0x7A4726) * grain * (0.35 + 2.0 * exp(-ray / 24.0)));
        wood.height = 0.7;
        out = over(out, wood, fill(shelf));
        out = over(out, foil(hex(0xFFD08A)), fill(max(abs(p.y - y - 0.15) - 0.14, shelf)) * 0.8 * exp(-ray / 40.0));
        let bracket = max(abs(abs(p.x) - 40.0) - 0.45, max(y + 1.5 - p.y, p.y - y - 5.0));
        out = over(out, ink(hex(0x1A130D)), fill(bracket));
    }
    out = vessel(out, p, flask(p - vec2f(-37.5, -39.2), 1.0), -43.5, hex(0x2C7FB8));
    out = vessel(out, p, bottle(p - vec2f(-27.0, -39.2), 0.95), -44.6, hex(0xB6562B));
    out = vessel(out, p, round_flask(p - vec2f(28.0, -39.2), 0.95), -43.2, hex(0x3FA66B));
    out = vessel(out, p, bottle(p - vec2f(38.5, -39.2), 1.05), -45.5, hex(0x5B4B9E));
    out = vessel(out, p, round_flask(p - vec2f(-38.5, -17.2), 1.0), -21.0, hex(0xD9A62E));
    out = vessel(out, p, bottle(p - vec2f(-28.0, -17.2), 0.9), -21.8, hex(0x2A8C86));
    out = vessel(out, p, bottle(p - vec2f(28.0, -17.2), 0.85), -22.4, hex(0xA83A3A));
    out = vessel(out, p, flask(p - vec2f(38.0, -17.2), 1.05), -21.5, hex(0x3E9AC4));

    // The bench, with the lamp's light on it.
    let edge = -3.0;
    let grain = fbm(vec2f(p.x * 0.05, p.y * 1.1 + 2.0 * fbm(p * vec2f(0.03, 0.1), 3)), 5);
    var top = ink(mix(hex(0x3A1C10), hex(0x8A4B27), grain));
    let pool = exp(-length((p - vec2f(0.0, edge + 1.0)) * vec2f(0.55, 2.2)) / 9.0);
    top.color *= 0.5 + 1.5 * pool;
    top.rough = 0.25;
    top.height = 0.5;
    out = over(out, top, fill(edge - p.y));

    // Rays in foil, between the glass and the shelves.
    let w = p - LAMP;
    let a = atan2(w.x, -w.y) / (TAU / 32.0);
    let nth = round(a);
    let even = step(abs(nth / 2.0 - round(nth / 2.0)), 0.1);
    let reach = mix(20.0, 23.5, even);
    let spoke = abs(a - nth) * (TAU / 32.0) * ray - 0.26 * (1.0 - (ray - 16.5) / (reach - 15.0));
    let rays = max(spoke, max(16.8 - ray, ray - reach));
    out = over(out, foil(hex(0xFFDFA0)), fill(rays) * step(p.y, -28.0));

    // The stand: foot, column with rings, socket.
    let y = p.y;
    var half = 1.3;
    half = select(half, 2.6, abs(y + 10.8) < 0.7);
    half = select(half, 2.1, abs(y + 13.4) < 0.5);
    half = select(half, mix(4.6, 5.0, (y + 21.6) / 5.0), y > -21.6 && y < -16.6);
    half = select(half, 3.2, y >= -16.6 && y < -14.9);
    half = select(half, 3.0 + 7.0 * smoothstep(-7.6, -4.6, y), y > -7.6);
    half = select(half, 10.6, y > -4.4);
    let column = max(abs(p.x) - half, max(-21.6 - y, y + 2.6));
    var metal = brass(p.x / half);
    // Knurls on the socket, and a gap under every ring.
    let knurl = 0.8 + 0.3 * sin(asin(clamp(p.x / half, -1.0, 1.0)) * 26.0);
    metal.color *= select(1.0, knurl, y > -20.8 && y < -17.4);
    out.color *= mix(0.4, 1.0, smoothstep(0.0, 3.0, max(column, 0.0) + 6.0 * step(y, -22.0)));
    out = over(out, metal, fill(column));

    // Photocell on the bench: a disc in a ring that faces the lamp.
    let c = p - vec2f(21.5, -8.0);
    let post = max(abs(c.x) - 0.7, max(-c.y, c.y - 5.2));
    out = over(out, brass(c.x / 0.7), fill(post));
    out = over(out, brass(c.x / 3.4), fill(max(abs(c.x) - 3.4, abs(c.y - 5.0) - 0.7)));
    let cell = length(c * vec2f(1.15, 1.0));
    out = over(out, foil(hex(0xE0A750)), fill(cell - 4.3));
    var selenium = ink(mix(hex(0x54606E), hex(0x1B2028), smoothstep(-3.0, 3.5, c.x + 0.6 * c.y)));
    selenium.rough = 0.15;
    selenium.color += hex(0xFFC777) * 0.7 * exp(-length(c - vec2f(-1.6, -1.6)) / 0.9);
    out = over(out, selenium, fill(cell - 3.4));
    let comb = abs(fract(c.y * 0.9) - 0.5) / 0.9;
    out = over(out, foil(hex(0xF1D09A)), fill(max(comb - 0.09, cell - 2.9)) * 0.7);
    // And its wire back to the stand.
    let sag = -3.6 + 0.012 * pow(p.x - 14.0, 2.0);
    out = over(out, ink(hex(0x23120B)), fill(max(abs(p.y - sag) - 0.32, abs(p.x - 14.0) - 5.6)));

    // The bulb.
    let ball = ray - 14.0;
    let t = clamp((p.y + 27.5) / 6.0, 0.0, 1.0);
    let neck = max(abs(p.x) - mix(10.4, 4.3, smoothstep(0.0, 1.0, t)), max(-28.5 - p.y, p.y + 21.4));
    let glass = min(ball, neck);
    var inside = ink(mix(hex(0xFFE9B0), hex(0x8A4A17), smoothstep(0.0, 14.5, ray)));
    inside.glow = hex(0xFFC468) * 0.55 * exp(-ray / 9.0);
    inside.rough = 0.08;
    inside.height = 0.95 - 0.35 * smoothstep(4.0, 14.0, ray);
    out = over(out, inside, 0.93 * fill(glass));
    // Its mount: a glass stem and two wires.
    let stem = max(abs(p.x) - 1.5 - 0.10 * (p.y + 26.0), max(-29.0 - p.y, p.y + 21.6));
    out = over(out, ink(hex(0xD98F4A)), 0.7 * fill(stem));
    let q = vec2f(abs(p.x), p.y);
    let wire = min(segment(q, vec2f(0.8, -27.0), vec2f(5.4, -33.0)), segment(q, vec2f(0.8, -22.0), vec2f(0.8, -27.0))) - 0.2;
    out = over(out, ink(hex(0x4A2510)), fill(wire));
    // A carbon thread in loops.
    var thread = 99.0;
    var before = vec2f(5.4, -33.0);
    for (var i = 1; i <= 28; i++) {
        let s = f32(i) / 28.0;
        let turn = (s * 3.0) * TAU;
        let next = vec2f(5.4 * cos(PI * s) + 1.7 * sin(turn), -33.0 - 9.5 * sin(PI * s) + 2.0 * (1.0 - cos(turn)) * 0.8);
        thread = min(thread, segment(p, before, next));
        before = next;
    }
    var hot = ink(hex(0xFFFFF0));
    hot.glow = hex(0xFFE6A8);
    hot.height = 1.0;
    out.color += hex(0xFFDD90) * 0.75 * exp(-max(thread, 0.0) / 0.9) * fill(ball);
    out.glow += hex(0xFFC060) * 0.5 * exp(-max(thread, 0.0) / 1.6) * fill(ball);
    out = over(out, hot, fill(thread - 0.32));
    // Reflections of a window, and the rim.
    let pane = max(abs(length(w + vec2f(-1.0, -1.0)) - 11.6) - 0.9, abs(atan2(-w.y, -w.x) - 0.75) - 0.42);
    let bar = abs(atan2(-w.y, -w.x) - 0.75) - 0.03;
    out.color = mix(out.color, vec3f(1.0, 0.97, 0.9), 0.62 * fill(pane) * (1.0 - fill(bar * 10.0)));
    out = over(out, foil(hex(0xFFE9BE)), line(glass, 0.35));
    out = over(out, foil(hex(0xFFE9BE)), fill(length(w + vec2f(0.0, 14.4)) - 0.9));

    // The bench's front: dark mahogany behind a brass moulding.
    let front = 0.6;
    let curl = fbm(vec2f(p.x * 0.035, p.y * 0.22) + 1.6 * fbm(p * vec2f(0.03, 0.07) + 4.0, 3), 5);
    var panel = ink(mix(hex(0x1D0D08), hex(0x4F2414), smoothstep(0.3, 0.75, curl)));
    panel.rough = 0.22;
    panel.height = 0.4;
    out = over(out, panel, fill(front - p.y));
    out.color *= mix(0.4, 1.0, smoothstep(0.0, 3.0, abs(p.y - front - 0.5)));
    out = over(out, brass((p.y - front) / 0.9), fill(abs(p.y - front) - 0.9));
    let frame = box(p - vec2f(0.0, 31.5), vec2f(43.0, 27.4), 2.0);
    out = over(out, foil(hex(0xB8803C)), line(frame, 0.35) + line(frame + 1.1, 0.18));

    let knobs = array(vec4f(-29.0, 11.5, 8.5, 12.2), vec4f(0.0, 11.5, 6.6, 11.4), vec4f(29.0, 11.5, 8.5, 6.8));
    for (var i = 0; i < 3; i++) {
        let k = knobs[i];
        let v = p - k.xy;
        let l = length(v);
        let label = box(v - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.4), 0.5);
        let plate = min(l - k.z - 2.6, label);
        out.color *= mix(0.4, 1.0, smoothstep(0.0, 2.6, plate));
        var dark = ink(hex(0x140C08));
        dark.height = 0.6;
        out = over(out, dark, fill(plate));
        out = over(out, foil(hex(0xE3AE60)), line(plate, 0.45));
        let n = atan2(v.x, -v.y) / (PI / 12.0);
        let off = abs(n - round(n)) * (PI / 12.0) * l;
        let whole = step(abs(round(n) / 2.0 - round(round(n) / 2.0)), 0.1);
        out = over(out, foil(hex(0xFFDDA0)), fill(max(off - 0.14, abs(l - k.z - 1.5 + 0.2 * whole) - 0.3 - 0.3 * whole)) * step(abs(round(n)), 10.1));
    }
    return out;
}
