// Instance ABI shared with scene::GpuInstance. Each invocation owns one
// leg, and leg zero also writes the torso. No frame history or readback.
struct Instance {
    r0: vec4f, r1: vec4f, r2: vec4f, sphere: vec4f,
    first_cluster: u32, cluster_count: u32, scale: f32, flags: u32,
}
struct Params { origin_scale: vec4f, first: u32, count: u32, time: f32, pad: u32 }
@group(0) @binding(0) var<uniform> u: Params;
@group(0) @binding(1) var<storage, read_write> instances: array<Instance>;
const UP = vec3f(0., 1., 0.);
const TAU = 6.28318530718;

fn pose(index: u32, p: vec3f, x: vec3f, y: vec3f, z: vec3f, radius: f32) {
    let s = u.origin_scale.w;
    let w = u.origin_scale.xyz + p*s;
    instances[index].r0 = vec4f(vec3f(x.x, y.x, z.x)*s, w.x);
    instances[index].r1 = vec4f(vec3f(x.y, y.y, z.y)*s, w.y);
    instances[index].r2 = vec4f(vec3f(x.z, y.z, z.z)*s, w.z);
    instances[index].sphere = vec4f(w, radius*s);
    instances[index].scale = s;
}
fn segment(index: u32, a: vec3f, b: vec3f, axis: vec3f, size: f32) {
    let y = b-a;
    pose(index, (a+b)*0.5, axis*size, y, normalize(cross(axis, y))*size, size*0.33);
}
fn radial(angle: f32) -> vec3f { return vec3f(sin(angle), 0., cos(angle)); }
fn tangent(r: vec3f) -> vec3f { return vec3f(r.z, 0., -r.x); }
fn foothold(angle: f32, radius: f32, offset: vec2f) -> vec3f {
    let r = radial(angle);
    return r*(radius-offset.x) + tangent(r)*offset.y;
}

@compute @workgroup_size(64)
fn animate(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x / 8u;
    if i >= u.count { return; }
    let leg = id.x % 8u;
    let base = u.first + 17u*i;
    // Lane j holds 8+5j walkers. Invert the cumulative sum for the lane ID.
    // Sample at i+0.5 to avoid rounding down at an exact lane boundary.
    let j = u32((sqrt(141. + 40.*f32(i))-11.)*0.1);
    let first = j*(11u + 5u*j)/2u;
    let n = min(u.count-first, 8u+5u*j);
    let seed = fract(f32(i)*0.618034);
    let size = 0.84 + 0.16*fract(seed*17.);
    let dir = select(1., -1., j%2u == 1u);
    let radius = 3. + 2.*f32(j) + 0.12*sin(seed*TAU);
    let speed = 1.16 + 0.51*fract(f32(j)*0.37);
    let omega = dir*speed/(3.+2.*f32(j));
    let angle = TAU*(f32(i-first)/f32(n) + f32(j)*0.38197) + omega*u.time;
    let cycle = 0.58*size/speed;
    let beat = u.time/cycle + seed;
    let r = radial(angle);
    let fwd = tangent(r)*dir;
    let side = -r*dir;
    let roll = sin(beat*TAU)*0.042;
    let right = side*cos(roll) + UP*sin(roll);
    let up = UP*cos(roll) - side*sin(roll);
    let center = r*radius + UP*size*(0.29 + 0.014*sin(beat*2.*TAU));
    if leg == 0u { pose(base, center, right*size, up*size, fwd*size, 0.52*size); }

    // Sample the path at midstance to keep each planted foot fixed even
    // around a bend. Swing only during the remaining 42% of the cycle.
    let row = leg/2u;
    let sign_x = select(-1., 1., leg%2u == 1u);
    let z = f32(row)-1.5;
    let phase = fract(beat + 0.5*f32((row+leg)%2u) + 0.023*z);
    let swing = clamp((phase-0.58)/0.42, 0., 1.);
    let mid = angle + omega*cycle*(0.29-phase);
    let offset = vec2f(sign_x*(0.8-0.1*abs(z)), 0.38*z)*size*dir;
    let start = foothold(mid, radius, offset);
    let end = foothold(mid+omega*cycle, radius, offset);
    let lift = 4.*swing*(1.-swing);
    let foot = mix(start, end, smoothstep(0., 1., swing)) + UP*size*(0.009 + 0.13*lift*lift);
    let hip = center + (right*(0.127*sign_x) + fwd*(0.127*z + 0.031))*size;

    // The upper of the two solutions in the vertical plane of the leg.
    let delta = foot-hip;
    let axis = normalize(cross(delta, UP));
    let d = length(delta);
    let a = 0.41*size;
    let b = 0.55*size;
    let along = (a*a-b*b+d*d)/(2.*d);
    let bend = sqrt(max(0., a*a-along*along));
    let knee = hip + (delta*along + cross(axis, delta)*bend)/d;
    let slot = base + 1u + 2u*leg;
    segment(slot, hip, knee, axis, size);
    segment(slot+1u, knee, foot, axis, size);
}
