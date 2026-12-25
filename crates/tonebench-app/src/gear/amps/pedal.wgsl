// A plain stompbox with a waveform, clipped a little more on every ridge.
fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    out.height = 0.4;
    // Where the lettering goes, a pressed plate.
    let plate = box(p - vec2f(0.0, 17.5), vec2f(HALF.x - 6.0, 7.5), 2.0);
    var edge = ink(hex(0x0A0A0B));
    edge.cover = 0.55;
    edge.height = 0.25;
    out = over(out, edge, line(plate, 0.9));
    // Rubber tread around the switch.
    let tread = box(p - vec2f(0.0, 43.5), vec2f(HALF.x - 6.0, 14.0), 3.0);
    var rubber = ink(hex(0x141416));
    let x = p.x / (HALF.x - 6.0);
    let wave = clamp(1.7 * sin(p.x * 0.27), -1.0, 1.0) * 2.2 * (1.0 - x * x);
    let ridge = fract((p.y - 43.5 + wave) / 3.5);
    rubber.height = 0.35 + 0.6 * smoothstep(0.0, 0.25, ridge) * smoothstep(1.0, 0.75, ridge);
    rubber.color *= 0.6 + 0.9 * rubber.height;
    rubber.rough = 0.75;
    out = over(out, rubber, fill(tread));
    return over(out, edge, line(tread, 0.8));
}
