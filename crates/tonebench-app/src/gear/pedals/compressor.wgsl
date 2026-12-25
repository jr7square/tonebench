// A black hole seen from just above the disk of gas around it. Light is followed
// along its bent path, so the far side of the disk appears above and below.

const HOLE: vec2f = vec2f(20.0, -22.5);
// Millimetres per radius of the event horizon.
const SCALE: f32 = 5.0;
const DISK: vec2f = vec2f(2.7, 8.8);

// Colour of the gas where a ray meets it, and how much it hides.
fn gas(hit: vec3f, axis: vec3f) -> vec4f {
    let r = length(hit);
    if r < DISK.x || r > DISK.y {
        return vec4f(0.0);
    }
    let u = normalize(cross(axis, vec3f(0.0, 0.0, 1.0)));
    let w = cross(axis, u);
    let around = vec2f(dot(hit, u), dot(hit, w)) / r;
    // Streaks wound up by the faster inner orbits.
    let turned = rot(9.0 / sqrt(r)) * around;
    let streaks = fbm(vec2f(r * 5.5, 0.0) + turned * 1.6, 5);
    let fine = noise(vec2f(r * 17.0, 4.0) + turned * 1.2);
    let t = (r - DISK.x) / (DISK.y - DISK.x);
    let density = smoothstep(0.0, 0.04, t) * smoothstep(1.0, 0.45, t)
        * smoothstep(0.16 + 0.32 * t, 0.62, streaks * 0.8 + fine * 0.2);
    // The side that comes towards us is brighter.
    let toward = dot(cross(axis, hit / r), vec3f(0.0, 0.0, 1.0)) * 0.62 / sqrt(r - 1.0);
    let boost = pow(1.0 / (1.0 - toward), 3.5);
    let heat = pow(1.0 - t, 1.7) * boost;
    var color = mix(hex(0x5A1550), hex(0xE0503C), smoothstep(0.02, 0.40, heat));
    color = mix(color, hex(0xFFB877), smoothstep(0.30, 0.85, heat));
    color = mix(color, hex(0xFFF6EA), smoothstep(0.75, 1.6, heat));
    return vec4f(color * (0.45 + 0.75 * min(heat, 1.3)), clamp(density, 0.0, 1.0));
}

// The point of an even grid that has been pulled to here.
fn pull(p: vec2f) -> vec2f {
    let v = p - HOLE;
    let r = length(v);
    return rot(0.9 * exp(-r / 17.0)) * v * (1.0 + 2.1 * exp(-r / 21.0));
}

