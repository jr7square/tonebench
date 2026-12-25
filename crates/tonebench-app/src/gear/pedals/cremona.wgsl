// A violin in the green velvet of its case. Its own coordinates run from -0.5
// at the neck to 0.5 at the end of the body.

const MIDDLE: vec2f = vec2f(37.5, 11.0);
const LEAN: f32 = -0.20;
const LONG: f32 = 112.0;

fn velvet(p: vec2f) -> Ink {
    // Soft folds, and pile that is bright where one looks along it.
    let q = rot(0.35) * p;
    let wave = q.x * 0.10 + 1.9 * fbm(p * 0.022 + 3.0, 3) + 0.35 * sin(q.y * 0.05);
    let fold = sin(wave * 2.4);
    let slope = cos(wave * 2.4);
    let pile = fbm(p * 2.2, 3);
    var color = mix(hex(0x0B2A21), hex(0x1C5A45), 0.5 + 0.5 * fold * 0.55);
    color += hex(0x3F9A78) * 0.30 * pow(max(slope, 0.0), 3.0);
    color *= 0.80 + 0.40 * pile;
    let light = 1.25 - 0.0075 * length(p - vec2f(-26.0, -34.0));
    var out = ink(color * light);
    out.rough = 0.95;
    out.height = 0.34 + 0.10 * fold + 0.05 * pile;
    return out;
}

// Half the width of the body at a height.
fn half_width(y: f32) -> f32 {
    if y < -0.5 || y > 0.5 {
        return 0.0;
    }
    if y < -0.30 {
        let t = (y + 0.30) / 0.20;
        return 0.236 * pow(max(1.0 - pow(-t, 2.1), 0.0), 0.50);
    }
    if y < -0.145 {
        let t = (y + 0.30) / 0.155;
        return 0.236 - 0.045 * t * t + 0.022 * smoothstep(0.72, 1.0, t);
    }
    if y < 0.125 {
        let t = (y + 0.018) / 0.135;
        return 0.156 + 0.050 * t * t + 0.018 * smoothstep(0.70, 1.0, abs(t)) + 0.012 * t;
    }
    if y < 0.27 {
        let t = (0.27 - y) / 0.145;
        return 0.293 - 0.066 * t * t + 0.020 * smoothstep(0.74, 1.0, t);
    }
    let t = (y - 0.27) / 0.23;
    return 0.293 * pow(max(1.0 - pow(t, 2.25), 0.0), 0.50);
}

// Heights of points along the outline, closer together where it turns.
fn outline(i: i32) -> f32 {
    let t = f32(i);
    if i <= 22 {
        return -0.5 + 0.355 * (1.0 - cos(0.5 * PI * t / 22.0));
    }
    if i <= 38 {
        return mix(-0.145, 0.125, 0.5 - 0.5 * cos(PI * (t - 22.0) / 16.0));
    }
    return 0.5 - 0.375 * (1.0 - cos(0.5 * PI * (60.0 - t) / 22.0));
}

fn body(p: vec2f) -> f32 {
    let q = vec2f(abs(p.x), p.y);
    var d = 9.0;
    var last = vec2f(0.0, -0.5);
    for (var i = 1; i <= 60; i++) {
        let y = outline(i);
        let next = vec2f(half_width(y), y);
        d = min(d, segment(q, last, next));
        last = next;
    }
    return select(d, -d, q.x < half_width(p.y));
}

// Distance to a cubic curve, and the place along it.
fn curve(p: vec2f, a: vec2f, b: vec2f, c: vec2f, d: vec2f) -> vec2f {
    var best = vec2f(9.0, 0.0);
    var last = a;
    for (var i = 1; i <= 14; i++) {
        let t = f32(i) / 14.0;
        let u = 1.0 - t;
        let next = u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        let gap = segment(p, last, next);
        if gap < best.x {
            best = vec2f(gap, t);
        }
        last = next;
    }
    return best;
}

