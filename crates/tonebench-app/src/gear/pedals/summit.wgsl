// One alpine peak, cut like a crystal, in the first light above the clouds.
// Contour lines of its map run on through the clouds below.

const TIP: vec2f = vec2f(7.0, -44.5);
const FOOT: f32 = 12.0;

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.2;
    out.height = 0.85;
    return out;
}

// A polyline through random points, one for every `step` of `t`.
fn jag(t: f32, seed: f32) -> f32 {
    let i = floor(t);
    return mix(hash21(vec2f(i, seed)), hash21(vec2f(i + 1.0, seed)), t - i) - 0.5;
}

fn crag(t: f32, seed: f32) -> f32 {
    return jag(t, seed) + 0.45 * jag(t * 2.7, seed + 1.0) + 0.2 * jag(t * 7.3, seed + 2.0);
}

// The skyline to the left and to the right of the tip.
fn skyline(x: f32) -> f32 {
    let w = x - TIP.x;
    let a = abs(w);
    let steep = select(1.02, 1.12, w > 0.0);
    // Steep at the tip, easing out towards the shoulders.
    let fall = steep * 27.0 * (1.0 - exp(-a / 13.0)) + 0.36 * a;
    return TIP.y + fall + crag(a * 0.16, select(4.0, 11.0, w > 0.0)) * min(a * 0.45, 8.0);
}

// The ridge that comes down towards the viewer and parts light from shade.
fn ridge(y: f32) -> f32 {
    let t = y - TIP.y;
    return TIP.x - 0.16 * t + crag(t * 0.10, 21.0) * min(t * 0.5, 13.0);
}

// Nearest of scattered points: its cell, and the distance to the border.
struct Facet {
    id: vec2f,
    edge: f32,
}

fn facet(p: vec2f) -> Facet {
    let i = floor(p);
    var near = vec2f(9.0);
    var id = vec2f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2f(f32(x), f32(y));
            let d = distance(p, c + hash22(c + 40.0));
            if d < near.x {
                near = vec2f(d, near.x);
                id = c;
            } else if d < near.y {
                near.y = d;
            }
        }
    }
    return Facet(id, near.y - near.x);
}

