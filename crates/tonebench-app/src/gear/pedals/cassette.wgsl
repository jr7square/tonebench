// A compact cassette on a slate blue box.

const MIDDLE: vec2f = vec2f(0.0, -26.0);
const SHELL: vec2f = vec2f(62.0, 32.5);
const REEL: vec2f = vec2f(25.0, 6.5);

fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    let q = p - MIDDLE;
    let shell = box(q, SHELL, 3.4);
    out = over(out, ink(hex(0x151C22)), 0.6 * smoothstep(3.0, -1.0, box(q - vec2f(1.2, 1.8), SHELL, 3.4)));
    var plastic = ink(hex(0x3C332F) * (1.06 - 0.010 * (q.y + 20.0)) * (0.97 + 0.06 * noise(p * 5.0)));
    plastic.height = 0.7;
    plastic.rough = 0.45;
    out = over(out, plastic, fill(shell));

    // The label, with a stripe in four colours.
    let sheet = box(q - vec2f(0.0, -4.0), vec2f(55.0, 23.5), 2.0);
    var paper = ink(hex(0xF6E8CB) * (0.97 + 0.05 * fbm(p * 0.2, 4)));
    paper.height = 0.78;
    paper.rough = 0.85;
    out = over(out, paper, fill(sheet));
    let stripes = array(0xE8B23Au, 0xE5793Bu, 0xCF4436u, 0x2F7F86u);
    for (var k = 0; k < 4; k++) {
        let y = q.y + 7.8 - 6.4 * f32(k);
        var stripe = ink(hex(stripes[k]));
        stripe.height = 0.78;
        stripe.rough = 0.8;
        out = over(out, stripe, fill(max(abs(y) - 3.2, sheet)));
    }

    // The window and the tape wound inside it.
    let w = q - vec2f(0.0, REEL.y);
    let window = box(w, vec2f(42.0, 14.4), 13.5);
    var dark = ink(hex(0x231C1A));
    dark.height = 0.35;
    out = over(out, dark, fill(window));
    for (var k = 0; k < 2; k++) {
        let side = select(-1.0, 1.0, k == 1);
        let r = distance(w, vec2f(side * REEL.x, 0.0));
        let wound = select(20.5, 14.5, k == 1);
        var tape = ink(hex(0x5A3A2A) * (0.85 + 0.2 * sin(r * 9.0)));
        tape.height = 0.45;
        tape.rough = 0.25;
        out = over(out, tape, fill(max(r - wound, window + 0.8)));
        var hub = ink(hex(0xF6E8CB));
        hub.height = 0.6;
        out = over(out, hub, line(r - 11.0, 1.4));
    }
    // Calm places for the names of the reels.
    let tag = box(vec2f(abs(w.x) - REEL.x, w.y - 13.3), vec2f(10.0, 2.5), 2.3);
    out = over(out, ink(hex(0x231C1A)), fill(tag));

    // The thicker edge where the heads reach in, and the screws.
    let foot = q - vec2f(0.0, 28.5);
    let lip = max(abs(foot.x) - 36.0 - 0.35 * foot.y, abs(foot.y) - 4.0);
    var ledge = ink(hex(0x4A403B));
    ledge.height = 0.85;
    out = over(out, ledge, fill(lip));
    for (var k = 0; k < 4; k++) {
        let x = array(-24.0, -10.0, 10.0, 24.0)[k];
        out = over(out, ink(hex(0x120E0C)), fill(distance(foot, vec2f(x, 0.6)) - 1.5));
    }
    let s = vec2f(abs(q.x) - 58.6, abs(q.y) - 29.0);
    var screw = ink(hex(0xB9B4AC));
    screw.foil = 0.8;
    screw.height = 0.85;
    out = over(out, screw, fill(length(s) - 1.5));
    return over(out, ink(hex(0x2A2522)), fill(max(abs(s.x + s.y) - 0.25, length(s) - 1.2)));
}
