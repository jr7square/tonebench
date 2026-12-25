// Swept fan blades, blued by heat towards the tips, turning around the big
// knob in front of the burner. The cowling's rings run on across the panel.

const HUB: vec2f = vec2f(-20.0, -11.5);
const BLADES: f32 = 18.0;
const TIP: f32 = 46.5;

// Colours steel takes on as it gets hotter.
fn tempered(t: f32) -> vec3f {
    var c = mix(hex(0xE9B98A), hex(0xD9702F), smoothstep(0.0, 0.35, t));
    c = mix(c, hex(0xA83A5E), smoothstep(0.35, 0.60, t));
    c = mix(c, hex(0x4A48B8), smoothstep(0.58, 0.78, t));
    return mix(c, hex(0x2FA0D8), smoothstep(0.78, 1.0, t));
}

fn metal(color: vec3f, height: f32, rough: f32) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.height = height;
    out.rough = rough;
    return out;
}

fn paint(p: vec2f) -> Ink {
    let v = p - HUB;
    let r = length(v);
    let a = atan2(v.y, v.x);

    // Dark titanium skin, brushed around the engine.
    let grain = fbm(vec2f(r * 2.6, a * 3.0), 4);
    var out = ink(mix(hex(0x14171E), hex(0x2B313D), smoothstep(110.0, 50.0, r)) * (0.7 + 0.6 * grain));
    out.rough = 0.32;
    out.height = 0.5;
    // Rings like the notches of a comb filter, wider and wider apart. They stop
    // short of the lettering.
    let knobs = array(vec2f(36.7, -52.5), vec2f(47.4, -30.5), vec2f(50.0, -8.5), vec2f(45.4, 13.5), vec2f(31.9, 35.5));
    let half = array(6.8, 6.8, 11.2, 8.2, 5.0);
    var names = 99.0;
    for (var i = 0; i < 5; i++) {
        names = min(names, box(p - knobs[i] - vec2f(0.0, 11.3), vec2f(half[i], 2.4), 2.4));
    }
    for (var i = 0; i < 7; i++) {
        let k = f32(i);
        let ring = r - 58.0 - 2.2 * k - 1.05 * k * k;
        out = over(out, metal(tempered(0.15 + 0.13 * k), 0.75, 0.25), line(ring, 1.1 - 0.12 * k) * fill(-names) * 0.9);
    }

    // Behind the fan: the burner, seen through a row of still vanes.
    let t = r / TIP;
    let heat = fbm(vec2f(a * 6.0, r * 0.12), 4);
    let fire = smoothstep(1.02, 0.45, t) * (0.7 + 0.6 * heat);
    var duct = ink(mix(hex(0x2A0602), mix(hex(0xF04A08), hex(0xFFC860), fire * fire), fire) * 0.3);
    duct.glow = mix(hex(0xE02A04), hex(0xFFA030), fire) * fire * 0.95;
    duct.height = 0.0;
    out = over(out, duct, fill(r - TIP - 0.6));

    if r < TIP + 1.0 {
        // Blades sweep back more towards the tips.
        let sweep = 0.95 * t * t - 0.25 * t;
        let turn = (a + sweep) * BLADES / TAU;
        let id = floor(turn);
        let s = turn - id;
        let wide = mix(0.66, 0.74, t);
        let arc = TAU * r / BLADES;
        // From the leading edge, 0, to the trailing edge, 1.
        let u = s / wide;
        let d = max((abs(s - 0.5 * wide) - 0.5 * wide) * arc * 0.8, r - TIP);
        // The blade's twist turns it towards and away from the light.
        let facing = 0.5 + 0.5 * cos(a + 0.5 * sweep + 2.2);
        let sheen = pow(facing, 2.0);
        let brushed = fbm(vec2f(r * 0.25 + id * 9.0, u * 14.0), 4);
        var blade = metal(tempered(clamp(t * 1.12 - 0.14 + 0.10 * (u - 0.5), 0.0, 1.0)), 0.0, 0.24);
        let hollow = mix(1.35, 0.10, smoothstep(0.0, 1.0, u));
        blade.color *= hollow * (0.35 + 1.25 * sheen) * (0.75 + 0.5 * brushed);
        blade.height = 0.95 - 0.75 * u;
        out = over(out, blade, fill(d));
        // Ground leading edge.
        var edge = metal(mix(hex(0xFFE2C0), hex(0xBFE6FF), t) * (0.6 + 0.6 * sheen), 1.0, 0.16);
        out = over(out, edge, fill(max(abs(s * arc * 0.8 - 0.45) - 0.35, r - TIP)));
        // Light from the burner catches the trailing edge.
        out.glow += hex(0xFF5A10) * 0.22 * smoothstep(0.65, 1.0, u) * fill(d) * smoothstep(1.0, 0.4, t);
        // Shade under the cowling and around the spinner.
        let shade = smoothstep(TIP + 0.5, TIP - 7.0, r) * 0.75 + 0.25;
        out.color *= shade * mix(0.35, 1.0, smoothstep(14.0, 20.0, r));
        out.glow *= shade;
    }
    // Spinner collar with bolts.
    out = over(out, metal(hex(0xC9CED6) * 0.8, 0.75 - 0.4 * abs(r - 16.6) / 1.6, 0.2), line(r - 16.6, 2.6));
    out = over(out, ink(hex(0x090A0E)), fill(r - 15.3));

    // The big knob's name sits on a tab of the collar.
    let tab = box(v - vec2f(0.0, 18.3), vec2f(7.0, 2.7), 2.7);
    out.color *= mix(0.4, 1.0, smoothstep(0.0, 3.0, tab));
    out.glow *= smoothstep(0.0, 3.0, tab);
    out = over(out, ink(hex(0x090A0E)), fill(tab));
    out = over(out, metal(hex(0xC9CED6) * 0.8, 0.9, 0.2), line(tab, 0.55));

    // The polished cowling, a fat rounded lip.
    let lip = (r - 51.0) / 4.4;
    // Bright sky above a dark horizon, and warm ground below.
    let side = dot(v / max(r, 0.01), vec2f(-0.42, -0.91));
    let up = side * lip;
    let sky = mix(hex(0x1A2230), hex(0xE9F1FF), smoothstep(0.02, 0.42, up));
    let ground = mix(hex(0xE0A070), hex(0x3A2018), smoothstep(-0.05, -0.75, up));
    // Where the lip runs along the light it reflects neither.
    let mirror = mix(hex(0x77808F), select(ground, sky, up > 0.0), smoothstep(0.04, 0.55, abs(side)));
    var cowl = metal(mirror, sqrt(max(1.0 - lip * lip, 0.0)), 0.17);
    cowl.color *= 0.85 + 0.3 * fbm(vec2f(r * 3.0, a * 2.0), 3);
    out.color *= mix(0.35, 1.0, smoothstep(55.0, 60.0, r) + step(r, 50.0));
    out = over(out, cowl, line(r - 51.0, 8.8));
    out = over(out, ink(hex(0x07080B)), line(r - 55.5, 0.6));
    out = over(out, ink(hex(0x07080B)), line(r - 46.6, 0.5));

    // Nameplate with a slanted end.
    let plate = max(41.0 - p.y, (p.x - 17.0 + (p.y - 41.0) * 0.8) * 0.78);
    out.color *= mix(0.3, 1.0, smoothstep(0.0, 4.0, plate));
    out.glow *= smoothstep(0.0, 1.0, plate);
    var name = ink(hex(0x0D0F14) * (0.7 + 0.6 * fbm(vec2f(p.x * 0.05, p.y * 4.0), 4)));
    name.height = 0.8;
    name.rough = 0.3;
    out = over(out, name, fill(plate));
    out = over(out, metal(hex(0xE58A4E), 1.0, 0.2), line(plate + 1.4, 0.6));

    // Wells and scale marks of the small knobs.
    for (var i = 0; i < 5; i++) {
        let q = p - knobs[i];
        let l = length(q);
        let well = l - 8.5;
        var dark = ink(hex(0x0B0D12));
        dark.height = 0.3;
        out = over(out, dark, fill(well));
        out = over(out, metal(hex(0xE58A4E), 0.8, 0.2), line(well, 0.45));
        let turn = atan2(q.x, -q.y) / (PI / 6.0);
        let near = round(turn);
        let off = abs(turn - near) * (PI / 6.0) * l;
        out = over(out, metal(hex(0xFFD2AE), 0.8, 0.2),
            fill(max(off - 0.2, abs(l - 7.7) - 0.55)) * step(abs(near), 5.1));
    }
    return out;
}
