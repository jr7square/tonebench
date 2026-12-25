// A plain box. Waves of every size go in between two plates and come out equal.

const MIDDLE: f32 = 17.5;

// Half the room between the plates.
fn room(x: f32) -> f32 {
    return mix(13.0, 4.6, smoothstep(-16.0, 12.0, x));
}

fn size(x: f32) -> f32 {
    let loose = 6.3 + 4.6 * sin(x * 0.29 + 0.6);
    return mix(loose, 3.0, smoothstep(-20.0, 8.0, x));
}

fn wave(x: f32) -> f32 {
    let fade = smoothstep(52.0, 46.0, abs(x));
    return MIDDLE + fade * size(x) * sin(x * 1.35);
}

fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    let q = p - vec2f(0.0, MIDDLE);

    var plate = ink(hex(0xE9E2D0));
    plate.height = 0.85;
    let slope = 0.25;
    let edge = room(p.x);
    let body = max(edge - abs(q.y), abs(q.y) - 15.0) / (1.0 + slope);
    out = over(out, plate, fill(max(body, abs(p.x) - 47.0)));

    var d = 9.0;
    for (var k = -6; k < 6; k++) {
        let x = p.x + 0.3 * f32(k);
        d = min(d, segment(p, vec2f(x, wave(x)), vec2f(x + 0.3, wave(x + 0.3))));
    }
    var wire = ink(hex(0xFFB547));
    wire.height = 0.62;
    wire.glow = hex(0xFFB547) * 0.3;
    return over(out, wire, fill(max(d - 0.6, abs(p.x) - 47.0)));
}
