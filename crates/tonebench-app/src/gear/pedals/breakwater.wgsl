// A lighthouse at the end of its rocks, a lamp in the dusk, and a breaker that
// curls towards it.

const LAMP: vec2f = vec2f(32.0, -40.0);

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.85;
    return out;
}

fn sea(p: vec2f, near: f32) -> vec3f {
    // Waves lie closer together the further out they are.
    let depth = max(p.y - 2.0, 0.3);
    let q = vec2f(p.x * 6.0 / (depth + 7.0), 26.0 * log(depth + 3.0));
    let swell = fbm(vec2f(q.x * 0.5, q.y * 0.3), 5);
    let chop = ridged(vec2f(q.x * 1.3 + 4.0, q.y * 0.42), 4);
    var c = mix(hex(0x2C7F8E), hex(0x0A2A44), near);
    c = mix(c, hex(0x5FB7B4), smoothstep(0.52, 0.78, swell) * 0.55);
    return c * (0.62 + 0.75 * chop);
}

// Stones piled up: height of the light on them, and the gaps in between.
fn stones(p: vec2f) -> vec2f {
    let q = rot(0.2) * p * vec2f(0.21, 0.27);
    let c = cells(q);
    let tilt = noise(q * 2.2 + 3.0);
    return vec2f(tilt, c.y - c.x);
}

