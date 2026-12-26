// A corridor of identical frames, each an exact copy of the one before, with the
// pulse that runs along its walls. Circuit traces lead away from it.

const EYE: vec2f = vec2f(0.0, -18.5);
const FRAME: vec2f = vec2f(33.0, 36.0);
const NEXT: f32 = 0.765;

fn paint(p: vec2f) -> Ink {
    let v = p - EYE;
    let cyan = hex(0x3CF5E0);
    let blue = hex(0x2A7BFF);

    // The board around the corridor: gold traces on dark solder mask.
    var out = ink(mix(hex(0x04121A), hex(0x0A2A36), fbm(p * 0.05, 4)));
    out.rough = 0.25;
    let g = p / 3.3;
    let cell = floor(g);
    let q = g - cell - 0.5;
    let kind = hash21(cell + 3.0);
    // Mostly straight runs, with a few bends and pads.
    let lane = hash1(cell.x + 5.0);
    var trace_ = abs(q.x) - 0.075;
    if lane > 0.60 {
        trace_ = abs(q.y) - 0.075;
    }
    if kind > 0.80 {
        trace_ = min(trace_, abs(length(q) - 0.24) - 0.085);
    }
    var copper = plated(hex(0xD9A650), 0.65, 0.25);
    copper.glow = cyan * 0.05;
    out = over(out, copper, fill(trace_ * 3.3) * step(0.16, kind) * 0.8);
    if kind > 0.80 {
        out = over(out, ink(hex(0x020608)), fill((length(q) - 0.15) * 3.3));
    }

    let d0 = box(v, FRAME, 3.0);
    out.color *= mix(0.25, 1.0, smoothstep(1.0, 6.0, d0));
    if d0 < 4.0 {
        // Walls, floor and ceiling between the frames.
        let k = max(abs(v.x) / FRAME.x, abs(v.y) / FRAME.y);
        let depth = log(max(k, 0.02)) / log(NEXT);
        let is_side = abs(v.x) / FRAME.x > abs(v.y) / FRAME.y;
        let across = select(v.x / FRAME.x, v.y / FRAME.y, is_side) / max(k, 0.02);
        let near = exp(-depth * 0.17);
        var wall = ink(mix(hex(0x02060C), hex(0x0B2436), near * (0.55 + 0.45 * abs(across))));
        wall.rough = 0.12;
        wall.height = 0.2;
        // Panel seams.
        let seam = abs(fract(across * 3.0 + 0.5) - 0.5) / 3.0 * k * 34.0;
        wall.glow = blue * 0.35 * fill(seam - 0.09) * near;
        if is_side {
            // The pulse: a burst of samples between each pair of frames.
            let bars = depth * 16.0;
            let n = floor(bars) + 0.5;
            let s = fract((n - 0.5) / 16.0 + 0.001);
            let burst = pow(sin(s * PI), 1.6) * (0.30 + 0.70 * abs(sin(n * 2.4 + 0.6 * sin(n))));
            // Every copy is a little quieter.
            let loud = 0.74 * pow(0.86, floor(depth)) * burst + 0.015;
            let bar = step(abs(across), loud) * step(abs(fract(bars) - 0.5), 0.33);
            wall.color = mix(wall.color, cyan * 0.8, bar * near);
            wall.glow += mix(cyan, blue, abs(across) / 0.8) * bar * near * 0.95;
        } else {
            // The floor and the ceiling mirror the frames.
            let mirror = pow(0.5 + 0.5 * cos(depth * TAU), 5.0);
            wall.glow += cyan * 0.30 * mirror * near * smoothstep(1.0, 0.4, abs(across));
        }
        out = over(out, wall, fill(d0));

        for (var i = 7; i >= 0; i--) {
            let s = pow(NEXT, f32(i));
            let d = box(v / s, FRAME, 3.0) * s;
            let loud = pow(0.90, f32(i));
            // Light spills from each frame onto the walls.
            out.glow += mix(cyan, blue, f32(i) / 8.0) * 0.22 * exp(-abs(d) / (2.6 * s)) * loud * step(d0, 0.0);
            var steel = plated(mix(hex(0x5E7E8E), hex(0xDDF4FF), smoothstep(0.6, -0.6, (v.y + v.x * 0.4) / 36.0)), 0.95 - 0.08 * f32(i), 0.2);
            steel.color *= loud;
            out = over(out, steel, line(d + 0.2 * s, 3.4 * s));
            out = over(out, ink(hex(0x03080C)), line(d + 0.2 * s, 1.9 * s));
            var tube = ink(mix(hex(0xE8FFFB), cyan, 0.35));
            tube.glow = mix(cyan, vec3f(1.0), 0.30) * loud;
            tube.height = 0.9;
            out = over(out, tube, line(d + 0.2 * s, 0.95 * s));
        }
    }
    let r = length(v);
    out.glow += cyan * 0.55 * exp(-max(r - 13.0, 0.0) / 4.5) * step(12.0, r) * step(d0, 0.0);

    let calm = smoothstep(18.5, 25.0, p.y);
    out.color *= mix(1.0, 0.30, calm);
    out.glow *= mix(1.0, 0.3, calm);
    let dark = hex(0x041018);
    let rim = hex(0xA8F2EA);
    out = over(out, ink(dark), fill(r - 13.4));
    out = over(out, plated(rim, 0.95, 0.15), line(r - 13.4, 1.0));
    let tab = box(v - vec2f(0.0, 16.0), vec2f(6.6, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(rim, 0.95, 0.2), line(tab, 0.5));
    let halves = array(11.0, 6.8, 5.4, 9.8, 6.6, 5.6);
    for (var i = 0; i < 6; i++) {
        let x = select(-47.0, 47.0, i > 2);
        out = knob_well(out, p - vec2f(x, -43.5 + 28.5 * f32(i % 3)), 6.2, halves[i], dark, rim);
    }
    return out;
}
