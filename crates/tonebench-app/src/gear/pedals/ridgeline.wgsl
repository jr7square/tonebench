// The same ridge again and again, each time further away and fainter, as an echo
// comes back. Early sun over a sea of mist.

const SUN: vec2f = vec2f(0.0, -33.5);

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.25;
    out.height = 0.8;
    return out;
}

// One skyline, from its large shapes down to its rocks.
fn crest(x: f32, detail: i32) -> f32 {
    let large = 7.5 * sin(x * 0.075 + 0.6) + 3.4 * sin(x * 0.19 + 2.2);
    let sharp = ridged(vec2f(x * 0.040 + 3.7, 1.3), detail) - 0.5;
    return large * 0.75 - 15.0 * sharp;
}

// How far `p` is inside a row of firs that stand on `ground`.
fn firs(p: vec2f, ground: f32, step_of: f32, tall: f32, seed: f32) -> f32 {
    var inside = 0.0;
    let i = floor(p.x / step_of);
    for (var k = -1; k <= 1; k++) {
        let id = i + f32(k);
        let r = hash22(vec2f(id, seed));
        let x = (id + 0.2 + 0.6 * r.x) * step_of;
        let height = tall * mix(0.55, 1.15, r.y);
        let t = (p.y - (ground - height)) / height;
        // Branches droop and stick out in tiers.
        let w = abs(p.x - x);
        let tier = fract(t * 8.0 + 0.9 * w / height * 8.0 * 0.35);
        let half = height * 0.19 * t * (0.55 + 0.45 * tier) + 0.08;
        inside = max(inside, fill(w - half) * step(0.0, t) * step(t, 1.3));
    }
    return inside;
}

