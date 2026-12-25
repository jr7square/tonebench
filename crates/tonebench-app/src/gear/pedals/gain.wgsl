// A rainbow ribbon makes a loop around the knob in front of a cream sunburst.

const HUB: vec2f = vec2f(0.0, -15.0);
const LOOP: f32 = 35.5;
const HALF_RIBBON: f32 = 6.5;

// Stripes across the ribbon, from the inside of the loop to the outside.
fn ribbon(across: f32) -> Ink {
    let stripes = array(hex(0xFFD98A), hex(0xF5A623), hex(0xE8641B), hex(0xB02E16), hex(0x4A170E));
    let t = clamp((across + HALF_RIBBON) / (2.0 * HALF_RIBBON), 0.0, 0.999) * 5.0;
    var out = ink(stripes[i32(t)]);
    out.height = 0.6;
    out.rough = 0.3;
    out.glow = out.color * 0.16;
    return over(out, trim(), line((fract(t + 0.5) - 0.5) * 2.0 * HALF_RIBBON / 5.0, 0.42));
}

fn trim() -> Ink {
    var gold = ink(hex(0xF0B870));
    gold.foil = 1.0;
    gold.rough = 0.2;
    gold.height = 0.95;
    return gold;
}

fn lay(under: Ink, across: f32, shown: f32) -> Ink {
    var out = under;
    let d = abs(across) - HALF_RIBBON;
    out.color *= 1.0 - 0.55 * smoothstep(3.0, 0.0, d) * shown;
    return over(out, ribbon(across), fill(d) * shown);
}

fn paint(p: vec2f) -> Ink {
    let v = p - HUB;
    let r = length(v);
    let turn = atan2(v.x, -v.y);

    // Sunburst.
    let rays = 14.0;
    let t = turn / TAU * rays;
    let edge = abs(abs(fract(t) - 0.5) - 0.25) / rays * TAU * r;
    let lit = step(abs(fract(t) - 0.5), 0.25);
    var out = ink(mix(hex(0xF7E6C2), hex(0xF0A840), lit));
    // Printed in dots that grow outwards.
    let dots = rot(0.5) * p / 1.5;
    let dot_size = 0.62 * smoothstep(35.0, 100.0, r);
    let dotted = fill((distance(dots, round(dots)) - dot_size) * 1.5);
    out.color = mix(out.color, mix(hex(0xF2BE6A), hex(0xE07A24), lit), dotted);
    out.rough = 0.4;
    out.glow = hex(0xFF9A30) * lit * 0.10;
    out = over(out, trim(), fill(edge - 0.2));

    // The ribbon comes in from the left, loops around and leaves at the bottom.
    out = lay(out, v.y - LOOP, step(v.x, 0.0));
    let straight = v.x < 0.0 && v.y > 0.0;
    out = lay(out, select(r - LOOP, -v.x - LOOP, straight), 1.0);

    // Around the knob: marks that grow with the gain.
    let hub = r - 28.4;
    if hub < 1.0 {
        var well = ink(mix(hex(0x5A1A0A), hex(0x1E0805), smoothstep(20.0, 28.0, r)));
        well.height = 0.2;
        well.glow = hex(0xFF5A14) * 0.35 * smoothstep(27.0, 20.0, r);
        out = over(out, well, fill(hub));
        let k = turn / radians(10.0);
        let near = round(k);
        let level = (near + 15.0) / 30.0;
        let size = 0.8 + 4.2 * level;
        let off = abs(k - near) * radians(10.0) * r;
        let bar = max(off - 0.45 - 0.75 * level, abs(r - 22.3 - 0.5 * size) - 0.5 * size);
        var mark = ink(mix(hex(0xFFD98A), hex(0xF04A14), smoothstep(0.2, 1.0, level)));
        mark.glow = mark.color * 0.55;
        mark.height = 0.7;
        out = over(out, mark, fill(bar) * step(abs(near), 15.1));
        out = over(out, trim(), line(hub, 0.7));
    }
    return out;
}
