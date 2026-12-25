// A lighthouse on its headland in the last light. The lamp throws two beams into
// the mist, and the keeper's windows are lit.

const LAMP: vec2f = vec2f(17.0, -41.0);
const HORIZON: f32 = 6.0;
const BASE: f32 = 9.0;
const KNOB: vec2f = vec2f(-19.0, 3.5);

fn brass() -> Ink {
    var i = ink(hex(0xE8B65E));
    i.foil = 1.0;
    i.rough = 0.2;
    i.height = 1.0;
    return i;
}

fn stars(p: vec2f, scale: f32) -> f32 {
    let q = p / scale + 9.0;
    let h = hash22(floor(q));
    let d = distance(fract(q), 0.2 + 0.6 * h) * scale;
    return step(0.55, hash21(floor(q) + 4.0)) * (fill(d - 0.08 - 0.2 * h.x * h.x) + 0.2 * exp(-d * 4.0));
}

fn sky(p: vec2f) -> vec3f {
    let up = HORIZON - p.y;
    var c = mix(hex(0xF7A66B), hex(0xB9738C), smoothstep(0.0, 11.0, up));
    c = mix(c, hex(0x35558A), smoothstep(7.0, 28.0, up));
    c = mix(c, hex(0x0D1D42), smoothstep(22.0, 64.0, up));
    // Long clouds, lit from below where the sun went down.
    let q = vec2f(p.x * 0.022 + p.y * 0.01, p.y * 0.15);
    let body = fbm(q + 0.4 * fbm(q * 2.2 + 3.0, 4) + 7.0, 6);
    let under = fbm(q + vec2f(0.0, 0.09) + 0.4 * fbm(q * 2.2 + 3.0, 4) + 7.0, 6);
    let cover = smoothstep(0.50, 0.68, body);
    let lit = mix(hex(0x2B3C68), hex(0xFFAF7E), saturate(0.45 + 7.0 * (body - under)) * exp(-up * 0.035));
    c = mix(c, lit, cover * 0.75);
    return c + hex(0xE4ECFF) * stars(p, 5.0) * smoothstep(24.0, 40.0, up) * (1.0 - cover);
}

// How bright the light of the lamp is in the mist.
fn beam(p: vec2f) -> f32 {
    let q = p - LAMP;
    var sum = 0.0;
    for (var side = -1.0; side < 2.0; side += 2.0) {
        let way = normalize(vec2f(side, 0.10 * side - 0.03));
        let along = dot(q, way);
        let off = abs(way.x * q.y - way.y * q.x);
        let width = 1.2 + 0.17 * max(along, 0.0);
        let core = exp(-pow(off / width, 2.0) * 2.2);
        sum += core * smoothstep(0.0, 3.0, along) * exp(-along * 0.012);
    }
    let mist = 0.55 + 0.9 * fbm(vec2f(p.x * 0.07, p.y * 0.11) + 2.0, 5);
    return sum * mist;
}

fn land(x: f32) -> f32 {
    let rise = smoothstep(-7.0, 8.0, x);
    return mix(34.0, BASE, rise) - 1.6 * (fbm(vec2f(x * 0.25, 1.0), 4) - 0.5) * (1.0 + 2.0 * (1.0 - rise));
}

fn crag(p: vec2f) -> f32 {
    return ridged(vec2f(p.x * 0.085 + 0.025 * p.y, p.y * 0.05) + 3.0, 6);
}