fn paint(p: vec2f) -> Ink {
    // Sky: cool above, apricot where the sun comes up.
    let low = smoothstep(-62.0, -2.0, p.y);
    let ray = distance(p, SUN);
    var out = ink(mix(hex(0x3E8C94), hex(0xBFE0D2), smoothstep(0.0, 0.62, low)));
    out.color = mix(out.color, hex(0xFFE0AE), smoothstep(0.35, 1.0, low));
    out.color = mix(out.color, hex(0xFFE9BE), 0.75 * exp(-ray / 24.0));
    out.height = 0.3;
    // Rings of light around the sun, further and further apart.
    let ring = sqrt(max(ray - 15.0, 0.0)) * 1.15;
    let nth = round(ring);
    let halo = abs(ring - nth) / 1.15 * 2.0 * sqrt(max(ray - 15.0, 0.01));
    if nth > 0.5 {
        out = over(out, foil(hex(0xFFF0CC)), fill(halo - 0.17) * 0.75 * exp(-nth * 0.33));
    }
    var sun = ink(mix(hex(0xFFF9E6), hex(0xFFD58A), smoothstep(4.0, 15.0, ray)));
    sun.glow = hex(0xFFD48C) * 0.25;
    sun.height = 0.4;
    out = over(out, sun, fill(ray - 15.0));
    // Streaks of cloud, lit from below.
    let wisp = fbm(vec2f(p.x * 0.035 + 7.0, p.y * 0.24 + 0.02 * p.x), 5);
    let streak = smoothstep(0.55, 0.78, wisp) * smoothstep(15.5, 20.0, ray);
    out.color = mix(out.color, mix(hex(0xFFF6E2), hex(0xF4B98A), smoothstep(0.62, 0.8, wisp)), 0.7 * streak);

    // Seven ridges, each the echo of the one in front.
    for (var i = 0; i < 7; i++) {
        let n = f32(i);
        let near = n / 6.0;
        let size = mix(0.42, 1.12, near);
        let base = -15.0 + 4.6 * n + 0.75 * n * n * near;
        // Every second one is seen from the other side.
        let x = (p.x * select(1.0, -1.0, i % 2 == 1) + 9.0 * n) / size;
        let y = base + crest(x, 3 + i / 2) * size * 0.8;
        let into = p.y - y;
        if into < -14.0 {
            continue;
        }
        let slope = (crest(x + 0.4, 3) - crest(x - 0.4, 3)) / 0.8 * select(1.0, -1.0, i % 2 == 1);
        var far = mix(hex(0x9CCBC4), hex(0x0B2F36), pow(near, 0.55));
        // Spurs run down from the crest and catch the light on one side.
        let q = vec2f(p.x / size + 0.5 * slope * into / size, into / size);
        let spur = ridged(vec2f(q.x * 0.10 + n * 3.1, q.y * 0.028 + n), 3);
        let next = ridged(vec2f((q.x + 1.2) * 0.10 + n * 3.1, q.y * 0.028 + n), 3);
        let light = clamp(0.5 + 3.2 * (spur - next) * sign(p.x + 0.001), 0.0, 1.0);
        far *= mix(1.0, 0.72 + 0.6 * light, 0.38);
        let sunny = (0.35 + 0.65 * light) * exp(-max(into, 0.0) / (1.6 + 1.4 * near)) * (1.0 - 0.75 * smoothstep(0.3, 0.6, near));
        far = mix(far, hex(0xF6CB95), sunny * mix(0.55, 0.42, near));
        // Mist lies in the valley behind the next one.
        let mist = smoothstep(1.0, 10.0 + 3.0 * near, into + 5.0 * (fbm(vec2f(p.x * 0.05 + n * 5.0, p.y * 0.12), 4) - 0.5) * (0.4 + near));
        far = mix(far, mix(hex(0xFFF0D2), hex(0x5FA39F), near), mist * mix(0.95, 0.5, near));
        var rock = ink(far);
        rock.height = 0.3 + 0.08 * n;
        rock.rough = 0.6;
        let d = into / sqrt(1.0 + min(slope * slope, 4.0));
        var there = fill(-d);
        if i >= 3 {
            let tall = mix(1.6, 6.5, (n - 3.0) / 3.0);
            there = max(there, firs(p, y + 0.6, tall * 0.34, tall, n));
        }
        out = over(out, rock, there);
        // The edge glints.
        let rim = foil(hex(0xFFE7BB));
        out = over(out, rim, line(d - 0.12, 0.22) * mix(0.35, 0.8, near) * step(f32(i), 2.5));
    }

    // Dark forest in front, for the lettering.
    let ground = 23.0 + 2.0 * sin(p.x * 0.09 + 1.0);
    var wood = ink(mix(hex(0x0A2A30), hex(0x041317), smoothstep(16.0, 40.0, p.y)));
    wood.height = 0.75;
    wood.rough = 0.7;
    out = over(out, wood, max(firs(p, ground + 1.0, 3.6, 11.0, 31.0), fill(ground - p.y)));
    // Faint trunks and tips of the trees below.
    let tips = firs(p, 40.0, 4.4, 15.0, 77.0) * smoothstep(23.0, 33.0, p.y);
    out.color = mix(out.color, hex(0x0F3A40), 0.55 * tips * (1.0 - smoothstep(37.0, 41.0, p.y)));
    // Plates, so that knobs and labels sit quietly.
    let plates = array(vec4f(0.0, -33.5, 11.0, 14.0), vec4f(-21.0, -1.5, 7.5, 11.0), vec4f(21.0, -1.5, 7.5, 7.0));
    for (var i = 0; i < 3; i++) {
        let k = plates[i];
        let w = p - k.xy;
        let r = length(w);
        let label = box(w - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.3), 2.3);
        let plate = min(r - k.z - 2.4, label);
        out.color *= mix(0.6, 1.0, smoothstep(0.0, 3.0, plate));
        var pale = ink(hex(0xF6EBD2));
        pale.height = 0.7;
        out = over(out, pale, fill(plate));
        out = over(out, foil(hex(0xC58B4C)), line(plate, 0.42));
        let a = atan2(w.x, -w.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * r;
        var mark = ink(hex(0x174148));
        out = over(out, mark, fill(max(off - 0.18, abs(r - k.z - 1.3) - 0.55)) * step(abs(round(a)), 5.1));
    }
    return out;
}
