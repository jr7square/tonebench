// A small wooden room in the evening, drawn in plain perspective.

const EYE: vec2f = vec2f(4.0, -33.0);
const WALL: vec2f = vec2f(29.0, 15.0);
const EDGE: f32 = -7.0;

fn planks(u: f32, v: f32, seed: f32) -> f32 {
    let i = floor(u);
    let grain = fbm(vec2f(u * 3.0 + 17.0 * i, v * 0.35 + 5.0 * hash1(i + seed)), 4);
    let gap = smoothstep(0.0, 0.05, min(fract(u), 1.0 - fract(u)));
    return (0.72 + 0.28 * hash1(i * 1.7 + seed) + 0.5 * (grain - 0.5)) * mix(0.45, 1.0, gap);
}

fn amp(p: vec2f) -> Ink {
    var out = ink(hex(0x2B2622));
    out.height = 0.6;
    let front = p - vec2f(0.0, 1.6);
    let cloth = 0.85 + 0.15 * step(0.5, fract((front.x + front.y) * 1.2)) ;
    out = over(out, ink(hex(0xB79A6B) * cloth), fill(box(front, vec2f(6.4, 4.6), 0.4)));
    out.color *= 1.0 - 0.25 * smoothstep(4.0, 3.2, length(front)) * fill(box(front, vec2f(6.4, 4.6), 0.4));
    out = over(out, ink(hex(0xD8C49A)), fill(box(p - vec2f(0.0, -5.2), vec2f(6.4, 1.1), 0.2)));
    for (var k = 0; k < 5; k++) {
        out = over(out, ink(hex(0x2B2622)), fill(distance(p, vec2f(-4.6 + 1.9 * f32(k), -5.2)) - 0.55));
    }
    var lamp = ink(hex(0xFF5A3C));
    lamp.glow = hex(0xFF5A3C) * 0.9;
    return over(out, lamp, fill(distance(p, vec2f(5.4, -5.2)) - 0.5));
}

fn paint(p: vec2f) -> Ink {
    let q = p - EYE;
    let r = abs(q) / WALL;
    let s = max(max(r.x, r.y), 1.0);
    let at = q / s;
    let deep = 1.0 / s;
    var c: vec3f;
    if s <= 1.0 {
        c = hex(0xB98552) * planks(q.x / 4.8, q.y, 3.0);
    } else if r.y > r.x && q.y > 0.0 {
        c = hex(0x9A5E30) * planks(at.x / 4.0, 90.0 * deep, 9.0);
        // A round rug.
        let rug = length(vec2f(at.x - 3.0, 46.0 * (deep - 0.74))) ;
        let bands = mix(hex(0x9E2F2B), hex(0xE7CFA0), step(0.72, fract(rug * 0.30)));
        c = mix(c, bands * 0.9, smoothstep(12.6, 12.2, rug));
    } else if r.y > r.x {
        c = hex(0x8A5C37) * planks(60.0 * deep / 6.0, at.x, 21.0) * 0.75;
    } else {
        c = hex(0xA87546) * planks(at.y / 4.8, 90.0 * deep, 33.0) * select(0.72, 0.92, q.x > 0.0);
    }
    // Corners gather shade.
    let corner = min(abs(r.x - r.y), abs(s - 1.0) + 0.1);
    c *= mix(0.62, 1.0, smoothstep(0.0, 0.22, corner));
    var out = ink(c);

    // The window: evening behind two by two panes.
    let w = q - vec2f(-12.0, -3.5);
    let sky = mix(hex(0xF7B267), hex(0x5D7FB0), smoothstep(5.0, -7.0, w.y));
    let hills = step(-2.2 + 1.6 * sin(w.x * 0.5) , w.y - 4.0);
    var pane = ink(mix(sky, hex(0x35506B), hills));
    pane.glow = pane.color * 0.45;
    out = over(out, ink(hex(0xF1E2C4)), fill(box(w, vec2f(9.2, 7.6), 0.3)));
    let cell = abs(abs(w) - vec2f(4.2, 3.4));
    out = over(out, pane, fill(max(cell.x - 3.7, cell.y - 2.9)));
    // Its light on the wall and the floor.
    out.color += hex(0xFFC98A) * 0.30 * exp(-0.06 * distance(p, EYE + vec2f(-6.0, 12.0)));

    let stand = p - (EYE + vec2f(16.0, 11.0));
    out.color *= 1.0 - 0.55 * smoothstep(5.0, 0.0, box(stand - vec2f(1.0, 6.5), vec2f(7.0, 1.0), 1.0)) * step(0.0, stand.y);
    out = over(out, amp(stand), fill(box(stand, vec2f(7.6, 7.4), 0.8)));

    // Below it, one dark board for the controls.
    var board = ink(hex(0x3A2418) * (0.80 + 0.45 * fbm(vec2f(p.x * 0.05, p.y * 0.9), 5)));
    board.height = 0.62;
    out = over(out, board, fill(EDGE - p.y));
    var trim = ink(hex(0xD9A45B));
    trim.foil = 1.0;
    trim.height = 0.75;
    return over(out, trim, line(p.y - EDGE, 0.9));
}