fn sound_hole(p: vec2f) -> f32 {
    let q = vec2f(abs(p.x), p.y);
    if q.x > 0.21 || q.x < 0.03 || abs(p.y - 0.022) > 0.17 {
        return 0.05;
    }
    let up = curve(q, vec2f(0.0640, -0.066), vec2f(0.072, -0.128), vec2f(0.110, -0.105), vec2f(0.1100, 0.022));
    let down = curve(q, vec2f(0.1100, 0.022), vec2f(0.110, 0.150), vec2f(0.150, 0.172), vec2f(0.1610, 0.106));
    let thick = mix(0.0020, 0.0100, up.y * up.y);
    let thin = mix(0.0100, 0.0022, sqrt(down.y));
    var d = min(up.x - thick, down.x - thin);
    d = min(d, length(q - vec2f(0.0665, -0.060)) - 0.0100);
    d = min(d, length(q - vec2f(0.1570, 0.101)) - 0.0125);
    // The notches that mark the bridge's place.
    let notch = max(abs(q.y - 0.022) - 0.0022, abs(q.x - 0.110) - 0.0165);
    return min(d, notch);
}

fn ebony(shine: f32) -> Ink {
    var out = ink(hex(0x17120F) + hex(0xBFC7D6) * 0.32 * shine);
    out.rough = 0.22;
    return out;
}

