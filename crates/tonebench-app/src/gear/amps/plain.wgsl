// Black cloth with a fleck of silver behind a slim gold frame.
fn head(p: vec2f) -> Ink {
    return chest(p, false);
}

fn combo(p: vec2f) -> Ink {
    return chest(p, true);
}

fn chest(p: vec2f, loud: bool) -> Ink {
    let f = front(p, true, 1.0, 5.0);
    let w = weave(f.p, 1.9);
    var thread = mix(hex(0x26262A), hex(0x55555C), w.z);
    thread = mix(thread, hex(0xC9C6BC), 0.8 * step(0.86, w.z));
    let gold = metal(hex(0xDDB062), 0.22);
    var front_ = recess(cloth(thread, w.x), f);
    if loud {
        front_ = veil(f, rig(f, vec2f(1.0), gold), cloth(thread, w.x), w.x);
    }
    var out = over(bare(), front_, fill(f.d));
    out = cord(out, f.d, 2.2, gold);
    return corners(out, p, 14.0, gold);
}
