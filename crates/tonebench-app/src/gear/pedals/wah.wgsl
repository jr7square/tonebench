// A trumpet and the plunger in front of its bell, which is how players first made
// an instrument say "wah".

const AXIS: f32 = -31.0;
const BELL: f32 = 38.0;

// Half the width of the straight tube and the bell at its end.
fn bore(x: f32) -> f32 {
    let t = clamp((x + 4.0) / (BELL + 4.0), 0.0, 1.0);
    return 1.9 + 3.2 * t * t + 12.4 * pow(t, 9.0);
}

// Height of a round tube whose middle is `d` away.
fn tube(d: f32, r: f32) -> f32 {
    return sqrt(max(1.0 - d * d / (r * r), 0.0)) * r;
}

struct Brass {
    d: f32,
    h: f32,
}

fn both(a: Brass, b: Brass) -> Brass {
    return Brass(min(a.d, b.d), max(a.h, b.h));
}

fn round_bar(p: vec2f, at: vec2f, half: vec2f, base: f32) -> Brass {
    let q = p - at;
    let d = box(q, half, 0.6);
    return Brass(d, select(0.0, base + tube(q.x, half.x), d < 0.0));
}

fn pipe(d: f32, r: f32, base: f32) -> Brass {
    return Brass(d - r, select(0.0, base + tube(d, r), d < r));
}

fn trumpet(p: vec2f) -> Brass {
    // The loop below the straight tube.
    let bend = abs(box(p - vec2f(-7.0, AXIS + 8.5), vec2f(31.0, 8.5), 8.5));
    var all = pipe(bend, 1.9, 0.0);
    // The small slide of the third valve.
    all = both(all, pipe(abs(box(p - vec2f(17.0, AXIS + 8.5), vec2f(11.0, 3.6), 3.6)), 1.4, -0.4));
    let r = bore(p.x);
    let along = max(-58.0 - p.x, p.x - BELL);
    let d = max(abs(p.y - AXIS) - r, along);
    all = both(all, Brass(d * 0.7, select(0.0, 1.0 + min(tube(p.y - AXIS, r), 7.0), d < 0.0)));
    // The rolled rim, and the mouthpiece.
    all = both(all, round_bar(p, vec2f(BELL, AXIS), vec2f(0.9, 17.6), 3.0));
    let cup = 1.9 + 2.0 * smoothstep(-55.0, -60.0, p.x);
    let mouth = max(abs(p.y - AXIS) - cup, max(-61.5 - p.x, p.x + 54.0));
    all = both(all, Brass(mouth * 0.8, select(0.0, 1.2 + tube(p.y - AXIS, cup), mouth < 0.0)));
    for (var k = 0; k < 3; k++) {
        let x = -14.5 + 8.4 * f32(k);
        all = both(all, round_bar(p, vec2f(x, AXIS + 7.0), vec2f(3.3, 14.0), 3.0));
        all = both(all, round_bar(p, vec2f(x, AXIS - 7.6), vec2f(3.8, 1.3), 3.4));
        all = both(all, round_bar(p, vec2f(x, AXIS + 21.6), vec2f(3.8, 1.3), 3.4));
        all = both(all, round_bar(p, vec2f(x, AXIS - 11.5), vec2f(0.8, 3.4), 1.0));
        all = both(all, round_bar(p, vec2f(x, AXIS - 15.2), vec2f(3.0, 1.0), 2.0));
    }
    return all;
}

fn paint(p: vec2f) -> Ink {
    let heart = vec2f(BELL + 4.0, AXIS);
    let away = p - heart;
    let r = length(away);
    // A stage behind it, with rings of sound that leave the bell.
    var c = mix(hex(0x8E2733), hex(0x3A0F1C), smoothstep(5.0, 105.0, r));
    let ring = 0.5 + 0.5 * cos(TAU * r / 9.0);
    c *= 1.0 + 0.32 * smoothstep(0.35, 0.65, ring) * smoothstep(90.0, 15.0, r);
    c = mix(c, hex(0x1D0810), smoothstep(0.0, 2.0, p.y - 2.0));
    var out = ink(c);
    out.height = 0.4;
    var trim = ink(hex(0xE0A93F));
    trim.foil = 1.0;
    trim.height = 0.7;
    out = over(out, trim, line(p.y - 3.0, 0.9));

    // Its shadow falls to the lower right.
    let shade = trumpet(p - vec2f(2.4, 3.2)).d;
    out.color *= 1.0 - 0.55 * smoothstep(1.6, -1.2, shade) * step(p.y, 2.5);

    let here = trumpet(p);
    let slope = here.h - trumpet(p + vec2f(-0.35, -0.5)).h;
    let lit = clamp(0.42 + 0.75 * slope, 0.0, 1.0);
    var gold = mix(hex(0x5A300A), hex(0xD9982B), smoothstep(0.0, 0.55, lit));
    gold = mix(gold, hex(0xFFF0B8), smoothstep(0.62, 1.0, lit));
    var brass = ink(gold);
    brass.height = 0.6 + 0.04 * here.h;
    brass.rough = 0.25;
    var rim = ink(hex(0x2B1306));
    rim.height = 0.45;
    out = over(out, rim, fill(here.d - 0.45));
    out = over(out, brass, fill(here.d));

    // The plunger: a rubber cup on a wooden handle.
    let q = p - vec2f(BELL + 11.0, AXIS);
    let cup = max(length(q * vec2f(1.35, 1.0)) - 14.0, -q.x);
    let lip = box(q - vec2f(0.0, 0.0), vec2f(1.6, 15.2), 1.4);
    let rubber_d = min(cup, lip);
    var handle = ink(mix(hex(0xE0B377), hex(0x8A5A2B), smoothstep(-2.4, 2.4, q.y)));
    handle.height = 0.7;
    out = over(out, handle, fill(box(q - vec2f(14.0, 0.0), vec2f(8.0, 2.4), 0.6)));
    let sheen = smoothstep(4.0, 0.0, distance(q, vec2f(4.0, -8.0)));
    var rubber = ink(mix(hex(0x20242B), hex(0x7C8796), 0.75 * sheen) * mix(1.25, 0.6, smoothstep(-13.0, 13.0, q.y)));
    rubber.height = 0.8;
    rubber.rough = 0.6;
    out = over(out, ink(hex(0x0B0609)), fill(rubber_d - 0.45));
    return over(out, rubber, fill(rubber_d));
}
