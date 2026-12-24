// Shared by the vertex displacement pass and terrain lighting. Metres in
// world space. Keep the wide waves in both, only shade the sub-grid chop.
struct WaterMotion {
    rise: f32,
    slope: vec2<f32>,
    turn: vec2<f32>,
    foam: f32,
};

fn water_clock() -> vec4<f32> {
    return bitcast<vec4<f32>>(scene_tables[scene_tables[2].x - 1u]);
}

// The upper byte of each moving-water channel stores signed sqrt
// velocity, biased into the range 0xa0..0xde (procedural_terrain.wgsl).
fn field_current(uv: vec2<f32>) -> vec2<f32> {
    if uv.x >= 0.0 { return vec2<f32>(0.0); }
    let v = (vec2<f32>(bitcast<vec2<u32>>(uv) >> vec2<u32>(24u)) - 191.0) / 31.0;
    return 6.0 * v * abs(v);
}

fn field_rapids(uv: vec2<f32>) -> f32 {
    return select(0.0, f32((bitcast<u32>(uv.x) >> 16u) & 3u) / 3.0, uv.x < 0.0);
}

// Deflect the incident current around the shoulders. The upstream pillow
// stays against the rock. Two shear lines peel away and feed alternating
// crests in the lee. Phase is local to a rock, never camera-relative.
fn water_breaker(p: vec2<f32>, axis: vec2<f32>, time: f32, b: vec4<f32>, result: ptr<function, WaterMotion>) {
    let side = vec2<f32>(-axis.y, axis.x);
    let delta = p - b.xy;
    let d2 = dot(delta, delta);
    if b.w <= 0.0 || d2 > 42.25 { return; }
    let r = b.z;
    let x = dot(delta, axis) / r;
    let y = dot(delta, side) / r;
    if x < -1.9 || x > 6.0 || abs(y) > 2.6 { return; }
    let d = sqrt(d2 + 0.001) / r;
    let radial = delta / (r * d);
    let across = abs(y);
    let near = 1.0 - smoothstep(0.94, 1.82, d);
    let front = 1.0 - smoothstep(-0.74, 0.55, x);
    let lee = smoothstep(0.0, 1.15, x) * (1.0 - smoothstep(1.25, 6.0, x))
        * (1.0 - smoothstep(20.0, 42.25, d2));
    let phase = time * (4.8 + 2.3 * b.w) + r * 21.0;
    let curl = sin(phase - 3.9 * x + 0.8 * sin(phase * 0.73 - y));
    let band = across - (0.90 + 0.22 * x) - 0.20 * curl * sign(y) * lee;
    let shear = (1.0 - smoothstep(0.05, 0.50, abs(band))) * smoothstep(0.0, 0.65, x)
        * (1.0 - smoothstep(0.8, 3.5, x));
    let wake = lee * (1.0 - smoothstep(0.34, 1.1 + 0.15 * x, abs(y - 0.31 * curl)));
    let pulse = sin(phase * 1.8 - 7.0 * x + 1.6 * y);
    let lip = d - 1.03 + 0.06 * pulse;
    let bow = front * exp(-12.0 * lip * lip);
    let ridge = shear * (0.78 + 0.22 * pulse);
    let k = 0.5 + 0.5 * b.w;
    (*result).rise += k * (0.14 * bow + 0.074 * ridge + wake * (0.056 * pulse - 0.032));
    (*result).slope += k * (-3.36 * lip * bow * radial - 0.28 * ridge * side * clamp(band * 5.0, -1.0, 1.0)
        - 0.38 * wake * cos(phase * 1.8 - 7.0 * x + 1.6 * y) * axis);
    (*result).turn += k * (near * (0.67 * side * clamp(-x * y * 1.7, -1.0, 1.0)
        + axis * (0.56 * across - 0.65 * front)) + wake * (0.42 * curl * side - 0.56 * axis));
    (*result).foam = max((*result).foam, k * (near * (0.43 + 0.42 * front) + 0.51 * bow +
        ridge * 0.73 + wake * (0.68 + 0.25 * pulse)));
}

fn water_break(p: vec2<f32>, axis: vec2<f32>, time: f32) -> WaterMotion {
    var m: WaterMotion;
    let centre = vec2<i32>(floor(p / RIVER_OBSTACLE_CELL));
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let b = river_obstacle(centre + vec2<i32>(i, j));
            water_breaker(p, axis, time, b, &m);
        }
    }
    return m;
}