fn paint(p: vec2f) -> Ink {
    var out = ink(sky(p));
    out.height = 0.1;
    out.rough = 0.5;
    let ray = beam(p);
    out.color = min(out.color + hex(0xFFE9B8) * ray * 0.30, vec3f(1.0));
    out.glow = hex(0xFFDC98) * ray * 0.55;

    // Far coast.
    let coast = HORIZON - 1.2 - 5.0 * fbm(vec2f(p.x * 0.05 + 4.0, 0.0), 5) * smoothstep(20.0, -42.0, p.x);
    out = over(out, ink(mix(hex(0x3F4470), hex(0xA66F86), smoothstep(coast, HORIZON, p.y))), fill(coast - p.y));

    // The sea: long swells that shorten towards the horizon.
    let depth = p.y - HORIZON;
    if depth > -0.5 {
        let far = 13.0 * log(max(depth, 0.0) + 3.0);
        let q = vec2f(p.x * 0.085, far) + vec2f(0.0, 0.7 * sin(p.x * 0.11 + 0.2 * p.y));
        let swell = fbm(q, 6);
        let slope = swell - fbm(q + vec2f(0.05, 0.16), 6);
        var water = mix(hex(0xC98579), hex(0x22497A), smoothstep(0.0, 14.0, depth));
        water = mix(water, hex(0x081630), smoothstep(12.0, 44.0, depth));
        water *= 0.62 + 0.75 * swell + 2.0 * slope;
        water += hex(0xFFB07A) * smoothstep(0.02, 0.10, slope) * exp(-depth * 0.09) * 0.5;
        // The lamp's own path over the water.
        let path = exp(-pow((p.x + 6.0) / (5.0 + 0.32 * depth), 2.0)) * smoothstep(0.0, 0.07, slope) * exp(-depth * 0.03);
        var sea = ink(max(water, vec3f(0.0)) + hex(0xFFDDA0) * path * 0.35);
        sea.glow = hex(0xFFD890) * path * 0.35;
        sea.rough = 0.25;
        sea.height = 0.15 + 0.4 * swell;
        out = over(out, sea, fill(-depth));
    }

    // The headland, in facets of wet rock with grass on top.
    let top = land(p.x);
    let into = p.y - top;
    let foot = 25.0 + 3.0 * fbm(vec2f(p.x * 0.13, 5.0), 4) - 0.05 * p.x;
    let rock = crag(p);
    let relief = rock - crag(p + vec2f(0.7, 0.5));
    var cliff = ink(mix(hex(0x1C2238), hex(0x6B5F6E), rock * 0.9) * (0.7 + 0.5 * noise(p * 2.0)));
    cliff.color = max(cliff.color + hex(0xFFA878) * relief * 1.7, hex(0x070B18));
    cliff.color *= mix(1.15, 0.45, smoothstep(2.0, 20.0, into));
    let blades = noise(vec2f(p.x * 3.5, p.y * 0.6));
    let turf = smoothstep(3.6, 1.2, into + 3.0 * (fbm(p * 0.3, 3) - 0.5));
    cliff.color = mix(cliff.color, mix(hex(0x20382E), hex(0x7C8A4E), blades * smoothstep(3.0, -0.3, into)), turf * 0.9);
    cliff.color += hex(0xFFB987) * line(into - 0.2, 0.35) * 0.30;
    cliff.rough = 0.75;
    cliff.height = 0.35 + 0.5 * rock;
    out = over(out, cliff, min(fill(-into), fill(p.y - foot)));
    // Surf around its foot.
    let wash = p.y - foot;
    let lace = fbm(vec2f(p.x * 0.35, p.y * 0.9) + 0.8 * fbm(p * 0.5, 3), 5);
    let reach = smoothstep(-3.0, 0.4, wash) * smoothstep(9.0, 0.6, wash) * smoothstep(-9.0, -2.0, p.x);
    var foam = ink(mix(hex(0x7F9AC0), hex(0xF6E9E2), lace));
    foam.height = 0.75;
    foam.rough = 0.8;
    out = over(out, foam, reach * smoothstep(0.42 + 0.03 * max(wash, 0.0), 0.60 + 0.03 * max(wash, 0.0), lace));

    // The keeper's cottage.
    let h = p - vec2f(33.0, BASE - 1.5);
    let walls = box(h, vec2f(5.2, 3.0), 0.1);
    var plaster = ink(mix(hex(0xC9B6B4), hex(0x6E6E8C), smoothstep(-5.0, 5.0, h.x)) * (0.85 + 0.25 * noise(p * 3.0)));
    plaster.height = 0.7;
    out = over(out, plaster, fill(walls));
    let eave = max(abs(h.x) - 6.0 + 0.55 * max(-h.y - 3.0, 0.0), max(-h.y - 6.2, h.y + 2.8));
    var slate = ink(hex(0x3A3550) * (0.7 + 0.6 * noise(vec2f(p.x * 1.6, floor(p.y * 2.2)))));
    slate.color += hex(0xFFA27A) * 0.16 * smoothstep(3.0, -6.0, h.x);
    slate.height = 0.85;
    out = over(out, slate, fill(eave));
    out = over(out, slate, fill(box(h - vec2f(3.0, -6.2), vec2f(0.8, 1.6), 0.1)));
    let pane = min(box(h - vec2f(-2.4, -0.2), vec2f(0.75, 0.95), 0.1), box(h - vec2f(2.2, -0.2), vec2f(0.75, 0.95), 0.1));
    var window = ink(hex(0xFFD27A));
    window.glow = hex(0xFFB84E) * 0.8;
    out = over(out, window, fill(pane));
    out.glow += hex(0xFFA83E) * 0.10 * exp(-max(pane, 0.0) * 0.5);

    // The tower: white with red bands, round, and wider at its foot.
    let t = (p.y - LAMP.y - 6.0) / (BASE + 1.5 - LAMP.y - 6.0);
    let half = 4.5 + 2.2 * t + 1.7 * t * t * t;
    let u = (p.x - LAMP.x) / half;
    let body = max(abs(p.x - LAMP.x) - half, abs(t - 0.5) * 45.0 - 22.5);
    let bend = sqrt(max(1.0 - u * u, 0.0));
    // Rows of stone curve around it.
    let round_y = p.y + 0.55 * bend;
    let band = step(0.5, fract((round_y - LAMP.y - 6.0) / 17.0 + 0.02));
    var stone = mix(hex(0xF3E9DE), hex(0xC23A2E), band);
    let course = abs(fract(round_y / 1.9) - 0.5) * 1.9;
    let row = floor(round_y / 1.9);
    let joint = abs(fract(asin(clamp(u, -1.0, 1.0)) * 2.4 + 0.5 * row) - 0.5);
    stone *= 1.0 - 0.16 * smoothstep(0.80, 0.95, course) - 0.10 * smoothstep(0.46, 0.49, joint);
    stone *= 0.88 + 0.2 * fbm(vec2f(p.x * 0.9, p.y * 0.25), 4);
    // The afterglow comes from the left, the night from the right.
    let light = saturate(dot(normalize(vec2f(u, bend)), normalize(vec2f(-0.75, 0.55))));
    var tower = ink(stone * mix(hex(0x33406E), hex(0xFFE0C4), smoothstep(0.0, 0.95, light)));
    tower.color += hex(0x5B79B8) * 0.18 * smoothstep(0.75, 1.0, u);
    tower.rough = 0.55;
    tower.height = 0.55 + 0.45 * bend;
    out = over(out, tower, fill(body));
    for (var i = 0; i < 3; i++) {
        let w = p - vec2f(LAMP.x - 1.2 + 1.2 * f32(i), LAMP.y + 15.0 + 13.0 * f32(i));
        let slit = box(w, vec2f(0.75, 1.35), 0.7);
        out = over(out, ink(hex(0x3A2430)), fill(slit - 0.5));
        out = over(out, window, fill(slit));
    }
    let door = box(p - vec2f(LAMP.x - 1.0, BASE - 0.6), vec2f(1.5, 2.9), 1.4);
    out = over(out, ink(hex(0xE9D9C8)), fill(door - 0.5));
    out = over(out, ink(hex(0x24324F)), fill(door));

    // Gallery, lantern room and dome.
    let g = p - LAMP;
    out.glow += hex(0xFFD890) * 0.5 * exp(-length(g) * 0.20);
    out.color += hex(0xFFE2A8) * 0.18 * exp(-length(g) * 0.16);
    var iron = ink(hex(0x1D2436));
    iron.height = 0.9;
    iron.rough = 0.3;
    iron.color += hex(0xE89070) * 0.5 * smoothstep(1.0, -6.0, g.x);
    var glass = ink(hex(0xFFEFC4));
    glass.glow = hex(0xFFDF9C) * 0.8;
    glass.rough = 0.1;
    out = over(out, glass, fill(box(g, vec2f(3.6, 4.2), 0.2)));
    let bars = min(abs(abs(g.x) - 3.5) - 0.3, abs(abs(g.y) - 4.0) - 0.35);
    out = over(out, iron, fill(max(bars, box(g, vec2f(3.8, 4.4), 0.2))));
    let dome = max(length(vec2f(g.x, (g.y + 4.2) * 1.15)) - 4.4, g.y + 4.2);
    out = over(out, iron, fill(dome));
    var ember = ink(hex(0xC23A2E) * mix(0.35, 1.2, smoothstep(3.5, -3.0, g.x)));
    ember.height = 1.0;
    out = over(out, ember, fill(dome + 0.45));
    out = over(out, iron, fill(min(box(g - vec2f(0.0, -9.6), vec2f(0.28, 1.8), 0.1), length(g - vec2f(0.0, -9.0)) - 0.75)));
    out = over(out, iron, fill(box(g - vec2f(0.0, 5.3), vec2f(6.4, 0.65), 0.3)));
    let post = abs(fract(g.x / 1.55) - 0.5) * 1.55;
    let rail = max(min(post - 0.12, min(abs(g.y - 2.4), abs(g.y - 3.8)) - 0.14), box(g - vec2f(0.0, 3.6), vec2f(6.2, 1.4), 0.0));
    out = over(out, iron, fill(rail) * step(3.9, abs(g.x)));

    // Deep water under the name.
    out.color *= mix(1.0, 0.55, smoothstep(17.0, 25.0, p.y) * smoothstep(-2.0, 2.0, wash));

    // The dial.
    let k = p - KNOB;
    let r = length(k);
    out.color *= 1.0 - 0.6 * smoothstep(4.5, 0.0, length(k - vec2f(0.8, 1.4)) - 14.0);
    let plate = box(k - vec2f(0.0, 15.8), vec2f(8.2, 2.7), 2.7);
    var dark = ink(hex(0x0B1630));
    dark.height = 0.35;
    out = over(out, dark, fill(min(r - 14.4, plate)));
    out = over(out, brass(), line(min(r - 14.4, plate), 0.7));
    let turn = atan2(k.x, -k.y) / (PI / 12.0);
    let nearest = round(turn);
    let major = step(abs(nearest / 2.0 - round(nearest / 2.0)), 0.1);
    let tick = max(abs(turn - nearest) * (PI / 12.0) * r - 0.2, abs(r - 12.6) - mix(0.45, 0.9, major));
    var mark = ink(hex(0xFFE3AC));
    mark.glow = hex(0xFFCB74) * 0.35;
    return over(out, mark, fill(tick) * step(abs(nearest), 10.1));
}
