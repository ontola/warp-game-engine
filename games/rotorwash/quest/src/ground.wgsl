// The Quest's land (land_mesh.rs): every vertex carries its own colour in uv.x
// (three bytes, linear, square roots) and one noise picture breaks it up.
struct SurfaceIn {
    kind: u32,
    instance: u32,
    p: vec3<f32>,
    local: vec3<f32>,
    n: vec3<f32>,
    dir: vec3<f32>,
    bary: vec3<f32>,
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    uv2: vec2<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    tint: vec3<f32>,
    rough: f32,
    metal: f32,
    scale: f32,
    time: f32,
};

struct SurfaceOut {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    rough: f32,
    metal: f32,
    emission: vec3<f32>,
};

fn game_corner(kind: u32, uv: vec2<f32>) -> SurfaceCorner {
    let bits = u32(round(uv.x));
    let c = vec3<f32>(vec3<u32>(bits & 255u, (bits >> 8u) & 255u, (bits >> 16u) & 255u)) / 255.0;
    return SurfaceCorner(vec4<f32>(c * c, uv.y), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
}
fn game_surface(s: SurfaceIn) -> SurfaceOut {
    let c = surface_corner(s).a;
    if s.kind == 1u {
        // Water: two slow waves, and the sky's light in it.
        let q = s.p.xz * 0.22;
        let far = 1.0 / (1.0 + length(s.dx) * 2.0);
        let w = vec2<f32>(sin(q.x * 3.1 + q.y + s.time * 0.9) + sin(q.y * 5.3 - q.x * 2.0 + s.time * 1.3), cos(q.y * 3.7 - s.time * 0.8) + sin(q.x * 4.9 + q.y * 1.7 - s.time * 1.1));
        return SurfaceOut(c.rgb, normalize(vec3<f32>(w.x * 0.02 * far, 1.0, w.y * 0.02 * far)), 0.22, 0.0, vec3<f32>(0.0));
    }
    // c.a: how much of the noise shows (0 on trees). Its mean is 1.
    var k = 1.0;
    let layer = i32(s.scale + 0.5);
    let near = textureSampleGrad(albedo, samp, s.p.xz / 5.0, layer, s.dx.xz / 5.0, s.dy.xz / 5.0).r;
    let wide = textureSampleGrad(albedo, samp, s.p.zx / 83.0, layer, s.dx.zx / 83.0, s.dy.zx / 83.0).r;
    k = mix(1.0, (0.45 + near * 2.57) * (0.6 + wide * 1.87), c.a);
    return SurfaceOut(c.rgb * k, s.n, 0.95, 0.0, vec3<f32>(0.0));
}