fn violin(under: Ink, at: vec2f) -> Ink {
    let p = rot(-LEAN) * (at - MIDDLE) / LONG;
    var out = under;
    // What it stands on lies in its shade.
    let shade = rot(-LEAN) * (at - MIDDLE - vec2f(3.6, 5.0)) / LONG;
    let neck_shade = max(abs(shade.x) - 0.030, shade.y + 0.45);
    out.color *= mix(0.16, 1.0, smoothstep(-0.035, 0.050, min(body(shade), neck_shade)));

    let d = body(p);
    if d < 0.03 {
        // The rib below the edge, then the belly.
        var rim = ink(mix(hex(0x5A2310), hex(0xA9561F), smoothstep(0.2, -0.3, p.x + p.y * 0.4)));
        rim.height = 0.5;
        out = over(out, rim, fill((d - 0.004) * LONG));

        // Spruce: narrow rings in the middle, wider ones outside.
        let bent = p.x + 0.003 * sin(p.y * 9.0) + 0.006 * (fbm(vec2f(p.x * 5.0, p.y * 1.6), 3) - 0.5);
        let ring = pow(abs(bent), 0.86) * 128.0 + 0.6 * noise(vec2f(bent * 60.0, 3.0));
        let grain = pow(0.5 + 0.5 * cos(ring * TAU), 2.2);
        let hair = fbm(vec2f(bent * 420.0, p.y * 9.0), 3);
        let deep = smoothstep(-0.15, 0.0, d);
        let rub = fbm(p * 5.0 + 11.0, 4);
        var wood = mix(hex(0xEE9A34), hex(0x7C260C), clamp(0.08 + 0.95 * deep + 0.55 * (rub - 0.5), 0.0, 1.0));
        wood = mix(wood, hex(0xFFC45E), 0.60 * exp(-length((p - vec2f(0.0, 0.02)) * vec2f(5.5, 3.6))));
        wood *= 1.0 - 0.30 * grain;
        wood *= 0.88 + 0.24 * hair;
        // Silky cross figure that shimmers.
        wood *= 1.0 + 0.05 * sin(p.y * 210.0 + 9.0 * fbm(p * 14.0, 2));
        // The arch turns away from the light on the lower right.
        let e = 0.012;
        let turn = normalize(vec2f(body(p + vec2f(e, 0.0)) - d, body(p + vec2f(0.0, e)) - d) + 0.00001);
        let towards = dot(rot(LEAN) * turn, normalize(vec2f(-0.62, -0.78)));
        let flank = exp(-pow((d + 0.050) / 0.030, 2.0));
        wood *= 1.0 + 0.42 * towards * flank;
        wood += hex(0xFFE3B0) * 0.30 * pow(max(towards, 0.0), 3.0) * exp(-pow((d + 0.047) / 0.011, 2.0));
        // A broad gleam on the varnish.
        let gleam = exp(-pow((p.x + 0.115 - 0.25 * (p.y + 0.3) * (p.y + 0.3)) / 0.020, 2.0)) * smoothstep(-0.44, -0.30, p.y) * smoothstep(-0.10, -0.22, p.y);
        wood += hex(0xFFF0CC) * 0.20 * gleam;
        var belly = ink(wood);
        belly.rough = 0.16;
        belly.height = 0.62 + 0.30 * smoothstep(0.0, -0.10, d) + 0.05 * exp(-pow((d + 0.006) / 0.005, 2.0));
        let on = fill((d + 0.004) * LONG);
        out = over(out, belly, on);
        // Purfling.
        let inlay = abs(abs(d + 0.0225) - 0.0024) - 0.0010;
        out = over(out, ink(hex(0x22130C)), 0.92 * fill(inlay * LONG));
        out = over(out, ink(hex(0xF0C987)), 0.8 * fill((abs(d + 0.0225) - 0.0013) * LONG));
        // The worn, lighter edge.
        out.color = mix(out.color, hex(0xE8A24A), 0.35 * on * exp(-pow((d + 0.009) / 0.004, 2.0)));

        let hole = sound_hole(p);
        out.color *= 1.0 - 0.30 * smoothstep(0.012, 0.0, hole);
        let lip = sound_hole(p + vec2f(0.0022, 0.0030));
        out = over(out, ink(hex(0xE9A552)), 0.7 * fill(hole * LONG - 0.15));
        var dark = ink(mix(hex(0x0B0503), hex(0x3A170A), smoothstep(0.0, -0.006, lip)));
        dark.height = 0.15;
        dark.rough = 0.9;
        out = over(out, dark, fill(hole * LONG));
    }

    // Neck and fingerboard, up and out of the picture.
    let above = -p.y;
    let board = max(abs(p.x) - mix(0.0315, 0.0215, clamp((above - 0.10) / 0.60, 0.0, 1.0)), 0.105 - above);
    out.color *= mix(0.30, 1.0, smoothstep(-0.004, 0.026, max(abs(p.x - 0.010) - 0.030, 0.088 - above)));
    let across = p.x / 0.031;
    var black = ebony(exp(-pow((across + 0.45) / 0.24, 2.0)) * (0.7 + 0.5 * noise(vec2f(p.y * 14.0, 2.0))));
    black.height = 0.96 - 0.10 * across * across;
    out = over(out, black, fill(board * LONG));
    out.color += hex(0x9FA8B8) * 0.35 * line((above - 0.1062) * LONG, 0.35) * fill(board * LONG);

    // Tailpiece with four fine tuners.
    let s = clamp((p.y - 0.175) / 0.255, 0.0, 1.0);
    let wide = mix(0.0365, 0.0125, pow(s, 0.8));
    let tail = max(abs(p.x) - wide, max(0.175 - 0.10 * p.x * p.x * 40.0 - p.y, p.y - 0.430));
    let tail_shade = max(abs(p.x - 0.011) - wide, max(0.190 - p.y, p.y - 0.446));
    // Gut to the button at the end.
    let gut = max(abs(abs(p.x) - 0.0055) - 0.0016, max(0.42 - p.y, p.y - 0.497));
    out.color *= mix(0.30, 1.0, smoothstep(-0.004, 0.020, tail_shade));
    out = over(out, ebony(0.35), fill(gut * LONG));
    let saddle = max(abs(p.x) - 0.024, abs(p.y - 0.487) - 0.007);
    out = over(out, ebony(0.4 * smoothstep(0.01, -0.01, p.x)), fill(saddle * LONG));
    var tail_ink = ebony(exp(-pow((p.x / wide + 0.35) / 0.22, 2.0)));
    tail_ink.height = 0.90;
    out = over(out, tail_ink, fill(tail * LONG));

    // Bridge of pale maple, seen from above with its two feet.
    let bow = 0.022 + 1.1 * p.x * p.x;
    let feet = max(abs(abs(p.x) - 0.043) - 0.015, abs(p.y - 0.022) - 0.0085);
    out.color *= mix(0.32, 1.0, smoothstep(-0.003, 0.022, max(abs(p.x - 0.010) - 0.054, abs(p.y - 0.040) - 0.010)));
    var maple = ink(mix(hex(0xF3D9A4), hex(0xB98246), smoothstep(-0.006, 0.010, p.y - bow) + 0.25 * noise(p * vec2f(260.0, 60.0))));
    maple.height = 0.95;
    out = over(out, maple, fill(feet * LONG));
    out = over(out, maple, fill(max(abs(p.x) - 0.052, abs(p.y - bow) - 0.0050) * LONG));

    // The strings run from the tailpiece over the bridge and out at the top.
    let whole = clamp((0.022 - p.y) / 0.75, 0.0, 1.0);
    let spread = select(mix(0.0113, 0.0058, whole), mix(0.0113, 0.0085, clamp((p.y - 0.022) / 0.17, 0.0, 1.0)), p.y > 0.022);
    if p.y < 0.205 {
        for (var i = 0; i < 4; i++) {
            let n = f32(i) - 1.5;
            let x = p.x - n * spread;
            let thick = mix(0.0020, 0.0009, f32(i) / 3.0);
            var ring = 0.0;
            if i == 2 && p.y < 0.022 {
                // Still ringing: a slim spindle of light.
                ring = 0.0072 * sin(PI * clamp((0.022 - p.y) / 0.62, 0.0, 1.0));
            }
            out.color *= 1.0 - 0.38 * fill((abs(x - 0.0045) - thick) * LONG) * step(p.y, 0.17);
            let sheen = 0.65 + 0.35 * sin(p.y * 1400.0) * step(f32(i), 2.5);
            var steel = ink(mix(hex(0xB9BCC4), hex(0xFFF6DC), smoothstep(thick, -thick, x)) * sheen);
            steel.foil = 0.5;
            steel.rough = 0.25;
            steel.height = 1.0;
            if ring > thick {
                let blur = fill((abs(x) - ring) * LONG);
                let edge = smoothstep(0.55, 1.0, abs(x) / ring);
                out = over(out, steel, blur * mix(0.16, 0.85, edge));
            } else {
                out = over(out, steel, fill((abs(x) - thick) * LONG));
            }
        }
    }
    for (var i = 0; i < 4; i++) {
        let c = vec2f((f32(i) - 1.5) * 0.0125, 0.207 + 0.006 * abs(f32(i) - 1.5));
        let w = p - c;
        out.color *= 1.0 - 0.5 * smoothstep(0.009, 0.004, length(w - vec2f(0.0012, 0.0020)));
        var screw = ink(mix(hex(0xFFE7A8), hex(0xA9752A), smoothstep(-0.005, 0.005, w.x + w.y)));
        screw.foil = 0.7;
        screw.height = 1.0;
        let knurl = 0.0049 + 0.0004 * cos(atan2(w.y, w.x) * 14.0);
        out = over(out, screw, fill((length(w) - knurl) * LONG));
        out = over(out, ink(hex(0x5E3D12)), fill(max(abs(w.y) - 0.0006, abs(w.x) - 0.0035) * LONG));
    }
    return out;
}

