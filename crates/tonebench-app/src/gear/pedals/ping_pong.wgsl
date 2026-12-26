// Match point: the ball comes at us out of the floodlights, over the net and past
// the crowd, on its way from bat to bat.

const BALL: vec2f = vec2f(0.0, -30.0);
const TABLE: f32 = 6.0;

// A bat: its blade's outline, and its handle.
fn bat(q: vec2f) -> vec2f {
    let blade = length(q * vec2f(1.0, 0.93)) - 17.0;
    let neck = max(abs(q.x) - 3.2 - 0.9 * smoothstep(20.0, 15.0, q.y), abs(q.y - 24.0) - 10.0);
    return vec2f(blade, neck);
}

fn paint(p: vec2f) -> Ink {
    let v = p - BALL;
    let r = length(v);
    // The hall: floodlights above, spectators as points out of focus.
    var out = ink(mix(hex(0x03101C), hex(0x0C4A5E), smoothstep(-62.0, 4.0, p.y)));
    for (var i = 0; i < 2; i++) {
        let scale = 7.5 - 3.0 * f32(i);
        let q = p / scale + 9.0 * f32(i);
        let c = floor(q);
        let h = hash22(c + 2.0);
        let d = distance(q, c + 0.3 + 0.4 * h) * scale;
        let size = scale * (0.12 + 0.20 * h.x);
        let on = step(0.45, h.y) * smoothstep(-2.0, -14.0, p.y) * smoothstep(-66.0, -40.0, p.y);
        let disc = smoothstep(size + 0.3, size - 0.3, d) * (0.5 + 0.5 * smoothstep(size - 1.0, size, d));
        let tint = mix(hex(0xFFB866), hex(0x64E0F0), step(0.5, hash21(c + 8.0)));
        out.color += tint * disc * on * 0.20;
        out.glow += tint * disc * on * 0.17;
    }
    for (var i = 0; i < 2; i++) {
        let s = f32(2 * i - 1);
        let q = p - vec2f(s * 44.0, -70.0);
        let beam = exp(-pow((q.x + s * 0.48 * q.y) / (3.0 + 0.24 * q.y), 2.0)) * exp(-q.y / 62.0);
        out.color += hex(0xBFF4FF) * beam * 0.26;
        out.glow += hex(0x9CEBFF) * beam * 0.22;
    }

    // The table, in perspective.
    if p.y > TABLE {
        let z = 9.0 / (p.y - TABLE + 5.0);
        let w = vec2f(p.x * z, z * 40.0);
        var top = ink(mix(hex(0x0A6E84), hex(0x063648), smoothstep(6.0, 40.0, p.y)));
        top.rough = 0.16;
        top.color *= 0.86 + 0.25 * fbm(vec2f(w.x * 0.5, w.y), 4);
        // Floodlights and the ball are mirrored in it.
        top.color += hex(0xFFD8A0) * exp(-abs(p.x) / 9.0) * exp(-(p.y - TABLE) / 14.0) * 0.40;
        top.glow = hex(0xFFB060) * exp(-abs(p.x) / 8.0) * exp(-(p.y - TABLE) / 11.0) * 0.26;
        out = over(out, top, 1.0);
        let chalk = min(abs(abs(p.x * z) - 118.0 * 0.12) / z - 0.6, abs(p.x) - 0.35);
        out = over(out, ink(hex(0xF4FBF6)), fill(chalk) * step(p.y, 60.0));
    }
    // The net.
    let net = max(abs(p.y - TABLE + 4.0) - 4.4, abs(p.x) - 71.0);
    let mesh = min(abs(fract(p.x / 1.7) - 0.5), abs(fract(p.y / 1.7) - 0.5)) * 1.7;
    out.color *= 1.0 - 0.35 * fill(net);
    out = over(out, ink(hex(0xCFE9EE) * 0.55), fill(net) * fill(0.12 - (0.85 - mesh)) * 0.8);
    var tape_ = ink(hex(0xFFFDF2));
    tape_.height = 0.8;
    out = over(out, tape_, fill(max(abs(p.y - TABLE + 8.2) - 0.75, abs(p.x) - 71.0)));
    out = over(out, plated(hex(0xDDEEF2), 0.9, 0.2), fill(max(abs(abs(p.x) - 70.6) - 0.9, abs(p.y - TABLE + 3.6) - 5.6)));

    // The bats, held up on both sides.
    for (var i = 0; i < 2; i++) {
        let s = f32(2 * i - 1);
        let q = rot(-s * 0.52) * (p - vec2f(s * 51.0, -31.0));
        let d = bat(q);
        let shadow = bat(q - rot(-s * 0.52) * vec2f(2.5, 4.0));
        out.color *= 1.0 - 0.55 * smoothstep(3.0, -1.0, min(shadow.x, shadow.y));
        out.glow *= 1.0 - 0.6 * smoothstep(3.0, -1.0, min(shadow.x, shadow.y));
        let grain = fbm(vec2f(q.x * 2.6, q.y * 0.10), 4);
        var handle = ink(mix(hex(0xA8622C), hex(0xF0C078), grain) * mix(1.05, 0.45, smoothstep(-2.0, 4.0, q.x)));
        handle.height = 0.95;
        out = over(out, handle, fill(d.y));
        out = over(out, ink(hex(0x20120C)), fill(d.y) * step(0.80, fract((q.y + q.x * 0.35) * 0.32)) * step(20.0, q.y));
        out = over(out, ink(mix(hex(0xB57438), hex(0xF5D090), grain)), fill(d.x));
        // Rubber: red on one side, black on the other, with fine pimples.
        let rubber = max(d.x + 1.1, q.y - 13.4);
        let pimple = length(fract(rot(0.785) * q / 1.25) - 0.5);
        let shine = smoothstep(-14.0, 14.0, dot(p - vec2f(s * 51.0, -31.0), vec2f(-0.45, -0.89)));
        let dye = select(hex(0xD8261C), hex(0x23262E), i == 1);
        var face_ = ink(dye * (0.42 + 0.95 * shine) * (0.88 + 0.22 * smoothstep(0.4, 0.2, pimple)));
        face_.height = 0.75 + 0.12 * smoothstep(0.42, 0.25, pimple);
        face_.rough = 0.45;
        out = over(out, face_, fill(rubber));
        out = over(out, ink(hex(0xFFF3D8) * 0.8), fill(abs(rubber) - 0.18) * 0.6);
    }

    // The way of the ball, from bat to bat: it grows as it comes nearer.
    for (var i = 0; i < 2; i++) {
        let side = f32(2 * i - 1);
        for (var k = 0; k < 9; k++) {
            let t = f32(k) / 9.0;
            let at = vec2f(side * mix(41.0, 9.0, t), -37.0 - 17.0 * sin(PI * mix(0.12, 0.62, t)));
            let size = mix(0.7, 2.4, t);
            var ghost = ink(mix(hex(0xF08A3C), hex(0xFFE0B0), t));
            ghost.glow = hex(0xFF9A40) * mix(0.35, 0.9, t);
            ghost.height = 0.85;
            out = over(out, ghost, fill(distance(p, at) - size) * mix(0.35, 0.95, t));
        }
    }

    // The ball itself, a sphere of light around the knob.
    let halo = exp(-max(r - 16.0, 0.0) / 5.0);
    out.color += hex(0xFFB060) * halo * 0.30;
    out.glow += hex(0xFF9A40) * halo * 0.50;
    let n = v / 16.5;
    let lit = smoothstep(-1.0, 0.9, dot(n, vec2f(-0.45, -0.89)));
    var ball = ink(mix(hex(0xB04A10), hex(0xFFD39A), lit));
    ball.glow = mix(hex(0x8A2C04), hex(0xFFB868), lit) * 0.55;
    ball.height = 0.4 + 0.6 * sqrt(max(1.0 - dot(n, n), 0.0));
    ball.rough = 0.3;
    out = over(out, ball, fill(r - 16.5));
    out = over(out, ink(hex(0x5A2408)), fill(abs(r - 14.9) - 0.12));

    let calm = smoothstep(10.0, 19.0, p.y);
    out.color *= mix(1.0, 0.42, calm);
    out.glow *= mix(1.0, 0.3, calm);
    let dark = hex(0x051A24);
    let rim = hex(0xFFE3B8);
    out = over(out, ink(hex(0x2A1006)), fill(r - 12.7));
    let tab = box(v - vec2f(0.0, 15.8), vec2f(6.6, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(rim, 0.95, 0.2), line(tab, 0.5));
    let halves = array(11.0, 7.4, 7.6, 6.6, 5.6, 5.4);
    for (var i = 0; i < 6; i++) {
        out = knob_well(out, p - vec2f(-60.0 + 24.0 * f32(i), 23.5), 6.6, halves[i], dark, rim);
    }
    return out;
}
