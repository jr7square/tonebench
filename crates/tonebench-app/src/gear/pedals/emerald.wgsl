// A step-cut emerald, seen from above. Light is followed through the stone from
// facet to facet, so the pattern inside it is what a real cut would show.

const GEM: vec2f = vec2f(0.0, -22.5);
const SIZE: vec2f = vec2f(43.5, 35.0);
const CORNER: f32 = 48.5;
const GIRDLE: f32 = 1.2;
const TABLE: f32 = 13.0;
const INDEX: f32 = 1.58;

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.2;
    out.height = 0.9;
    return out;
}

// Distance to the outline: a rectangle with its corners cut off.
fn outline(p: vec2f) -> f32 {
    let q = abs(p);
    return max(max(q.x - SIZE.x, q.y - SIZE.y), dot(q, vec2f(0.70710678)) - CORNER);
}

// The eight sides, outwards, with the distance from the middle.
fn side(i: i32) -> vec3f {
    let s = vec2f(f32(1 - 2 * (i & 1)), f32(1 - (i & 2)));
    if i < 4 {
        return vec3f(s * 0.70710678, CORNER);
    }
    if i < 6 {
        return vec3f(s.x, 0.0, SIZE.x);
    }
    return vec3f(0.0, s.x, SIZE.y);
}

// Steps from the girdle inwards: inset, height, slope.
const CROWN = array<vec3f, 3>(vec3f(0.0, GIRDLE, 1.25), vec3f(4.0, GIRDLE + 5.0, 0.8), vec3f(9.0, GIRDLE + 9.0, 0.42));
const PAVILION = array<vec3f, 5>(vec3f(0.0, -GIRDLE, 1.42), vec3f(5.5, -GIRDLE - 7.8, 1.16), vec3f(11.5, -GIRDLE - 14.8, 0.98),
    vec3f(18.0, -GIRDLE - 21.2, 0.83), vec3f(25.5, -GIRDLE - 27.4, 0.68));

// Facet `k` as a plane: normal and distance. 0 is the table.
fn facet(k: i32) -> vec4f {
    if k == 0 {
        return vec4f(0.0, 0.0, 1.0, TABLE);
    }
    let s = side((k - 1) & 7);
    let step = (k - 1) / 8;
    var t = CROWN[min(step, 2)];
    var up = 1.0;
    if step > 2 {
        t = PAVILION[min(step - 3, 4)];
        up = -1.0;
    }
    let n = normalize(vec3f(s.xy * t.z, up));
    return vec4f(n, dot(n, vec3f(s.xy * (s.z - t.x), t.y)));
}

// Where a ray from inside leaves the stone: distance and facet.
fn leave(o: vec3f, d: vec3f) -> vec2f {
    var best = vec2f(1e4, 0.0);
    for (var k = 0; k < 65; k++) {
        let f = facet(k);
        let toward = dot(f.xyz, d);
        if toward > 1e-5 {
            let t = (f.w - dot(f.xyz, o)) / toward;
            if t < best.x {
                best = vec2f(max(t, 0.0), f32(k));
            }
        }
    }
    return best;
}

// The room around it: a tall window with bars, a strip light, small lamps and
// a dark ceiling.
fn room(d: vec3f) -> f32 {
    let w = vec2f(d.x + 0.27, d.y + 0.2);
    let bars = smoothstep(0.012, 0.03, abs(w.x)) * smoothstep(0.012, 0.03, abs(w.y + 0.03));
    let window = smoothstep(0.3, 0.26, max(abs(w.x) * 1.1, abs(w.y) * 0.8)) * bars * (1.1 - 1.2 * w.y);
    let strip = smoothstep(0.11, 0.03, abs(d.x - 0.5 - 0.35 * d.y)) * (0.6 - 0.6 * d.y);
    let lamp = smoothstep(0.12, 0.05, distance(d.xy, vec2f(0.12, 0.62))) + smoothstep(0.09, 0.03, distance(d.xy, vec2f(-0.62, 0.5)));
    let sky = 0.02 + 0.2 * smoothstep(0.5, -0.9, d.y + 0.35 * d.x);
    return sky + 3.0 * window + 1.6 * strip + 2.2 * lamp;
}

