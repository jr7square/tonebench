// A walnut cabinet. Behind its louvres the two mouths of a horn are turning.

const MIDDLE: vec2f = vec2f(0.0, -27.5);
const OPEN: vec2f = vec2f(54.0, 22.0);

fn walnut(p: vec2f) -> vec3f {
    let warp = 2.2 * fbm(p * vec2f(0.012, 0.05), 4);
    let ring = fbm(vec2f(p.x * 0.02 + warp, p.y * 0.55 + 4.0 * warp), 6);
    return mix(hex(0x3A1B0C), hex(0x92501F), smoothstep(0.25, 0.75, ring));
}

fn paint(p: vec2f) -> Ink {
    var out = ink(walnut(p) * mix(1.0, 0.52, smoothstep(-4.0, 3.0, p.y)));
    out.height = 0.6;
    out.rough = 0.3;
    let q = p - MIDDLE;
    let hole = box(q, OPEN, 3.0);
    // Inside: warm lamplight and the horn, blurred along its turn.
    let r = length(q * vec2f(0.6, 1.0));
    var inner = mix(hex(0xF0A04A), hex(0x2A1006), smoothstep(0.0, 34.0, r));
    let mouth = abs(q.x) - 4.0;
    let flare = 2.6 + 13.0 * pow(clamp(mouth / 34.0, 0.0, 1.0), 2.2);
    let horn = max(abs(q.y) - flare, abs(q.x) - 38.0);
    let round_ = q.y / flare;
    var brass = mix(hex(0xFFE2A0), hex(0x7A4312), clamp(0.5 + 0.55 * round_, 0.0, 1.0));
    brass *= 0.75 + 0.35 * smoothstep(38.0, 10.0, abs(q.x));
    let ghost = max(abs(q.y - 0.10 * q.x) - flare, abs(q.x) - 36.0);
    inner = mix(inner, brass * 0.6, 0.35 * smoothstep(1.5, -1.5, ghost));
    inner = mix(inner, brass, smoothstep(0.6, -0.6, horn));
    let bell = length((vec2f(abs(q.x) - 38.0, q.y)) * vec2f(3.4, 1.0)) - 15.6;
    inner = mix(inner, mix(hex(0x2B1206), hex(0xC98436), smoothstep(-13.0, 0.0, bell)), fill(bell));
    inner = mix(inner, hex(0xFFE7AE), line(bell, 0.9));
    inner = mix(inner, hex(0x4A2A14), fill(length(q) - 5.0));
    inner = mix(inner, hex(0xE8BE74), line(length(q) - 5.0, 0.8));
    var inside = ink(inner);
    inside.height = 0.05;
    inside.glow = inner * 0.38;
    out = over(out, inside, fill(hole));
    // Louvres.
    let pitch = 7.4;
    let v = fract((q.y + OPEN.y) / pitch) * pitch;
    let slat = abs(v - pitch * 0.5) - 1.25;
    var wood = ink(walnut(p * vec2f(1.0, 0.7) + 40.0) * mix(1.5, 0.55, smoothstep(-1.2, 1.2, v - pitch * 0.5)));
    wood.height = 0.75;
    let bars = fill(max(slat, hole));
    out.color *= 1.0 - 0.55 * smoothstep(2.4, 0.0, slat) * step(pitch * 0.5, v) * fill(hole);
    out = over(out, wood, bars);
    var trim = ink(hex(0xE6B45C));
    trim.foil = 1.0;
    trim.height = 0.8;
    out = over(out, trim, line(hole, 1.0));
    return out;
}
