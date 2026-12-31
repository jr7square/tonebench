// A stompbox with a strip of dark glass, on which light draws what this kind of
// pedal does to a note. MOTIF says which kind.

const MIDDLE: f32 = 43.5;

// Height of the drawn note, in mm above the middle. `x` goes from -1 to 1.
fn wave(at: f32) -> f32 {
    let x = at / (HALF.x - 6.0);
    let s = sin(at * 0.36);
    switch MOTIF {
        // Rounded off.
        case 0: { return 8.6 * tanh(1.9 * s) / tanh(1.9); }
        // Cut off flat.
        case 1: { return 8.6 * clamp(4.5 * s, -1.0, 1.0); }
        // Nearly square, with a fur of its own.
        case 2: { return 7.4 * clamp(3.0 * s, -1.0, 1.0) + 3.4 * (noise(vec2f(at * 2.6, 3.0)) - 0.5); }
        // Peaks that are held back as the note goes on.
        case 3: { return mix(11.5, 5.4, smoothstep(-0.72, -0.1, x)) * sin(at * 0.62); }
        // Louder and louder.
        case 6: { return mix(1.2, 11.5, smoothstep(-1.0, 0.9, x)) * sin(at * 0.5); }
        default: { return 0.0; }
    }
}

// How far a point is from the curve.
fn off_wave(q: vec2f) -> f32 {
    let slope = (wave(q.x + 0.05) - wave(q.x - 0.05)) / 0.1;
    return abs(-q.y - wave(q.x)) / sqrt(1.0 + slope * slope);
}

// The peak of a filter whose pedal is at `place`.
fn off_peak(q: vec2f, place: f32) -> f32 {
    let d = (q.x - place) / 6.0;
    let y = 17.0 / (1.0 + d * d) - 8.6;
    let slope = -17.0 * 2.0 * d / 6.0 / pow(1.0 + d * d, 2.0);
    return abs(-q.y - y) / sqrt(1.0 + slope * slope);
}

// A line of light with a soft halo.
fn beam(d: f32, width: f32) -> f32 {
    return fill(d - width) + 0.32 * exp(-max(d - width, 0.0) * 1.1);
}

fn drawing(q: vec2f, half: vec2f) -> f32 {
    switch MOTIF {
        case 3: {
            // The threshold.
            let dash = step(0.45, fract(q.x / 4.0));
            let limit = fill(abs(abs(q.y) - 6.9) - 0.16) * dash * 0.55;
            return beam(off_wave(q), 0.42) + limit;
        }
        case 4: {
            // Sliders, set to a curve.
            let pitch = 2.0 * half.x / 13.0;
            let i = clamp(round(q.x / pitch), -6.0, 6.0);
            let x = q.x - i * pitch;
            let y = 6.6 * cos(i * 0.95 + 0.5) * (0.55 + 0.45 * abs(i) / 6.0);
            let slot = fill(box(vec2f(x, q.y), vec2f(0.3, 10.6), 0.3)) * 0.22;
            let cap = box(vec2f(x, -q.y - y), vec2f(2.5, 1.15), 0.6);
            let level = 0.5 * y;
            let bar = fill(box(vec2f(x, -q.y - level), vec2f(0.42, abs(level)), 0.3)) * 0.8;
            return max(slot, bar) + beam(max(cap, 0.0), 0.0);
        }
        case 5: {
            // One peak, and where it came from.
            var light = beam(off_peak(q, 27.0), 0.45);
            light += 0.42 * beam(off_peak(q, 9.0), 0.25);
            light += 0.25 * beam(off_peak(q, -9.0), 0.22);
            light += 0.15 * beam(off_peak(q, -27.0), 0.2);
            return light;
        }
        default: { return beam(off_wave(q), 0.45); }
    }
}

fn light_color() -> vec3f {
    switch MOTIF {
        case 0: { return hex(0xFFB545); }
        case 1: { return hex(0xFF7A3A); }
        case 2: { return hex(0xFFD98A); }
        case 3: { return hex(0x5CC8FF); }
        case 4: { return hex(0x58E6C8); }
        case 5: { return hex(0x9FE87A); }
        default: { return hex(0xF3F6FF); }
    }
}

fn paint(p: vec2f) -> Ink {
    var out = ink(vec3f(0.0));
    out.cover = 0.0;
    out.height = 0.4;
    // Where the lettering goes, a pressed plate.
    let plate = box(p - vec2f(0.0, 17.5), vec2f(HALF.x - 6.0, 7.5), 2.0);
    var edge = ink(hex(0x0A0A0B));
    edge.cover = 0.55;
    edge.height = 0.25;
    out = over(out, edge, line(plate, 0.9));

    let q = p - vec2f(0.0, MIDDLE);
    let half = vec2f(HALF.x - 6.0, 14.0);
    let strip = box(q, half, 3.0);
    // A frame of dull metal.
    var frame = ink(hex(0x55585E));
    frame.foil = 1.0;
    frame.rough = 0.45;
    frame.height = 0.85;
    out = over(out, frame, fill(strip - 0.9));
    var glass = ink(hex(0x07090D) * (1.0 + 1.6 * smoothstep(14.0, -14.0, q.y)));
    glass.rough = 0.12;
    glass.height = 0.3;
    // A faint grid, as on a scope.
    let cell = abs(fract(q / 7.0 + 0.5) - 0.5) * 7.0;
    let grid = max(fill(cell.x - 0.09), fill(cell.y - 0.09));
    let color = light_color();
    glass.glow = color * 0.045 * grid;
    // Keeps clear of the ends and of the switch.
    let room = smoothstep(half.x - 1.0, half.x - 9.0, abs(q.x));
    let clear = smoothstep(10.5, 14.5, length(p - vec2f(0.0, 44.0)));
    let light = drawing(q, half) * clear * select(room, 1.0, MOTIF == 4);
    glass.glow += color * 0.95 * light;
    return over(out, glass, fill(strip));
}