// All surfaces read one contact list. Advect both ends by
// their individual ages, then find the closest point on that moving line.
// Keep the strongest stroke so many samples don't amplify one impact.
fn water_contact(p: vec3<f32>, velocity: vec2<f32>) -> vec4<f32> {
    let start = scene_tables[2].x - 66u; // water::TERRAIN_WORDS
    let info = bitcast<vec4<f32>>(scene_tables[start]);
    var impact = vec4<f32>(0.0);
    var peak = 0.0;
    for (var i = 0u; i < u32(info.x); i++) {
        let ends = bitcast<vec4<f32>>(scene_tables[start + 1u + 2u * i]);
        let ages = bitcast<vec4<f32>>(scene_tables[start + 2u + 2u * i]);
        let drift = velocity * 0.72;
        let a = ends.xy + drift * ages.x;
        let ab = ends.zw + drift * ages.y - a;
        let t = clamp(dot(p.xz - a, ab) / max(dot(ab, ab), 0.00001), 0.0, 1.0);
        let q = p.xz - (a + ab * t);
        let age = mix(ages.x, ages.y, t);
        let r = sqrt(dot(q, q) + 0.0001);
        let edge = r - 0.11 - age * 2.65;
        if edge > 0.48 || edge < -1.15 { continue; }
        // Allow for the current descending the reach during the wake.
        let reach = 0.30 + length(velocity) * age * 0.38;
        let energy = ages.w * (1.0 - smoothstep(0.10, info.y, age))
            * (1.0 - smoothstep(reach, reach + 0.25, abs(p.y - ages.z)));
        let core = (1.0 - smoothstep(0.0, 0.39, r)) * (1.0 - smoothstep(0.01, 0.32, age));
        let ring = exp(-5.0 * (edge + 0.17) * (edge + 0.17));
        if energy * (ring + core) > peak {
            peak = energy * (ring + core);
            let wave = edge * 13.0;
            let height = 0.108 * ring * cos(wave) + 0.126 * core;
            let slope = -q / r * (0.90 * ring * sin(wave) + 0.55 * core);
            let foam = 1.5 * core + ring * (0.5 + 0.4 * cos(wave));
            impact = vec4<f32>(height, slope, foam) * energy;
        }
    }
    return impact;
}

fn water_motion(p: vec3<f32>, velocity: vec2<f32>, depth: f32, time: f32, rock_bed: f32) -> WaterMotion {
    let speed = length(velocity);
    var broken: WaterMotion;
    if speed > 0.25 && rock_bed > 0.0 {
        broken = water_break(p.xz, velocity / speed, time);
    }
    return water_response(p, velocity, depth, time, rock_bed, broken);
}

// The obstacle field may come from the terrain, an authored channel or a harbour.
fn water_response(p: vec3<f32>, velocity: vec2<f32>, depth: f32, time: f32, rock_bed: f32, broken: WaterMotion) -> WaterMotion {
    let speed = length(velocity);
    let power = smoothstep(0.4, 4.5, speed);
    let wet = smoothstep(0.025, 0.27, depth);
    let k = rock_bed * smoothstep(0.25, 1.4, speed) * (0.32 + 0.8 * power);
    var m = WaterMotion(broken.rise * k, broken.slope * k, broken.turn * k, broken.foam * k);
    // Long wind waves across pools, and shorter swells carried down
    // rapids. Restart the advected noise at zero weight to limit shear.
    let a = vec2<f32>(1.31, 0.86);
    let b = vec2<f32>(1.63, -1.72);
    let u = dot(p.xz, a) - 3.92 * time;
    let v = dot(p.xz, b) - 4.82 * time;
    m.rise += 0.024 * sin(u) + 0.013 * sin(v);
    m.slope += 0.024 * cos(u) * a + 0.013 * cos(v) * b;
    if power > 0.0 {
        let t = fract(time * 0.74);
        let t2 = fract(t + 0.5);
        let offset = (velocity + m.turn * (speed * 0.26)) / 0.74;
        let n1 = tf_noised((p.xz - offset * (t - 0.5)) * 0.99, 197u);
        let n2 = tf_noised((p.xz - offset * (t2 - 0.5)) * 0.99, 199u);
        let n = mix(n1, n2, smoothstep(0.0, 0.5, abs(t - 0.5)));
        m.rise += 0.24 * power * n.x;
        m.slope += 0.24 * power * n.yz;
    }
    let impact = water_contact(p, velocity);
    m.rise = clamp(m.rise + impact.x, -0.26, 0.32) * wet;
    m.slope = (m.slope + impact.yz) * wet;
    m.foam = min(1.65, m.foam + impact.w) * smoothstep(0.0, 0.09, depth);
    return m;
}
