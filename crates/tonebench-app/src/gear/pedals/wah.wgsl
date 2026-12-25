// Scales grow in rings around the eye along confocal ellipses, so they keep
// their shape while getting larger outwards.

const EYE: vec2f = vec2f(0.0, -25.5);
const FOCUS: f32 = 44.0;
const AROUND: f32 = 54.0;

// Distance to the opening between the lids.
fn lids(q: vec2f) -> f32 {
    let w = 49.0;
    let h = select(20.0, 23.5, q.y < 0.0);
    let x = min(abs(q.x) / w, 1.3);
    let edge = h * (1.0 - x * x) * (1.0 + 0.25 * x * x);
    let slope = 2.0 * h * x / w;
    return (abs(q.y) - edge) / sqrt(1.0 + slope * slope * 1.6);
}

// Distance inside a scale's outline, in scales; `at.y` runs to its tip at 1.
fn scale_edge(at: vec2f) -> f32 {
    let y = clamp(at.y, 0.0, 1.0);
    return 0.52 * sqrt(max(1.0 - pow(y, 2.6), 0.0)) - abs(at.x);
}

fn skin(q: vec2f) -> Ink {
    let near = distance(q, vec2f(-FOCUS, 0.0));
    let far = distance(q, vec2f(FOCUS, 0.0));
    let m = max((near + far) / (2.0 * FOCUS), 1.0);
    let ring = log(m + sqrt(m * m - 1.0));
    var around = acos(clamp((near - far) / (2.0 * FOCUS), -1.0, 1.0));
    around = select(around, -around, q.y < 0.0);
    let out_dir = normalize((q + vec2f(FOCUS, 0.0)) / near + (q - vec2f(FOCUS, 0.0)) / far + vec2f(0.0, 0.0001));
    let g = vec2f(around, ring) * AROUND / TAU;
    let reach = 1.75;
    var out = ink(hex(0x010A06));
    out.height = 0.0;
    // Inner rows lie on top of outer ones.
    for (var i = 1; i >= 0; i--) {
        let row = floor(g.y) - 1.0 + f32(1 - i);
        let shift = 0.5 * fract(row * 0.5) * 2.0;
        let id = floor(g.x + shift);
        let at = vec2f(g.x + shift - id - 0.5, (g.y - row) / reach);
        if at.y > 1.0 || at.y < 0.0 {
            continue;
        }
        let d = scale_edge(at);
        let h = hash22(vec2f(id - AROUND * floor(id / AROUND), row) + 5.0);
        if d > 0.0 {
            let tint = 0.55 * h.x + 0.5 * at.y;
            var c = mix(hex(0x012A22), hex(0x0C7A48), tint);
            c = mix(c, hex(0x8FD14A), 0.22 * h.y * h.y + 0.40 * smoothstep(0.5, 1.0, at.y));
            let bulge = smoothstep(0.0, 0.26, d);
            out.color = c * (0.10 + 1.0 * bulge) * (0.85 + 0.3 * fbm(q * 0.9, 3));
            // A wet highlight where the dome faces the light.
            let n = vec2f(-out_dir.y, out_dir.x) * at.x * 2.0 + out_dir * (at.y - 0.45) * 1.7;
            let shine = distance(n, vec2f(-0.30, -0.42));
            out.color += hex(0xBFFFD8) * 0.42 * smoothstep(0.34, 0.10, shine) * bulge;
            out.color *= mix(1.15, 0.5, smoothstep(-0.5, 0.9, dot(n, vec2f(0.55, 0.83))));
            out.height = 0.22 + 0.36 * bulge + 0.24 * at.y + 0.08 * smoothstep(0.10, 0.0, abs(at.x));
            out.rough = 0.16;
            break;
        }
        // Shade cast on the row below.
        out.color *= 0.5;
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    let q = p - EYE;
    let lid = lids(q);
    var out = skin(q);
    out.color *= mix(1.15, 0.12, smoothstep(26.0, 74.0, length(p * vec2f(0.85, 1.0) - vec2f(0.0, -16.0))));

    // Folds of the lids.
    let fold = lid - 2.6;
    var rim = ink(mix(hex(0x0B5A38), hex(0x021A10), smoothstep(-2.6, 2.6, fold)));
    rim.height = 0.35 + 0.65 * sqrt(max(1.0 - fold * fold / 7.0, 0.0));
    rim.rough = 0.15;
    out.color *= mix(0.25, 1.0, smoothstep(5.0, 10.0, lid));
    out = over(out, rim, fill(lid - 5.2));
    // Beads along the outer fold, a wet dark edge along the inner one.
    let along = atan2(q.y * 1.9, q.x) * 13.0;
    let bead = length(vec2f((fract(along) - 0.5) * 3.4, lid - 3.6));
    var drop = ink(mix(hex(0x064A34), hex(0x35A870), smoothstep(1.5, 0.2, distance(bead, 0.0) + 0.25 * (lid - 3.6))));
    drop.height = 0.6 + 0.4 * smoothstep(1.4, 0.0, bead);
    drop.rough = 0.12;
    out = over(out, ink(hex(0x010D08)), fill(abs(lid - 3.6) - 1.7));
    out = over(out, drop, fill(bead - 1.35));
    out.color *= mix(0.35, 1.0, smoothstep(0.0, 1.8, lid));
    var gold = ink(hex(0xF2BE4A));
    gold.foil = 1.0;
    gold.rough = 0.2;
    gold.height = 0.9;
    out = over(out, gold, line(lid - 5.2, 0.6));

    // The eyeball.
    let r = length(q);
    let a = atan2(q.y, q.x);
    let iris = 27.0;
    let t = r / iris;
    var ball = ink(mix(hex(0x5A2206), hex(0x120502), smoothstep(iris, iris + 16.0, r)));
    ball.rough = 0.12;
    ball.height = 0.3;
    // Fibres run from the pupil to the rim and split on the way.
    let slit = abs(q.x) - 5.2 * pow(max(1.0 - pow(q.y / 21.5, 2.0), 0.0), 0.8);
    let wave = fbm(vec2f(a * 9.0, r * 0.18), 4);
    let fibre = ridged(vec2f(a * 14.0 + 1.6 * wave, r * 0.10), 4);
    let flow = smoothstep(0.0, 13.0, slit);
    var c = mix(hex(0xFFE36A), hex(0xF39A12), flow);
    c = mix(c, hex(0xA83406), smoothstep(0.62, 1.0, t));
    var eye = ink(c * (0.15 + 0.95 * fibre));
    eye.foil = 0.65;
    eye.rough = 0.25;
    eye.height = 0.35 + 0.35 * fibre;
    eye.glow = mix(hex(0xFFC030), hex(0xFF5A08), t) * (0.14 + 0.62 * fibre) * smoothstep(1.05, 0.5, t) * 0.95;
    out = over(out, ball, fill(lid));
    var inside = over(ball, eye, fill(r - iris));
    inside = over(inside, ink(hex(0x140401)), line(r - iris, 1.8) * 0.9);
    var hot = ink(hex(0xFFF0A0));
    hot.glow = hex(0xFFC040) * 0.5;
    inside = over(inside, hot, smoothstep(1.8, 0.0, slit) * 0.8 * step(abs(q.y), 21.5));
    var pupil = ink(hex(0x020101));
    pupil.rough = 0.08;
    pupil.height = 0.3;
    inside = over(inside, pupil, fill(slit) * step(abs(q.y), 21.5));
    // Shade of the upper lid.
    let shade = smoothstep(0.0, -9.0, lids(q - vec2f(0.0, 3.5)));
    inside.color *= mix(0.12, 1.0, shade);
    inside.glow *= mix(0.15, 1.0, shade);
    // A window mirrored in the wet eye.
    let g = rot(0.35) * (q - vec2f(-11.5, -9.5));
    let pane = box(vec2f(g.x, g.y + 0.03 * g.x * g.x), vec2f(5.2, 2.7), 1.6);
    inside = over(inside, ink(vec3f(0.95, 1.0, 0.92)), fill(pane) * mix(0.85, 0.25, smoothstep(-5.0, 5.0, g.x + g.y)) * (1.0 - line(g.x - 0.6, 0.6)));
    let spot = distance(q, vec2f(10.0, 9.0)) - 1.3;
    inside = over(inside, ink(vec3f(0.9, 1.0, 0.9)), fill(spot) * 0.6);
    out = over(out, inside, fill(lid));

    // Calm, dark ground under the lettering.
    let knobs = array(vec3f(0.0, 18.5, 10.0), vec3f(-27.0, 15.0, 7.0), vec3f(27.0, 15.0, 7.0),
        vec3f(-52.0, 5.5, 7.0), vec3f(52.0, 5.5, 7.0));
    let half = array(11.0, 11.0, 12.4, 8.6, 9.4);
    for (var i = 0; i < 5; i++) {
        let k = knobs[i];
        let s = p - k.xy;
        let l = length(s);
        let well = min(l - k.z - 2.6, box(s - vec2f(0.0, k.z + 4.8), vec2f(half[i], 2.4), 2.4));
        out.color *= mix(0.3, 1.0, smoothstep(0.0, 3.0, well));
        var dark = ink(hex(0x02120B));
        dark.height = 0.3;
        out = over(out, dark, fill(well));
        out = over(out, gold, line(well, 0.45));
        let turn = atan2(s.x, -s.y) / (PI / 6.0);
        let mark = round(turn);
        let off = abs(turn - mark) * (PI / 6.0) * l;
        out = over(out, gold, fill(max(off - 0.22, abs(l - k.z - 1.35) - 0.6)) * step(abs(mark), 5.1));
    }
    return out;
}
