// The table from the side of the net: a ball crosses it in ever lower arcs.

const TABLE: f32 = -8.0;

fn bat(p: vec2f, at: vec2f, turn: f32, rubber: u32) -> Ink {
    let q = rot(turn) * (p - at);
    let blade = length(q * vec2f(1.0, 0.94)) - 9.6;
    let grip = box(q - vec2f(0.0, 13.0), vec2f(1.8, 5.2), 0.9);
    let whole = min(blade, grip);
    var out = ink(hex(0xD9A766) * (0.8 + 0.4 * noise(vec2f(q.x * 2.0, q.y * 0.3))));
    out.height = 0.7;
    var red = ink(hex(rubber) * (1.1 - 0.018 * length(q + vec2f(3.0, 4.0))));
    red.height = 0.85;
    red.rough = 0.7;
    out = over(out, red, fill(max(blade + 0.7, q.y - 7.0)));
    out.cover = fill(whole);
    return out;
}

fn paint(p: vec2f) -> Ink {
    // A calm hall.
    var c = mix(hex(0x0D3444), hex(0x1C6172), smoothstep(-64.0, -8.0, p.y));
    c += hex(0x2F8290) * 0.35 * exp(-0.0012 * dot(p - vec2f(0.0, -30.0), p - vec2f(0.0, -30.0)));
    var out = ink(c);

    // The path: arcs that land left and right in turn, each lower.
    let lands = array(-52.0, 40.0, -32.0, 24.0, -16.0);
    let tops = array(44.0, 33.0, 24.0, 16.5);
    for (var k = 0; k < 4; k++) {
        let a = lands[k];
        let b = lands[k + 1];
        let t = (p.x - a) / (b - a);
        if t < -0.02 || t > 1.02 {
            continue;
        }
        let y = TABLE - 2.0 - 4.0 * tops[k] * t * (1.0 - t);
        let slope = 4.0 * tops[k] * (1.0 - 2.0 * t) / (b - a);
        let d = abs(p.y - y) / sqrt(1.0 + slope * slope);
        let along = abs(b - a) * t * sqrt(1.0 + 0.3 * slope * slope);
        let fade = pow(0.74, f32(k));
        let dash = smoothstep(0.30, 0.22, abs(fract(along / 3.6) - 0.5));
        var trail = ink(mix(hex(0x5BB0B5), hex(0xFFE9C2), fade));
        trail.glow = hex(0xFFC98A) * 0.25 * fade;
        out = over(out, trail, fill(d - 0.42) * dash);
        // A ball near the top of each arc.
        let at = 0.5 + 0.16 * select(-1.0, 1.0, k % 2 == 0);
        let ball = p - vec2f(mix(a, b, at), TABLE - 2.0 - 4.0 * tops[k] * at * (1.0 - at));
        let light = clamp(0.9 - 0.13 * length(ball + vec2f(0.9, 1.1)), 0.0, 1.0);
        var white = ink(mix(hex(0xF08A2C), hex(0xFFE3B0), light));
        white.height = 0.9;
        white.glow = hex(0xFF9A3C) * 0.22 * fade;
        out = over(out, white, fill(length(ball) - 2.9 + 0.35 * f32(k)) * (0.45 + 0.55 * fade));
    }
    let left = bat(p, vec2f(-60.0, -27.0), 0.5, 0xC8372Du);
    out = over(out, left, left.cover);
    let right = bat(p, vec2f(60.0, -27.0), -0.5, 0x1F2A33u);
    out = over(out, right, right.cover);

    // The table's edge and the net.
    let net = p - vec2f(0.0, TABLE - 5.0);
    let mesh = min(abs(fract(net.x) - 0.5), abs(fract(net.y) - 0.5));
    out = over(out, ink(hex(0xDDEBEA)), fill(box(net, vec2f(0.9, 5.0), 0.2)) * (0.45 + 0.55 * step(mesh, 0.18)));
    out = over(out, ink(hex(0xFFFFFF)), fill(box(net + vec2f(0.0, 5.0), vec2f(1.2, 0.6), 0.2)));
    var top = ink(hex(0x0E3B4A) * (0.9 + 0.2 * fbm(p * 0.05, 4)));
    top.height = 0.6;
    out = over(out, top, fill(TABLE - p.y));
    var edge = ink(hex(0xFFF6E3));
    edge.height = 0.75;
    return over(out, edge, fill(abs(p.y - TABLE - 0.8) - 0.8));
}