fn paint(p: vec2f) -> Ink {
    // Dusk: deep blue overhead, rose and gold at the horizon.
    let low = smoothstep(-62.0, 3.0, p.y);
    var out = ink(mix(hex(0x12305E), hex(0x4F86A8), smoothstep(0.0, 0.55, low)));
    out.color = mix(out.color, hex(0xF2A28A), smoothstep(0.45, 0.88, low));
    out.color = mix(out.color, hex(0xFFD9A0), smoothstep(0.82, 1.0, low));
    out.height = 0.3;
    // Clouds in long banks, bright underneath.
    let bank = fbm(vec2f(p.x * 0.028 + 2.0, p.y * 0.085 - 0.012 * p.x), 6);
    let under = fbm(vec2f(p.x * 0.028 + 2.0, (p.y + 2.6) * 0.085 - 0.012 * p.x), 6);
    let cloud = smoothstep(0.47, 0.66, bank);
    let lit = clamp((bank - under) * 7.0 + 0.45, 0.0, 1.0);
    let puff = mix(mix(hex(0x27426F), hex(0x8D6A86), low), mix(hex(0x8FA9C4), hex(0xFFC9A0), low), lit);
    out.color = mix(out.color, puff, 0.85 * cloud);
    // First stars.
    let s = floor(p * 0.36);
    let star = distance(p * 0.36, s + 0.2 + 0.6 * hash22(s)) / 0.36;
    let bright = step(0.86, hash21(s + 9.0)) * (1.0 - smoothstep(-50.0, -28.0, p.y)) * (1.0 - cloud);
    out = over(out, foil(hex(0xFFFFFF)), fill(star - 0.26) * bright);

    // The beam, to both sides.
    let w = p - LAMP;
    let r = length(w);
    let tilt = rot(-0.10) * w;
    let wedge = abs(tilt.y) - 0.6 - 0.12 * abs(tilt.x);
    let beam = (1.0 - smoothstep(-2.2, 0.4, wedge)) * exp(-abs(tilt.x) / 60.0);
    out.color = mix(out.color, hex(0xFFEBB4), 0.62 * beam);
    out.glow += hex(0xFFDE9A) * (0.30 * beam + 0.8 * exp(-r / 5.0));
    out.color += hex(0xFFDB98) * 0.55 * exp(-r / 7.0);

    // The sea out to the horizon.
    let far = p.y - 2.0;
    var water = ink(sea(p, smoothstep(2.0, 34.0, p.y)));
    water.rough = 0.2;
    water.height = 0.35;
    // The horizon's gold lies on it in broken strokes.
    let gleam = smoothstep(0.52, 0.7, ridged(vec2f(p.x * 0.09, 14.0 * log(max(far, 0.1) + 2.0)), 3));
    water.color = mix(water.color, hex(0xFFC993), gleam * exp(-far / 9.0) * 0.85);
    out = over(out, water, fill(-far));

    // The tower.
    let t = (p.y + 34.0) / 50.0;
    let half = mix(4.3, 7.2, clamp(t, 0.0, 1.0) * clamp(t, 0.0, 1.0) * 0.6 + 0.4 * clamp(t, 0.0, 1.0));
    let across = w.x / half;
    let round_of = sqrt(max(1.0 - across * across, 0.0));
    let shade = 0.32 + 0.75 * clamp(-0.62 * across + 0.66 * round_of, 0.0, 1.0);
    let body = max(abs(w.x) - half, max(-34.0 - p.y, p.y - 18.0));
    // Red and white bands curve with the wall.
    let turn = fract((p.y + 34.0 - 1.4 * round_of) / 20.0);
    let edge = min(abs(turn - 0.5), min(turn, 1.0 - turn)) * 20.0;
    var wall = ink(select(hex(0xF7EBDC), hex(0xB92F2B), turn < 0.5));
    // Courses of masonry.
    let course = (p.y - 1.4 * round_of) / 1.7;
    let joint = min(abs(course - round(course)) * 1.7, abs(fract(asin(clamp(across, -1.0, 1.0)) * 2.2 + 0.5 * floor(course + 0.5)) - 0.5) * half * 0.8);
    wall.color *= mix(0.80, 1.0, smoothstep(0.02, 0.16, joint)) * (0.9 + 0.2 * noise(p * 1.3));
    wall.color *= mix(0.72, 1.0, smoothstep(0.0, 0.3, edge));
    wall.color = wall.color * shade + hex(0xE98B70) * 0.10 * smoothstep(0.4, 1.0, across);
    wall.height = 0.55 + 0.4 * round_of;
    out = over(out, wall, fill(body));
    // Windows with light behind them.
    for (var i = 0; i < 3; i++) {
        let y = -25.0 + 14.0 * f32(i);
        let q = p - vec2f(LAMP.x - 1.2, y);
        let pane = box(q, vec2f(0.95, 1.6), 0.9);
        out = over(out, ink(hex(0x3A1F24)), fill(pane - 0.45));
        var lamp = ink(hex(0xFFD27F));
        lamp.glow = hex(0xFFB95E) * 0.8;
        out = over(out, lamp, fill(max(pane, 0.12 - abs(q.x))));
    }
    // Gallery, lantern and roof.
    var iron = foil(hex(0x46535E));
    iron.color *= 0.5 + 0.9 * clamp(0.5 - w.x / 12.0, 0.0, 1.0);
    let glass = box(w - vec2f(0.0, 0.2), vec2f(2.9, 3.4), 0.3);
    var room = ink(mix(hex(0xFFFBE8), hex(0xFFC467), smoothstep(0.0, 3.6, length(w * vec2f(1.0, 0.7)))));
    room.glow = hex(0xFFDD98) * 1.0;
    out = over(out, room, fill(glass));
    let bars = min(abs(abs(w.x) - 1.05), min(abs(w.y), abs(glass)));
    out = over(out, iron, fill(max(bars - 0.17, glass - 0.2)));
    let floor_ = box(w - vec2f(0.0, 5.0), vec2f(6.3, 0.75), 0.3);
    let brace = max(abs(w.x) - (6.0 - 1.0 * (w.y - 5.6)), abs(w.y - 6.6) - 0.9);
    let rail = max(min(abs(w.y - 2.4) - 0.16, abs(fract(w.x / 1.25) - 0.5) * 1.25 - 0.12), max(abs(w.x) - 6.0, abs(w.y - 3.3) - 0.95));
    out = over(out, iron, max(fill(floor_), max(fill(brace), fill(rail))));
    let up = -(w.y + 3.2);
    let dome = max(abs(w.x) - 3.9 * sqrt(max(1.0 - up / 3.6, 0.0)), -up);
    var red = ink(hex(0xA92A27) * (0.55 + 0.8 * clamp(0.5 - w.x / 7.0, 0.0, 1.0)));
    red.height = 0.9;
    out = over(out, red, fill(dome));
    out = over(out, foil(hex(0xFFE0A0)), max(fill(length(w + vec2f(0.0, 7.2)) - 0.8), fill(max(abs(w.x) - 0.16, abs(w.y + 9.2) - 1.5))));

    // The breakwater it stands on.
    let top = 15.0 - 5.5 * smoothstep(12.0, 24.0, p.x) + 1.6 * (noise(vec2f(p.x * 0.35, 3.0)) - 0.5) + 16.0 * (1.0 - smoothstep(2.0, 16.0, p.x));
    let pile = p.y - top;
    let stone = stones(p);
    var rock = ink(mix(hex(0x18242F), hex(0x7C7B80), stone.x * stone.x * 1.3));
    rock.color *= 0.35 + 0.65 * smoothstep(0.02, 0.24, stone.y);
    rock.color += hex(0xFFB98C) * 0.16 * exp(-pile / 2.5) * stone.x;
    rock.height = 0.35 + 0.5 * smoothstep(0.0, 0.4, stone.y);
    out = over(out, rock, fill(-pile));

    // The breaker: a shoulder of water that rises from the left, and a lip that is
    // thrown over a hollow.
    let c = p - vec2f(-13.0, 13.0);
    let radius = length(c);
    let around = atan2(c.x, -c.y);
    let ruffle = noise(vec2f(p.x * 0.5, 7.0)) - 0.5;
    let shoulder = -4.5 + 0.0125 * c.x * c.x + 0.8 * ruffle;
    let past = clamp((around + 0.15) / 2.0, 0.0, 1.0) * smoothstep(0.0, 6.0, c.x);
    let inner = mix(10.0, 16.6, past * past);
    let outer = 17.5 + 0.7 * ruffle - 0.8 * past;
    let shoulder_in = p.y - shoulder;
    let behind = max(-shoulder_in, max(c.x, inner - radius));
    let lip = max(max(radius - outer, inner - radius), max(-c.x - 1.0, around - 1.85));
    let hollow = radius - inner;
    let base = 25.5 + 0.7 * sin(p.x * 0.23) - p.y;
    let wave = min(min(behind, lip), hollow);

    // Streaks of water drawn up the face and around the hollow.
    let climb = ridged(vec2f((c.x + 0.030 * c.y * c.y) * 0.16 + 3.0, p.y * 0.045), 5);
    let unit = c / max(radius, 0.01);
    let turned = ridged(vec2f(radius * 0.36 + 9.0, 3.0) + rot(0.09 * radius) * unit * 0.8, 5);
    let along = mix(mix(climb, turned, smoothstep(17.0, 11.0, radius)), turned, smoothstep(-9.0, 3.0, c.x));
    let depth = max(select(outer - radius, shoulder_in, c.x < 0.0), 0.0);
    var teal = mix(hex(0x0A4358), hex(0x2FA09C), exp(-depth / 9.0));
    teal *= 0.55 + 0.95 * along;
    // Light through the thin crest.
    teal = mix(teal, hex(0xB6F0CF), 0.62 * exp(-depth / 2.2) * (0.6 + 0.6 * along));
    let cave = mix(hex(0x04202F), hex(0x1C8088), smoothstep(1.0, 16.0, radius) * (0.62 - 0.4 * unit.x));
    teal = mix(teal, cave * (0.5 + 1.0 * along), fill(hollow));
    var roll = ink(teal);
    roll.height = mix(0.8, 0.3, smoothstep(0.5, -4.0, hollow));
    roll.rough = 0.14;
    // The lip throws a shadow into the hollow.
    roll.color *= mix(0.55, 1.0, smoothstep(0.0, 5.0, -hollow + 5.0 * step(0.0, hollow)));
    out = over(out, roll, fill(wave));
    var trough = ink(mix(hex(0x1B7480), hex(0x0D4256), smoothstep(24.0, 34.0, p.y)) * (0.7 + 0.6 * ridged(p * vec2f(0.05, 0.2) + 6.0, 4)));
    trough.rough = 0.18;
    out = over(out, trough, fill(base));

    // Foam: along the crest, torn off the lip, and where it lands.
    let bubbles = fbm(p * 0.42, 5);
    let grain = fbm(p * 1.1 + 5.0, 4);
    let torn = 5.5 * (bubbles - 0.5) + 2.5 * (grain - 0.5);
    let crest = 1.0 - smoothstep(0.0, 1.8, abs(shoulder_in - 0.6) + torn);
    let rim = 1.0 - smoothstep(0.3, 2.4, abs(radius - outer + 0.8) + torn);
    let tip = distance(p, vec2f(-13.0, 13.0) + 16.6 * vec2f(sin(1.75), -cos(1.75)));
    let falls = 1.0 - smoothstep(1.0, 5.0, max(tip - 1.5, max(abs(p.x - 3.6 - 0.10 * (p.y - 16.0)) - 1.4, 16.0 - p.y)) + torn);
    let lands = smoothstep(24.0, 29.5, p.y + 1.7 * torn + 4.0 * exp(-pow((p.x - 5.0) / 9.0, 2.0)));
    var foam = ink(mix(hex(0x9CC6D2), hex(0xFFF9EE), smoothstep(0.32, 0.66, 0.6 * bubbles + 0.4 * grain)));
    foam.height = 0.9;
    foam.rough = 0.8;
    out = over(out, foam, crest * smoothstep(1.5, -1.5, c.x));
    out = over(out, foam, rim * smoothstep(-1.5, 1.5, c.x) * step(around, 1.9) * mix(0.75, 1.0, past));
    out = over(out, foam, max(falls * step(p.y, 27.0), lands));
    // Thin threads of foam that stretch as the face steepens.
    let thread = smoothstep(0.80, 0.95, ridged(vec2f((c.x + 0.030 * c.y * c.y) * 0.13 + 9.0, p.y * 0.10), 3));
    out = over(out, foam, 0.5 * thread * fill(behind) * smoothstep(1.0, 6.0, shoulder_in));

    // Spray where it meets the stones.
    let cell = floor(p * 0.8);
    let drop = distance(p * 0.8, cell + hash22(cell + 4.0)) / 0.8;
    let burst = exp(-length((p - vec2f(12.0, 13.0)) * vec2f(0.9, 0.8)) / 6.5);
    out = over(out, foam, fill(drop - 0.75 * hash21(cell + 2.0) * burst * 1.7) * step(0.12, burst));
    out.color = mix(out.color, hex(0xF6F4EA), 0.55 * smoothstep(0.35, 0.95, burst + 0.6 * (bubbles - 0.5)));

    // Quiet, deep water below, for the name.
    let deep = smoothstep(31.0, 36.5, p.y + 3.0 * (bubbles - 0.5));
    var calm = ink(mix(hex(0x0E3B52), hex(0x061D30), smoothstep(33.0, 60.0, p.y)) * (0.86 + 0.28 * fbm(vec2f(p.x * 0.05, p.y * 0.3), 4)));
    calm.height = 0.3;
    calm.rough = 0.25;
    out = over(out, calm, deep);

    // Portholes for the knobs, with plates for their labels.
    let holes = array(vec4f(-39.0, -37.5, 8.5, 8.6), vec4f(-14.0, -37.5, 8.5, 8.0), vec4f(11.0, -37.5, 8.5, 7.0));
    for (var i = 0; i < 3; i++) {
        let k = holes[i];
        let v = p - k.xy;
        let l = length(v);
        let plate = min(l - k.z - 3.0, box(v - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.5), 1.2));
        out.color *= mix(0.45, 1.0, smoothstep(0.0, 3.4, plate));
        var navy = ink(hex(0x0B2740));
        navy.height = 0.6;
        out = over(out, navy, fill(plate));
        out = over(out, foil(hex(0xE9BE74)), line(plate, 0.6));
        // Eight bolts and a scale.
        let a = atan2(v.x, -v.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * l;
        out = over(out, foil(hex(0xF5DDA8)), fill(max(off - 0.2, abs(l - k.z - 1.5) - 0.6)) * step(abs(round(a)), 5.1));
    }
    return out;
}
