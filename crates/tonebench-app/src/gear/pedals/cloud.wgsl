// Banks of cloud at sunset, one in front of the other, each softer than the last.

// Distance to a bank: round heaps along a line, joined smoothly.
fn bank(p: vec2f, i: f32) -> f32 {
    var d = -p.y;
    for (var k = 0; k < 9; k++) {
        let h = hash22(vec2f(f32(k) * 3.7 + 1.0, i * 9.1 + 2.0));
        let part = (f32(k) + 0.5) / 9.0;
        let tower = pow(0.5 + 0.5 * cos(TAU * (part * 1.3 + 0.43 * i + 0.12)), 1.4);
        let r = 6.0 + 4.0 * h.y + 7.0 * tower;
        let at = vec2f(-72.0 + 144.0 * part + 7.0 * (h.x - 0.5), -0.75 * r * tower);
        let other = distance(p, at) - r;
        let join = clamp(0.5 + 0.5 * (other - d) / 1.6, 0.0, 1.0);
        d = mix(other, d, join) - 1.6 * join * (1.0 - join);
    }
    return d;
}

fn paint(p: vec2f) -> Ink {
    let y = p.y + 62.5;
    var c = mix(hex(0x3A5C9E), hex(0xF4A58C), smoothstep(0.0, 40.0, y));
    c = mix(c, hex(0xFFDDAE), 0.7 * smoothstep(20.0, 44.0, y));
    let sun = vec2f(-20.0, -40.0);
    let r = distance(p, sun);
    let disc = fill(r - 8.0);
    c = mix(c + hex(0xFFD9A0) * 0.45 * exp(-r * 0.06), hex(0xFFF3D2), disc);
    var out = ink(c);
    out.glow = hex(0xFFC890) * (0.30 * exp(-r * 0.08) + 0.35 * disc);

    let tops = array(0xFFE3D2u, 0xFFD3CCu, 0xE5B4CCu, 0x9C8CC8u);
    let feet = array(0xF2A79Bu, 0xCF87A2u, 0x8568A8u, 0x37417Au);
    let bases = array(-29.0, -20.0, -10.0, 1.0);
    for (var k = 0; k < 4; k++) {
        let i = f32(k);
        let q = p - vec2f(0.0, bases[k]);
        let d = bank(q, i);
        // A shadow on the bank behind.
        out.color *= 1.0 - 0.16 * smoothstep(7.0, 0.0, bank(q + vec2f(0.0, 2.5), i));
        // Lit where the outline faces the sun.
        let rim = clamp((bank(q + 1.4 * normalize(sun - p), i) - d) / 1.4, 0.0, 1.0) * exp(d * 0.28);
        var body = mix(hex(tops[k]), hex(feet[k]), smoothstep(-20.0, 7.0, q.y));
        body = mix(body, hex(0xFFF4E2), 0.70 * rim);
        var puff = ink(body);
        puff.height = 0.35 + 0.1 * i;
        puff.rough = 0.8;
        puff.glow = hex(0xFFC09A) * 0.14 * rim;
        out = over(out, puff, fill(d));
    }
    // Dusk below, calm behind the controls.
    let dusk = ink(mix(hex(0x37417A), hex(0x1B2350), smoothstep(-2.0, 55.0, p.y)));
    return over(out, dusk, smoothstep(-8.0, 1.0, p.y));
}
