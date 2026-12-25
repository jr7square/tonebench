// Three ribbons of light, a third of a turn apart, plaited together.

const MIDDLE: f32 = -2.5;

fn paint(p: vec2f) -> Ink {
    var c = mix(hex(0x1D2350), hex(0x101430), smoothstep(-62.0, 62.0, p.y));
    c *= 0.93 + 0.14 * fbm(p * 0.03, 4);
    var out = ink(c);
    let colors = array(0x4FD6E8u, 0x8E7BFFu, 0xFF8FA8u);
    // Drawn twice: what is behind first.
    for (var pass_ = 0; pass_ < 2; pass_++) {
        for (var k = 0; k < 3; k++) {
            let turn = TAU * (p.x / 74.0 + f32(k) / 3.0);
            let front = cos(turn);
            if (front >= 0.0) != (pass_ == 1) {
                continue;
            }
            let y = MIDDLE + 10.5 * sin(turn);
            let slope = 10.5 * TAU / 74.0 * cos(turn);
            let d = (p.y - y) / sqrt(1.0 + slope * slope);
            // It twists as it winds.
            let half = 3.4 + 1.5 * front;
            let across = d / half;
            let tone = hex(colors[k]);
            let fold = 0.62 + 0.38 * cos(across * 2.2 - 0.9) + 0.10 * sin(across * 14.0);
            var silk = ink(tone * fold * mix(0.42, 1.0, 0.5 + 0.5 * front));
            silk.height = 0.55 + 0.2 * front;
            silk.rough = 0.3;
            silk.glow = tone * 0.16 * fold * (0.6 + 0.4 * front);
            let shade = smoothstep(half + 3.2, half, abs(d - 1.0));
            out.color *= 1.0 - 0.38 * shade * f32(pass_);
            out.glow *= 1.0 - 0.5 * shade * f32(pass_);
            out = over(out, silk, fill(abs(d) - half));
        }
    }
    return out;
}
