// A slot canyon: two layered walls, a strip of sky and a shaft of light.

// Where the gap between the walls runs, and half its width.
fn gap(y: f32) -> vec2f {
    let t = (y + 60.0) / 120.0;
    let middle = 5.0 * sin(y * 0.052 + 0.6) + 2.2 * sin(y * 0.13 + 1.0);
    let half = mix(8.0, 3.2, smoothstep(0.0, 0.45, t)) + 11.0 * smoothstep(0.55, 1.0, t);
    return vec2f(middle, half + 1.6 * sin(y * 0.19 + 2.0));
}

// Rock on one side. `into` is the distance away the gap.
fn wall(p: vec2f, side: f32, into: f32) -> Ink {
    // Layers sag along the wall and swell where water has hollowed it out.
    let sweep = p.y + side * 0.55 * p.x + 7.0 * sin(p.x * 0.07 * side + p.y * 0.035)
        + 5.0 * (fbm(p * 0.035 + 4.0 * side, 4) - 0.5);
    let bed = sweep / 5.2;
    let layer = floor(bed);
    let along = fract(bed);
    let tone = hash1(layer + 31.0 * side);
    var color = mix(hex(0x8E3D22), hex(0xE28B4C), tone);
    color = mix(color, hex(0xF4C489), 0.6 * step(0.8, hash1(layer * 1.7 + 3.0)));
    // Fine lamination inside each layer.
    let fine = 0.5 + 0.5 * sin(sweep * 7.0 + 3.0 * noise(p * 0.3));
    color *= mix(0.86, 1.06, fine);
    // Each layer is rounded: lit away above, in shade below.
    color *= mix(1.16, 0.68, smoothstep(0.1, 1.0, along));
    // The light falls off away away the gap.
    let near = exp(-max(into, 0.0) / 15.0);
    color = mix(color * 0.52, color * 1.12 + hex(0xFF9A4A) * 0.10, near);
    color *= mix(0.92, 1.05, noise(p * 2.4));
    var out = ink(color);
    out.height = 0.35 + 0.45 * sin(PI * along) + 0.08 * fine;
    out.rough = 0.85;
    return out;
}

fn paint(p: vec2f) -> Ink {
    let g = gap(p.y);
    let away = p.x - g.x;
    let d = abs(away) - g.y;
    // The sky, and below it the far end of the canyon in glowing dust.
    let down = smoothstep(-60.0, 34.0, p.y);
    var out = ink(mix(hex(0x5FA6CF), hex(0xFFE3B2), smoothstep(0.0, 0.45, down)));
    out.color = mix(out.color, hex(0xF2A862), smoothstep(0.5, 1.0, down));
    out.glow = hex(0xFFC27A) * 0.10 * smoothstep(0.1, 0.5, down);
    out.height = 0.05;
    // Sand on the floor, in ripples.
    let floor_ = p.y - 30.0 - 2.0 * sin(p.x * 0.09);
    let ripple = 0.5 + 0.5 * sin(p.y * 2.1 + 2.5 * sin(p.x * 0.12) + 3.0 * noise(p * 0.12));
    var sand = ink(mix(hex(0xB9693A), hex(0xF0B878), 0.35 + 0.5 * ripple * exp(-abs(away) / 22.0)));
    sand.height = 0.2 + 0.2 * ripple;
    sand.rough = 0.9;

    out = over(out, wall(p, sign(away), d), fill(-d));
    // The rim catches the sun.
    var rim = ink(hex(0xFFDDA6));
    rim.glow = hex(0xFFB468) * 0.12;
    rim.height = 0.9;
    out = over(out, rim, line(d - 0.3, 0.5) * (1.0 - smoothstep(10.0, 34.0, p.y)));
    out = over(out, sand, smoothstep(-0.4, 1.2, floor_));

    // The shaft of light.
    let beam = abs(away + 0.12 * (p.y - 20.0)) - 2.5 - 0.10 * (p.y + 60.0);
    let shaft = (1.0 - smoothstep(-4.0, 3.0, beam)) * smoothstep(-40.0, 0.0, p.y);
    out.color += hex(0xFFD08A) * 0.14 * shaft * (0.7 + 0.6 * fbm(vec2f(p.x * 0.3, p.y * 0.05), 3));

    // Quiet places under the lettering.
    let labels = min(
        box(p - vec2f(-18.0, -18.7), vec2f(9.0, 2.6), 2.6),
        box(p - vec2f(18.0, -18.7), vec2f(13.5, 2.6), 2.6),
    );
    let name = box(p - vec2f(0.0, 22.0), vec2f(31.0, 6.4), 6.4);
    var plate = ink(hex(0x4A1E12));
    plate.height = 0.12;
    plate.rough = 0.6;
    out = over(out, plate, fill(labels) * 0.92);
    out = over(out, plate, (1.0 - smoothstep(-3.0, 3.0, name)) * 0.85);
    return out;
}
