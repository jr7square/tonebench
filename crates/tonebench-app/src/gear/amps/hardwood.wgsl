// A box of oiled hardwood with jointed corners, and woven cane. The combo has its
// speaker behind that.
fn timber(p: vec2f, along: bool) -> Ink {
    let q = select(p.yx, p, along);
    let wave = 3.0 * fbm(vec2f(q.x * 0.018, q.y * 0.07), 4);
    let ring = 0.5 + 0.5 * sin((q.y * 0.55 + wave * 5.0) * 2.0);
    let pore = noise(vec2f(q.x * 0.22, q.y * 3.2));
    var out = ink(mix(hex(0x5E2F16), hex(0xB5743C), 0.25 + 0.5 * ring + 0.25 * fbm(q * vec2f(0.03, 0.3), 4)));
    out.color *= mix(0.72, 1.04, smoothstep(0.12, 0.45, pore));
    out.height = 0.5;
    out.rough = 0.28;
    return out;
}

fn head(p: vec2f) -> Ink {
    return chest(p, false);
}

fn combo(p: vec2f) -> Ink {
    return chest(p, true);
}

fn chest(p: vec2f, loud: bool) -> Ink {
    let c = BOX - abs(p);
    // The boards interlock like fingers.
    let finger = abs(floor(c.y / 4.5)) % 2.0 > 0.5;
    let side = c.x < EDGE && (c.y > EDGE || finger);
    var out = timber(p + select(vec2f(0.0), vec2f(90.0, 30.0), side), !side);
    let corner = max(c.x, c.y) - EDGE;
    let joint = min(abs(fract(c.y / 4.5) - 0.5) * 4.5 , 2.25);
    out.color *= 1.0 - 0.55 * fill(corner) * smoothstep(1.9, 2.2, joint);

    let f = front(p, true, 1.0, 1.5);
    // Cane: pairs of strands over and under.
    let w = weave(f.p, 5.2);
    let q = select(f.p.y, f.p.x, w.y > 0.5);
    let strand = 0.5 + 0.5 * cos(q / 5.2 * 2.0 * TAU);
    var cane = cloth(mix(hex(0xA87A40), hex(0xE6C188), 0.35 * w.z + 0.65 * strand), 0.25 + 0.75 * w.x);
    cane.rough = 0.5;
    if loud {
        let one = rig(f, vec2f(1.0), metal(hex(0xD9A860), 0.25));
        out = over(out, veil(f, one, cane, w.x), fill(f.d));
    } else {
        out = over(out, recess(cane, f), fill(f.d));
    }
    return over(out, ink(hex(0x1A0D06)), line(f.d, 1.0));
}