fn emerald(p: vec2f) -> Ink {
    // The top facet is the lowest plane here; the next lowest gives the edge.
    var z = vec2f(1e4);
    var top = 0;
    for (var k = 0; k < 25; k++) {
        let f = facet(k);
        let h = (f.w - dot(f.xy, p)) / f.z;
        if h < z.x {
            z = vec2f(h, z.x);
            top = k;
        } else if h < z.y {
            z.y = h;
        }
    }
    let n = facet(top).xyz;
    // Looking a little from one side makes the pattern less regular.
    let view = normalize(vec3f(0.10, -0.13, -1.0));
    var o = vec3f(p, z.x);
    var d = refract(view, n, 1.0 / INDEX);
    var light = 0.0;
    var way = 0.0;
    var left = 1.0;
    for (var bounce = 0; bounce < 7; bounce++) {
        let hit = leave(o, d);
        way += hit.x;
        o += d * hit.x;
        let f = facet(i32(hit.y)).xyz;
        let out = refract(d, -f, INDEX);
        if dot(out, out) > 0.0 {
            let c = dot(d, f);
            let mirror = 0.05 + 0.95 * pow(1.0 - c, 5.0);
            // Light from below only comes from the dark setting.
            let seen = select(0.02, room(out), out.z > 0.0);
            light += left * (1.0 - mirror) * seen * exp(-way * 0.004);
            left *= mirror;
        }
        d = reflect(d, f);
        if left < 0.02 {
            break;
        }
    }
    light += left * 0.1;
    // Longer ways through the stone are darker and purer green.
    let depth = clamp(way / 230.0, 0.0, 1.0);
    let tint = mix(vec3f(0.06, 0.82, 0.32), vec3f(0.0, 0.30, 0.10), depth);
    let tone = light / (0.9 + light);
    var color = tint * pow(tone, 1.25) * 1.5;
    color += vec3f(0.55, 1.0, 0.74) * pow(tone, 5.0) * 1.5;
    color += vec3f(0.0, 0.016, 0.009);
    // The "garden" of fine inclusions that natural emeralds have.
    let veil = pow(ridged(p * vec2f(0.05, 0.09) + 3.0, 5), 7.0);
    color += vec3f(0.06, 0.4, 0.24) * veil * 0.35;
    // Window light on the polished surface.
    let shine = reflect(view, n);
    color += vec3f(0.8, 1.0, 0.92) * room(shine) * 0.03 * (1.0 + 3.0 * step(1.0, f32(top)));

    var gem = ink(color);
    gem.rough = 0.08;
    gem.height = 0.55 + 0.4 * z.x / TABLE;
    gem.glow = tint * tone * 0.3 + vec3f(0.2, 0.9, 0.5) * pow(tone, 4.0) * 0.18;
    // Polished edges between facets.
    let edge = (z.y - z.x) * 0.75;
    let glint = 0.12 + 0.88 * smoothstep(0.35, 0.8, noise(p * 0.09 + 4.0));
    gem = over(gem, ink(vec3f(0.45, 0.95, 0.68)), fill(edge - 0.07) * glint);
    // Two sharp sparkles where the window catches a corner.
    for (var i = 0; i < 2; i++) {
        let w = abs(p - array(vec2f(-27.4, -19.4), vec2f(34.5, 14.5))[i]);
        let size = 5.0 - 1.6 * f32(i);
        let ray = exp(-min(w.x, w.y) / 0.13) * exp(-max(w.x, w.y) / (0.3 * size)) + exp(-length(w) / 0.6);
        gem.color += vec3f(0.85, 1.0, 0.92) * ray;
        gem.glow += vec3f(0.6, 1.0, 0.8) * ray * 0.5;
    }
    return gem;
}