// The bow along +x, with the frog at the left.
fn bow(under: Ink, at: vec2f) -> Ink {
    let p = rot(0.045) * (at - vec2f(-66.0, 8.4));
    var out = under;
    let arch = 0.9 * sin(clamp(p.x / 150.0, 0.0, 1.0) * PI);
    let stick = abs(p.y + arch) - 0.95;
    let hair = max(abs(p.y - 3.0) - 0.55, 9.0 - p.x);
    let below = p - vec2f(0.8, 1.7);
    out.color *= mix(0.42, 1.0, smoothstep(-0.6, 1.8, min(max(abs(below.y + arch) - 0.95, -9.0 - p.x), max(abs(below.y - 3.0) - 0.55, 9.0 - p.x))));
    var white = ink(hex(0xF5EEDC) * (0.72 + 0.4 * noise(vec2f(p.x * 0.25, p.y * 14.0))));
    white.height = 0.6;
    out = over(out, white, fill(hair));
    // Pernambuco.
    let v = (p.y + arch) / 0.95;
    var wood = ink(mix(hex(0xD9702E), hex(0x5A1F0C), smoothstep(-0.7, 0.9, v)) * (0.85 + 0.3 * noise(vec2f(p.x * 0.5, p.y * 5.0))));
    wood.color += hex(0xFFE2B8) * 0.45 * exp(-pow((v + 0.35) / 0.22, 2.0));
    wood.height = 0.8 - 0.2 * v * v;
    wood.rough = 0.2;
    out = over(out, wood, fill(max(stick, -9.0 - p.x)));
    // Silver winding and leather.
    if p.x > 9.5 && p.x < 22.0 {
        var wire = ink(mix(hex(0xF2F4F6), hex(0x6F757E), smoothstep(-0.6, 0.9, v)) * (0.75 + 0.35 * sin(p.x * 9.0)));
        wire.foil = 0.7;
        wire.height = 0.86;
        out = over(out, wire, fill(stick - 0.12));
    }
    // The ebony frog with its pearl eye.
    let frog = box(p - vec2f(3.4, 2.0), vec2f(6.0, 2.0), 0.7);
    var dark = ebony(0.5 * smoothstep(0.4, -0.8, p.y - 1.2));
    dark.height = 0.75;
    out = over(out, dark, fill(max(frog, 0.5 - p.y)));
    let pearl = length(p - vec2f(3.2, 2.3)) - 0.95;
    var shell = ink(mix(hex(0xF6F0EC), hex(0x9CC7CF), 0.5 + 0.5 * sin(p.x * 3.0 + p.y * 4.0)));
    shell.height = 0.8;
    out = over(out, ink(hex(0xC9CDD2)), fill(pearl - 0.28));
    out = over(out, shell, fill(pearl));
    var silver = ink(hex(0xD9DDE2));
    silver.foil = 0.8;
    silver.height = 0.8;
    out = over(out, silver, fill(box(p - vec2f(9.6, 2.5), vec2f(0.8, 1.7), 0.3)));
    out = over(out, silver, fill(box(p - vec2f(-9.8, 0.0), vec2f(1.4, 1.1), 0.4)));
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out = velvet(p);
    out = bow(out, p);
    out = violin(out, p);
    // A scale of small gold studs around each knob.
    let knobs = array(vec2f(-58.0, -43.5), vec2f(-28.0, -43.5), vec2f(-58.0, -13.5), vec2f(-28.0, -13.5));
    for (var i = 0; i < 4; i++) {
        let w = p - knobs[i];
        let l = length(w);
        if l < 14.0 {
            out.color *= mix(0.55, 1.0, smoothstep(8.0, 13.5, l));
            let n = clamp(round(atan2(w.x, -w.y) / (PI / 6.0)), -5.0, 5.0);
            let c = 10.6 * vec2f(sin(n * PI / 6.0), -cos(n * PI / 6.0));
            let r = select(0.42, 0.65, abs(n) == 5.0 || n == 0.0);
            var stud = ink(mix(hex(0xFFEBB0), hex(0xA8742A), smoothstep(-0.5, 0.6, w.x - c.x + w.y - c.y)));
            stud.foil = 0.7;
            stud.height = 0.7;
            out = over(out, stud, fill(length(w - c) - r));
        }
    }
    return out;
}
