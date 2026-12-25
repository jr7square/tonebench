// Black and cream checks swell into a ball and ripple away from it, held by a
// stepped deco frame. Red is the only colour.

const BALL: vec2f = vec2f(0.0, -9.0);
const RADIUS: f32 = 30.0;
const CELL: f32 = 5.0;

fn cream() -> vec3f { return hex(0xF6E8CB); }
fn black() -> vec3f { return hex(0x0A090A); }
fn red() -> vec3f { return hex(0xE8240F); }

fn paint(p: vec2f) -> Ink {
    let v = p - BALL;
    let r = length(v);
    let t = r / RADIUS;
    // How far from the middle a point of the flat pattern has been pushed.
    var flat = r + 1.8 * sin((r - RADIUS) * 0.42) * exp(-(r - RADIUS) * 0.03);
    if t < 1.0 {
        flat = asin(t) / (0.5 * PI) * RADIUS;
    }
    let q = v / max(r, 0.001) * flat / CELL;
    // Distance to the nearest edge of a check, in checks.
    let e = abs(fract(q) - 0.5);
    let check = fract(0.5 * (floor(q.x) + floor(q.y))) < 0.25;
    var out = ink(select(cream(), black(), check));
    out.height = select(0.62, 0.38, check) ;
    out.rough = select(0.4, 0.14, check);
    if t < 1.0 {
        let n = vec3f(v / RADIUS, sqrt(1.0 - t * t));
        let light = max(dot(n, normalize(vec3f(-0.45, -0.6, 0.75))), 0.0);
        out.color *= 0.05 + 1.05 * pow(light, 1.3);
    } else {
        // Crests and troughs, and the ball's shadow.
        out.color *= 0.62 + 0.38 * cos((r - RADIUS) * 0.42);
        out.color *= mix(0.25, 1.0, smoothstep(0.0, 11.0, distance(p, BALL + vec2f(2.0, 4.0)) - RADIUS + 2.0));
    }

    var stripe = ink(red());
    stripe.height = 0.8;
    stripe.glow = hex(0xFF1A08) * 0.35;
    out = over(out, ink(black()), line(r - RADIUS, 2.0));
    out = over(out, stripe, line(r - RADIUS, 0.9));

    // Sunburst around the footswitch.
    let f = p - vec2f(0.0, 45.0);
    let fr = length(f);
    let ray = atan2(f.x, -f.y) / (PI / 12.0);
    let near = abs(ray - round(ray)) * (PI / 12.0) * fr;
    let fan = min(fr - 27.0, -f.y);
    var sun = ink(black());
    sun.height = 0.55;
    out.color *= mix(0.25, 1.0, smoothstep(0.0, 4.0, fan));
    out = over(out, sun, fill(fan));
    var beam = ink(cream());
    beam.height = 0.7;
    let split = abs(fract(ray * 0.5) - 0.5) * 2.0 * (PI / 12.0) * fr;
    out = over(out, beam, fill(0.5 * PI / 12.0 * fr - split) * fill(11.0 - fr) * fill(fan + 2.4));
    out = over(out, stripe, line(fan + 1.2, 0.9));

    // Stepped marquee for the name.
    let top = p.y + 62.5;
    let sign = min(min(top - 16.0, max(top - 19.0, abs(p.x) - 47.0)), max(top - 22.0, abs(p.x) - 39.0));
    out.color *= mix(0.25, 1.0, smoothstep(0.0, 4.0, sign));
    out = over(out, sun, fill(sign));
    out = over(out, stripe, line(sign + 1.2, 0.9));
    out = over(out, beam, line(sign + 2.6, 0.35));

    // Wells and scale marks.
    let knobs = array(vec3f(0.0, -9.0, 11.0), vec3f(-41.0, -23.5, 7.0), vec3f(41.0, -23.5, 7.0),
        vec3f(-41.0, 6.5, 7.0), vec3f(41.0, 6.5, 7.0));
    let half = array(6.5, 7.8, 7.8, 11.4, 8.6);
    for (var i = 0; i < 5; i++) {
        let k = knobs[i];
        let q = p - k.xy;
        let l = length(q);
        let well = min(l - k.z - 2.8, box(q - vec2f(0.0, k.z + 4.8), vec2f(half[i], 2.5), 0.4));
        out = over(out, sun, fill(well - 0.9));
        out = over(out, beam, line(well, 0.45));
        let turn = atan2(q.x, -q.y) / (PI / 6.0);
        let mark = round(turn);
        let off = abs(turn - mark) * (PI / 6.0) * l;
        out = over(out, beam, fill(max(off - 0.25, abs(l - k.z - 1.4) - 0.6)) * step(abs(mark), 5.1));
    }
    return out;
}
