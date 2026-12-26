// The whole pedal is a cassette from a good year: a sunset on the label, tape in
// the window and two reels to turn.

const REELS: f32 = -13.5;
const LEFT: f32 = -33.0;
const RIGHT: f32 = 33.0;

fn screw(under: Ink, q: vec2f, turn: f32) -> Ink {
    let l = length(q);
    var out = over(under, ink(hex(0x07080B)), fill(l - 3.1));
    out = over(out, plated(hex(0xC9D2DA), 0.85, 0.22), fill(l - 2.5));
    let w = rot(turn) * q;
    return over(out, ink(hex(0x101217)), fill(min(box(w, vec2f(1.7, 0.32), 0.0), box(w, vec2f(0.32, 1.7), 0.0))));
}

fn paint(p: vec2f) -> Ink {
    // Smoked shell, moulded with a fine grain and a stepped edge.
    let edge = box(p, HALF - 2.4, 4.0);
    var out = ink(hex(0x20262F) * (0.75 + 0.45 * fbm(p * 1.4, 3)) * mix(1.25, 0.7, smoothstep(-62.0, 62.0, p.y)));
    out.rough = 0.42;
    out.height = 0.55;
    out.color *= mix(1.0, 0.45, smoothstep(-0.6, 0.6, edge));
    out = over(out, ink(hex(0x56616E)), line(edge + 0.8, 0.3));

    // The label.
    let q = p - vec2f(0.0, -20.0);
    let label = box(q, vec2f(66.0, 36.5), 3.5);
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 2.6, label));
    if label < 0.6 {
        // A low sun over water, printed in bands that get wider as they fall.
        let sky = mix(hex(0x1E1B52), hex(0xE0466E), smoothstep(-56.0, -24.0, p.y));
        var art = mix(sky, hex(0xFF9A4A), smoothstep(-30.0, -8.0, p.y));
        let sun = length(p - vec2f(0.0, -17.0)) - 26.0;
        let slot = fract((p.y + 34.0) / 4.4);
        let gone = step(slot, clamp((p.y + 36.0) / 58.0, 0.0, 0.75)) * step(-34.0, p.y);
        let disc = mix(hex(0xFFE98A), hex(0xFF5A6E), smoothstep(-43.0, 0.0, p.y));
        art = mix(art, disc, fill(sun) * (1.0 - gone));
        // Palms on both sides, as shadows.
        var palm = 99.0;
        for (var i = 0; i < 2; i++) {
            let s = f32(2 * i - 1);
            let w = (p - vec2f(s * 56.0, 14.0)) * vec2f(-s, 1.0);
            let lean = 0.0050 * w.y * w.y;
            palm = min(palm, max(abs(w.x - lean) - 0.9 + 0.012 * -w.y, max(w.y, -w.y - 48.0)));
            let crown = w - vec2f(11.5, -48.0);
            for (var k = 0; k < 7; k++) {
                let o = -0.25 + f32(k) * 0.60 + PI * 0.80;
                let l = rot(-o) * crown;
                let bend = l.y - 0.055 * l.x * l.x * sign(cos(o) + 0.01);
                palm = min(palm, max(abs(bend) - 1.35 * sqrt(max(l.x, 0.0) / 6.0) * smoothstep(14.0, 5.0, l.x) * (0.6 + 0.4 * step(0.35, fract(l.x * 0.9 + abs(bend)))), max(-l.x, l.x - 14.0)));
            }
        }
        art = mix(art, hex(0x1A1038), fill(palm));
        // Stripes along the bottom, as on every tape of the time.
        let row = (p.y - 5.0) / 2.9;
        if row > 0.0 {
            let k = i32(clamp(row, 0.0, 3.0));
            art = array(hex(0xFFC23C), hex(0xF5732E), hex(0xD8345A), hex(0x2A9DA8))[k];
        }
        // Old card: a little yellowed and worn.
        art *= 0.86 + 0.22 * fbm(p * 0.35, 5);
        var card = ink(art);
        card.rough = 0.55;
        card.height = 0.62;
        card.glow = disc * fill(sun) * (1.0 - gone) * 0.28;
        out = over(out, card, fill(label));
        out = over(out, ink(hex(0xFFE9C4)), line(label + 1.8, 0.5));
        // Where the name is written.
        let strip = box(p - vec2f(0.0, -45.5), vec2f(52.0, 7.2), 2.0);
        var paper = ink(hex(0xFFF1D6) * (0.88 + 0.15 * fbm(p * 0.8, 4)));
        paper.height = 0.66;
        paper.rough = 0.6;
        out = over(out, paper, fill(strip));
        out = over(out, ink(hex(0xD8345A)), fill(abs(strip + 1.2) - 0.18));
    }

    // The window between the reels.
    let bay = box(p - vec2f(0.0, REELS), vec2f(53.5, 18.5), 18.5);
    out.color *= mix(0.35, 1.0, smoothstep(0.0, 3.0, bay));
    out.glow *= smoothstep(0.0, 1.0, bay);
    out = over(out, ink(hex(0x0B0D12)), fill(bay));
    out = over(out, plated(hex(0xDDE4EA), 0.9, 0.2), line(bay + 0.7, 0.8));
    let pane = box(p - vec2f(0.0, REELS), vec2f(13.5, 11.0), 1.5);
    // Tape wound on both sides: more on the left.
    let w = vec2f(p.x, p.y - REELS);
    let rl = length(w - vec2f(LEFT, 0.0));
    let rr = length(w - vec2f(RIGHT, 0.0));
    var brown = ink(mix(hex(0x2A1510), hex(0x7A4630), 0.35 + 0.65 * pow(0.5 + 0.5 * cos(2.0 * atan2(w.y, w.x - LEFT) + 0.8), 4.0)) * (0.75 + 0.4 * fract(rl * 1.3)));
    brown.rough = 0.15;
    var inside = ink(hex(0x05060A));
    inside.height = 0.1;
    out = over(out, inside, fill(pane));
    out = over(out, brown, fill(max(rl - 30.5, pane)));
    brown.color = mix(hex(0x2A1510), hex(0x7A4630), 0.35 + 0.65 * pow(0.5 + 0.5 * cos(2.0 * atan2(w.y, w.x - RIGHT) + 0.8), 4.0)) * (0.75 + 0.4 * fract(rr * 1.3));
    out = over(out, brown, fill(max(rr - 23.0, pane)));
    // Scale printed on the glass, and light on it.
    for (var k = 0; k < 5; k++) {
        let tick = max(abs(p.x + 8.0 - 4.0 * f32(k)) - 0.2, abs(w.y - 8.0) - select(1.2, 2.0, k % 2 == 0));
        out = over(out, ink(hex(0xFFF1D6)), fill(tick));
    }
    let streak = smoothstep(3.6, 2.8, abs(w.x + 0.6 * w.y - 2.0)) + 0.6 * smoothstep(1.2, 0.6, abs(w.x + 0.6 * w.y + 3.8));
    out.color += vec3f(0.55, 0.62, 0.70) * streak * 0.20 * fill(pane);
    out = over(out, plated(hex(0xDDE4EA), 0.95, 0.18), line(pane, 0.8));

    // The reels: white hubs with teeth, around the knobs.
    for (var i = 0; i < 2; i++) {
        let l = select(rl, rr, i == 1);
        let c = w - vec2f(select(LEFT, RIGHT, i == 1), 0.0);
        let a = atan2(c.y, c.x) + 0.3 * f32(i);
        let tooth = abs(fract(a / TAU * 6.0) - 0.5) * TAU / 6.0 * l;
        out = over(out, ink(hex(0x05060A)), fill(l - 17.0));
        var hub = ink(mix(hex(0xF6EEDC), hex(0xA89C8A), smoothstep(-15.0, 15.0, dot(c, vec2f(0.45, 0.89)))));
        hub.height = 0.8;
        out = over(out, hub, fill(abs(l - 15.2) - 1.5));
        out = over(out, hub, fill(max(tooth - 1.2, abs(l - 13.0) - 1.4)));
        out = over(out, ink(hex(0xD8345A)), fill(abs(l - 15.2) - 0.22));
    }

    // The thicker part at the bottom, with its holes.
    let foot = max(max(abs(p.x) - 60.0 + 0.0 * p.y, 20.5 - p.y), p.y - 64.0);
    out.color *= mix(0.5, 1.0, smoothstep(0.0, 1.6, foot));
    var block = ink(hex(0x2A323D) * (0.75 + 0.45 * fbm(p * 1.4 + 5.0, 3)) * mix(1.2, 0.75, smoothstep(20.0, 62.0, p.y)));
    block.height = 0.85;
    block.rough = 0.4;
    out = over(out, block, fill(foot));
    out = over(out, ink(hex(0x6A7684)), line(foot + 0.6, 0.35));
    out = screw(out, p - vec2f(-69.0, -56.5), 0.4);
    out = screw(out, p - vec2f(69.0, -56.5), 1.0);
    out = screw(out, p - vec2f(-67.5, 55.5), 0.2);
    out = screw(out, p - vec2f(67.5, 55.5), 0.7);

    let dark = hex(0x0C0E13);
    let cream = hex(0xFFE3B0);
    let tabs = array(vec2f(LEFT, 6.2), vec2f(RIGHT, 9.6));
    for (var i = 0; i < 2; i++) {
        let tab = box(w - vec2f(tabs[i].x, 15.8), vec2f(tabs[i].y, 2.7), 2.7);
        out = over(out, ink(dark), fill(tab));
        out = over(out, plated(cream, 0.95, 0.2), line(tab, 0.5));
    }
    let halves = array(9.8, 6.8, 8.8, 5.4);
    for (var i = 0; i < 4; i++) {
        out = knob_well(out, p - vec2f(-49.0 + 24.0 * f32(i), 35.5), 7.0, halves[i], dark, cream);
    }
    return out;
}