fn paint(p: vec2f) -> Ink {
    // A pale sky that warms towards the horizon.
    let low = smoothstep(-62.0, 8.0, p.y);
    var out = ink(mix(mix(hex(0x5F8FC4), hex(0xBCD3E8), smoothstep(0.0, 0.6, low)), hex(0xFFE0CC), smoothstep(0.45, 1.0, low)));
    let ray = distance(p, TIP);
    out.color += hex(0xFFE3BE) * 0.35 * exp(-ray / 9.0);
    out.glow = hex(0xFFDDB0) * 0.4 * exp(-ray / 6.0);
    // Rays of the first light, in foil.
    let around = atan2(p.x - TIP.x, TIP.y - p.y) / (TAU / 24.0);
    let which = round(around);
    let length_of = mix(6.5, 13.0, step(abs(which / 2.0 - round(which / 2.0)), 0.1));
    let spoke = abs(around - which) * (TAU / 24.0) * ray;
    let rays = fill(max(spoke - 0.32 * (1.0 - ray / length_of), max(4.2 - ray, ray - length_of)));
    out = over(out, foil(hex(0xFFEBC8)), rays);
    out.height = 0.35;
    // High, thin cloud.
    let wisp = fbm(vec2f(p.x * 0.03 + p.y * 0.02, p.y * 0.16), 5);
    out.color = mix(out.color, hex(0xFFF3EA), 0.5 * smoothstep(0.52, 0.8, wisp));

    // The mountain.
    let crest = skyline(p.x);
    let slope = (skyline(p.x + 0.1) - skyline(p.x - 0.1)) / 0.2;
    let below = p.y - crest;
    let d = below / sqrt(1.0 + min(slope * slope, 9.0));
    let t = p.y - TIP.y;
    let away = p.x - ridge(p.y);
    let sunny = fill(-away);
    // Facets are stretched along the way the snow falls: down and outwards.
    let turn = select(-0.62, 0.55, away > 0.0);
    let q = rot(turn) * p;
    let big = facet(vec2f(q.x * 0.17, q.y * 0.062) + 3.0);
    let small = facet(vec2f(q.x * 0.42, q.y * 0.15) + 9.0);
    let tilt = 0.65 * hash21(big.id) + 0.35 * hash21(small.id + 5.0);
    let warm = mix(hex(0xF3B7A2), hex(0xFFF1DD), smoothstep(0.15, 0.75, tilt));
    let cool = mix(hex(0x24457C), hex(0x9DBDE2), smoothstep(0.15, 0.85, tilt));
    var snow = ink(mix(cool, warm, sunny));
    // Bare rock where it is too steep for snow.
    // It shows in ribs that follow the fall line, broken by ledges.
    let rib = ridged(vec2f(q.x * 0.30 + 0.5 * tilt, q.y * 0.035 + 2.0), 4);
    let ledge = noise(vec2f(q.x * 0.5, q.y * 0.55 + 4.0 * tilt));
    let bare = smoothstep(0.53, 0.60, rib + 0.22 * (ledge - 0.5)) * smoothstep(3.0, 12.0, t);
    let rock = mix(hex(0x17294F), hex(0x7C5A66), sunny) * (0.55 + 0.6 * tilt + 0.3 * ledge);
    snow.color = mix(snow.color, rock, bare * 0.85);
    snow.height = mix(0.5, 0.75, tilt) + 0.15 * sunny;
    snow.color *= mix(0.86, 1.0, smoothstep(0.0, 0.06, small.edge));
    snow.color = mix(snow.color, mix(hex(0x5F86BC), hex(0xFFFFFF), sunny), 0.6 * line(big.edge * 5.0, 0.28));
    snow.glow = hex(0xFFC9A0) * sunny * exp(-t / 16.0) * 0.14;
    // The foot sinks into the haze.
    let haze = smoothstep(-16.0, FOOT + 4.0, p.y);
    snow.color = mix(snow.color, hex(0xE4E6EE), haze * 0.75);
    out = over(out, snow, fill(-d));
    out = over(out, foil(hex(0xFFF4E4)), line(d, 0.4) * (1.0 - haze));
    out = over(out, foil(hex(0xFFEBD2)), line(away * 0.8, 0.34) * fill(-d) * (1.0 - haze));

    // The sea of clouds, in banks.
    for (var i = 0; i < 5; i++) {
        let n = f32(i);
        let y0 = FOOT - 9.0 + 7.0 * n;
        let puff = vec2f(p.x * mix(0.05, 0.028, n / 4.0) + 5.1 * n, n);
        let bank = y0 - 7.0 * (fbm(puff, 5) - 0.45) - 3.0 * abs(sin(p.x * 0.07 + 2.3 * n));
        let into = p.y - bank;
        var cloud = ink(mix(hex(0xFFF0E4), hex(0xC4D3E6), smoothstep(0.0, 11.0, into + 4.0 * (fbm(p * 0.09 + n, 4) - 0.5))));
        cloud.height = 0.4 + 0.07 * n;
        out = over(out, cloud, smoothstep(-0.4, 1.6, into));
    }
    // Below them, still air for the lettering.
    let calm = smoothstep(20.0, 36.0, p.y);
    out.color = mix(out.color, hex(0xDCE6F0), calm * 0.85);

    // Contour lines, engraved.
    let field = length((p - vec2f(4.0, 6.0)) * vec2f(0.8, 1.0)) + 9.0 * (fbm(p * 0.035 + 2.0, 3) - 0.5);
    let level = field / 4.2;
    let index = round(level);
    let grade = 4.2 * abs(level - index);
    let strong = step(abs(index / 4.0 - round(index / 4.0)), 0.01);
    // They leave room for the title.
    let name = box(p - vec2f(-13.0, 46.5), vec2f(28.0, 4.6), 2.0);
    let engraved = line(grade, mix(0.26, 0.5, strong)) * smoothstep(16.0, 26.0, p.y) * smoothstep(0.5, 5.0, name);
    var cut = foil(hex(0x7E9CC4));
    cut.height = 0.1;
    out = over(out, cut, engraved * mix(0.55, 0.9, strong));

    let knobs = array(vec4f(-34.0, 7.5, 8.0, 7.0), vec4f(0.0, 14.5, 11.5, 6.4), vec4f(34.0, 7.5, 8.0, 7.6));
    for (var i = 0; i < 3; i++) {
        let k = knobs[i];
        let w = p - k.xy;
        let r = length(w);
        let plate = min(r - k.z - 2.7, box(w - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.4), 2.4));
        out.color *= mix(0.72, 1.0, smoothstep(0.0, 3.5, plate));
        var base = ink(hex(0xF1F5F9));
        base.height = 0.3;
        out = over(out, base, fill(plate));
        let navy = foil(hex(0x2C4B80));
        out = over(out, navy, line(plate, 0.45));
        let a = atan2(w.x, -w.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * r;
        out = over(out, navy, fill(max(off - 0.2, abs(r - k.z - 1.4) - 0.6)) * step(abs(round(a)), 5.1));
    }
    return out;
}