fn paint(p: vec2f) -> Ink {
    let g = p - GEM;
    let away = outline(g);
    if away < -0.3 {
        return emerald(g);
    }

    // Agate: bands that follow the hollow the gem lies in.
    let warp = vec2f(fbm(p * 0.035 + 2.0, 4), fbm(p * 0.035 + 11.0, 4)) - 0.5;
    let round = length(max(abs(g) - SIZE + 16.0, vec2f(0.0))) - 16.0;
    let far = round + 17.0 * warp.x + 9.0 * warp.y + 1.2 * (fbm(p * 0.3, 3) - 0.5);
    let band = far * 0.42;
    let k = floor(band);
    let v = fract(band);
    let shade = hash1(k + 3.0);
    var color = mix(hex(0x07080B), hex(0x33363E), shade * shade);
    color = mix(color, hex(0x59606B), 0.5 * step(0.84, hash1(k + 40.0)));
    color *= 0.72 + 0.35 * v + 0.35 * (fbm(vec2f(band * 6.0, atan2(g.y, g.x) * 5.0), 4) - 0.5);
    var out = ink(color);
    out.height = 0.32 + 0.1 * shade;
    out.rough = 0.22;
    // Some borders are veins of gold.
    let vein = min(v, 1.0 - v) / 0.42;
    let which = hash1(round_to(band) + 17.0);
    let width = (0.14 + 0.34 * step(0.8, which)) * smoothstep(0.2, 0.6, noise(p * 0.07 + which * 30.0));
    out = over(out, foil(hex(0xE2C27A)), fill(vein - width) * step(0.42, which));

    // Light thrown through the gem onto the stone, in shards.
    let a = atan2(g.y / SIZE.y, g.x / SIZE.x);
    let shard = pow(abs(sin(a * 9.0 + 2.0 * noise(vec2f(a * 3.0, 1.0)))), 6.0);
    let fall = exp(-max(away, 0.0) / 5.0);
    let thrown = fall * (0.35 + 0.9 * shard) * (0.45 + 0.55 * smoothstep(-1.0, 1.0, dot(normalize(g), vec2f(0.6, 0.8))));
    out.color += hex(0x1FE08A) * thrown * 0.12;
    out.glow += hex(0x22E890) * thrown * 0.13;

    // The setting: a bevelled frame of gold.
    let frame = away - 1.5;
    out.color *= mix(0.25, 1.0, smoothstep(0.0, 4.0, frame - 1.2));
    var gold = foil(hex(0xEBCB86));
    gold.height = 0.95 - 0.35 * abs(frame) / 1.4;
    out = over(out, gold, fill(abs(frame) - 1.4));
    out = over(out, ink(hex(0x05070A)), line(away - 0.05, 0.35));

    // Quieter around the name and the controls.
    let calm = smoothstep(16.0, 21.0, p.y);
    out.color *= mix(1.0, 0.42, calm);
    out.glow *= mix(1.0, 0.35, calm);

    let knobs = array(vec4f(-35.0, 35.5, 8.5, 6.2), vec4f(35.0, 35.5, 8.5, 6.8));
    for (var i = 0; i < 2; i++) {
        let w = p - knobs[i].xy;
        let r = length(w);
        let plate = min(r - knobs[i].z - 2.6, box(w - vec2f(0.0, knobs[i].z + 4.8), vec2f(knobs[i].w, 2.4), 0.6));
        var well = ink(hex(0x06090D));
        well.height = 0.25;
        out = over(out, well, fill(plate));
        out = over(out, foil(hex(0xEBCB86)), line(plate, 0.45));
        let t = atan2(w.x, -w.y) / (PI / 6.0);
        let off = abs(t - round_to(t)) * (PI / 6.0) * r;
        out = over(out, foil(hex(0xEBCB86)), fill(max(off - 0.2, abs(r - knobs[i].z - 1.35) - 0.6)) * step(abs(round_to(t)), 5.1));
    }
    return out;
}

fn round_to(x: f32) -> f32 {
    return floor(x + 0.5);
}
