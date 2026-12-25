// One golden string between two pins. It is drawn at many moments of its swing.

const MIDDLE: f32 = 20.0;
const REACH: f32 = 39.0;

fn paint(p: vec2f) -> Ink {
    var c = mix(hex(0x195046), hex(0x0D2C28), smoothstep(-62.0, 62.0, p.y));
    c *= 0.90 + 0.20 * fbm(vec2f(p.x * 0.03, p.y * 0.25), 5);
    var out = ink(c);
    let t = clamp((p.x + REACH) / (2.0 * REACH), 0.0, 1.0);
    let shape = sin(PI * 3.0 * t);
    let bend = 3.0 * PI / (2.0 * REACH) * cos(PI * 3.0 * t);
    let within = fill(abs(p.x) - REACH);
    for (var k = -5; k <= 5; k++) {
        let swing = 9.0 * sin(f32(k) / 5.0 * PI * 0.5);
        let d = abs(p.y - MIDDLE - swing * shape) / sqrt(1.0 + swing * swing * bend * bend);
        // It lingers where it turns.
        let stay = select(0.30, 1.0, abs(k) == 5);
        var gold = ink(mix(hex(0xB98A3C), hex(0xFFE7A8), stay));
        gold.foil = 0.6 * stay;
        gold.height = 0.7;
        gold.glow = hex(0xFFC861) * 0.30 * stay;
        out = over(out, gold, fill(d - mix(0.18, 0.42, stay)) * within * mix(0.55, 1.0, stay));
    }
    for (var k = 0; k < 2; k++) {
        let q = p - vec2f(select(-REACH, REACH, k == 1), MIDDLE);
        var pin = ink(mix(hex(0xFFEBB8), hex(0x9A6E28), smoothstep(-2.0, 2.0, q.x + q.y)));
        pin.foil = 1.0;
        pin.rough = 0.25;
        pin.height = 0.95;
        out = over(out, pin, fill(length(q) - 2.2));
    }
    return out;
}