fn paint(p: vec2f) -> Ink {
    let v = p - HOLE;
    let r = length(v);
    let haze = fbm(p * 0.03 + 4.0, 5);
    var out = ink(mix(hex(0x07060C), hex(0x21143A), haze * haze * 1.3 * smoothstep(100.0, 20.0, r)));
    out.rough = 0.2;

    // Stars.
    let c = floor(p / 6.0);
    let h = hash22(c + 9.0);
    let star = distance(p / 6.0, c + 0.1 + 0.8 * h) * 6.0;
    out.color += vec3f(0.75, 0.72, 0.85) * fill(star - 0.08 - 0.16 * h.x * h.x) * step(0.45, h.y);

    // Space itself, drawn as a grid.
    let q = pull(p) / 6.5;
    let e = 0.05;
    let qx = (pull(p + vec2f(e, 0.0)) / 6.5 - q) / e;
    let qy = (pull(p + vec2f(0.0, e)) / 6.5 - q) / e;
    let off = abs(q - round(q)) / vec2f(length(vec2f(qx.x, qy.x)), length(vec2f(qx.y, qy.y)));
    let near = exp(-r / 26.0);
    var wire = ink(mix(hex(0x8E86A8), hex(0xFFC6A0), smoothstep(0.1, 0.5, near)));
    wire.foil = 1.0;
    wire.rough = 0.25;
    wire.height = 0.8;
    wire.glow = hex(0xFF9A78) * near * 0.35;
    out = over(out, wire, fill(min(off.x, off.y) - 0.12) * smoothstep(15.0, 21.0, r) * (0.30 + 0.70 * smoothstep(95.0, 35.0, r)));

    // The orbit of the knobs.
    var orbit = ink(hex(0xE8DDE8));
    orbit.foil = 1.0;
    orbit.rough = 0.2;
    orbit.height = 0.9;
    out.color *= mix(0.25, 1.0, smoothstep(0.4, 1.6, abs(r - 56.0)));
    out = over(out, orbit, line(r - 56.0, 0.5));

    // Follow the light.
    let tilt = 0.17;
    let axis = vec3f(0.0, -cos(tilt), sin(tilt));
    var at = vec3f(rot(0.32) * v / SCALE, 14.0);
    let start = length(at.xy);
    if start < 10.5 {
        var dir = vec3f(0.0, 0.0, -1.0);
        let spin = start * start;
        var light = vec3f(0.0);
        var clear = 1.0;
        var side = dot(at, axis);
        var fell = false;
        for (var i = 0; i < 90; i++) {
            let d = length(at);
            if d < 1.0 {
                fell = true;
                break;
            }
            let step = clamp(0.13 * d, 0.05, 1.2);
            dir += -1.5 * spin * at / pow(d, 5.0) * step;
            let next = at + dir * step;
            let now = dot(next, axis);
            if now * side < 0.0 {
                let found = gas(mix(at, next, side / (side - now)), axis);
                light += clear * found.a * found.rgb;
                clear *= 1.0 - 0.92 * found.a;
            }
            side = now;
            at = next;
            if at.z < -14.0 || clear < 0.02 {
                break;
            }
        }
        if fell {
            var dark = ink(vec3f(0.0));
            dark.height = 0.0;
            dark.rough = 0.12;
            out = over(out, dark, 1.0);
        }
        let shown = 1.0 - clear;
        var fire = ink(light / max(shown, 0.02));
        fire.glow = min(fire.color * 0.62, vec3f(0.75));
        fire.height = 0.55 + 0.4 * shown;
        fire.foil = 0.35;
        fire.rough = 0.3;
        out = over(out, fire, shown);
        // The last orbit light can take.
        let ring = abs(start - 2.63);
        out.color += hex(0xFFE2C8) * fill(ring * SCALE - 0.16);
        out.glow += hex(0xFFD0A8) * 0.6 * fill(ring * SCALE - 0.16);
        out.glow += hex(0xFF7A50) * 0.12 * exp(-max(start - 2.6, 0.0) * 0.6) * step(2.6, start) * smoothstep(11.0, 7.0, start);
    }

    // Scale marks, and quiet places under the lettering.
    let knobs = array(vec3f(-30.8, -45.7, 8.8), vec3f(-35.9, -18.6, 7.5), vec3f(-28.0, 7.3, 7.5),
        vec3f(-8.8, 26.5, 7.5), vec3f(17.1, 34.4, 7.5), vec3f(43.7, 29.3, 7.5));
    for (var i = 0; i < 6; i++) {
        let k = knobs[i];
        let w = p - k.xy;
        let d = length(w);
        let wide = select(10.0, 13.5, i == 0);
        let plate = min(d - k.z - 2.7, box(w - vec2f(0.0, k.z + 4.8), vec2f(wide, 2.3), 2.3));
        var well = ink(hex(0x08070D));
        well.height = 0.3;
        out = over(out, well, fill(plate));
        out = over(out, orbit, line(plate, 0.32));
        let a = atan2(w.x, -w.y) / (PI / 6.0);
        let mark = round(a);
        let away = abs(a - mark) * (PI / 6.0) * d;
        out = over(out, orbit, fill(max(away - 0.16, abs(d - k.z - 1.4) - 0.6)) * step(abs(mark), 5.1));
    }
    let name = box(p - vec2f(14.0, 54.0), vec2f(36.0, 3.0), 3.0);
    var calm = ink(hex(0x08070D));
    out = over(out, calm, smoothstep(4.0, 0.5, name));
    return out;
}
