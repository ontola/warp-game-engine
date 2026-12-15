// One evaluation per instance, reused across every camera, cluster and pass.
struct WindUniform { field: vec4<f32>, amplitudes: vec4<f32> };
struct WindInstance {
    r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>, sphere: vec4<f32>,
    first_cluster: u32, cluster_count: u32, scale: f32, flags: u32,
};
@group(0) @binding(0) var<uniform> wind: WindUniform;
@group(0) @binding(1) var<storage,read> wind_instances: array<WindInstance>;
@group(0) @binding(2) var<storage,read> wind_voxel_replacement: array<u32>;
@group(0) @binding(3) var<storage,read_write> output: array<vec4<f32>>;
// Trees farther than `params.y` from every camera stand still: their shadow
// casters can then be cached (static_sun.rs). params = (fade start, frozen
// beyond, camera count, enabled); cameras[k].xz is a camera's position.
struct WindFreeze { params: vec4<f32>, cameras: array<vec4<f32>, 4> };
@group(0) @binding(4) var<uniform> freeze: WindFreeze;
@group(0) @binding(5) var<storage,read> tree_slots: array<u32>;

// A batch header stores its min/max root height and its offset into this palette.
// Following the physical instance records are the planted world roots; shared
// camera and shadow batches use the same indices. Ordinary scenes bind one zero.
@group(0) @binding(6) var<storage,read> batch_roots: array<vec4<f32>>;

fn wind_fade(root: vec2<f32>, grass: bool) -> f32 {
    var still = 1.0;
    if !grass && freeze.params.w != 0.0 {
        var nearest = 1e30;
        for (var k = 0u; k < u32(freeze.params.z); k++) {
            nearest = min(nearest, distance(root, freeze.cameras[k].xz));
        }
        still = 1.0 - smoothstep(freeze.params.x, freeze.params.y, nearest);
    }
    return still;
}

fn field_shear(root: vec2<f32>, grass: bool, still: f32) -> vec2<f32> {
    if still == 0.0 { return vec2<f32>(0.0); }
    let amplitude = select(wind.amplitudes.x,wind.amplitudes.y,grass);
    return plant_gust(root, wind.field.xy, wind.field.w, wind.field.z, false).load * (amplitude * wind.field.z * still);
}

fn tree_bit(bit: u32) -> bool {
    let word = bit >> 5u;
    return word < arrayLength(&tree_slots) && (tree_slots[word] & (1u << (bit & 31u))) != 0u;
}

// Integer-valued so these 24 bits survive a round trip through f32.
fn leaf_pulse(phase: f32, drive: f32) -> f32 {
    let strength = u32(round(clamp(drive * 1.65, 0.0, 1.0) * 63.0));
    if strength == 0u { return 0.0; }
    let tick = u32(fract(phase / 6.28318530718) * 262144.0) & 262143u;
    return -f32(tick | (strength << 18u));
}

@compute @workgroup_size(64)
fn update_wind(@builtin(global_invocation_id) id: vec3<u32>) {
    let owner = id.x;
    if owner >= arrayLength(&output) { return; }
    output[owner] = vec4<f32>(0.0);
    if wind.field.z == 0.0 { return; }
    if owner >= arrayLength(&wind_instances) {
        let root = batch_roots[owner];
        if root.w < 0.0 {
            // Integer length is exact; raster and motion use it to bound tags.
            output[owner].w = -root.w;
        } else {
            output[owner] = vec4<f32>(field_shear(root.xz, false, wind_fade(root.xz, false)), 0.0, root.y);
        }
        return;
    }
    let inst = wind_instances[owner];
    // The branch owner is allocated later this frame. Its immutable tree
    // templates already exist and keep the pulse in both motion snapshots.
    if inst.sphere.w < 0.0 && inst.cluster_count != 0u && (inst.flags & 32u) != 0u
        && ((inst.flags >> 24u) & 7u) == 2u {
        output[owner].w = leaf_pulse(wind.field.w, wind.field.z);
        return;
    }
    if inst.cluster_count == 0u || (inst.flags & 32u) != 0u { return; }
    if owner < arrayLength(&batch_roots) {
        let batch = batch_roots[owner];
        if batch.w > 0.0 {
            // Cull with the worst possible member shear. Freeze only once the
            // entire batch lies beyond every camera, including its outer roots.
            if freeze.params.w != 0.0 {
                let root_circle = batch_roots[u32(batch.w) - 1u];
                var nearest = 1e30;
                for (var k = 0u; k < u32(freeze.params.z); k++) {
                    nearest = min(nearest, distance(root_circle.xy, freeze.cameras[k].xz));
                }
                if nearest >= freeze.params.y + root_circle.z { return; }
            }
            let amplitude = wind.amplitudes.x * wind.field.z;
            let height = max(abs(inst.sphere.y-batch.x),abs(inst.sphere.y-batch.y)) + inst.sphere.w;
            output[owner] = vec4<f32>(amplitude, 0.0, height * amplitude, batch.w);
            return;
        }
    }
    let count = arrayLength(&wind_instances);
    let tree = (inst.flags & 1u) != 0u || tree_bit(owner);
    let grass = (inst.flags & 24u) != 0u;
    if !tree && !grass && !tree_bit(count + owner) { return; }
    // Mixed dynamic pools opt in by mesh, so slot reuse is safe.
    let mesh_at = (2u * count + 31u) / 32u + inst.first_cluster;
    var rig = 0u;
    if !grass && mesh_at < arrayLength(&tree_slots) { rig = tree_slots[mesh_at]; }
    let cards = rig != 0u;
    if !tree && !grass && !cards { return; }
    if wind_voxel_replacement[owner] != 0u
        && (wind_voxel_replacement[owner] & 0xc0000000u) != 0x40000000u { return; }
    let root = vec2<f32>(inst.r0.w, inst.r2.w);
    let fade = wind_fade(root, grass);
    if fade == 0.0 { return; }
    var shear = field_shear(root, grass, fade);
    var pulse = 0.0;
    if cards && wind.amplitudes.x > 0.0 {
        let along = dot(root, wind.field.xy);
        let phase = wind.field.w - along * (6.28318530718 / (120.0 * 12.0));
        let drive = wind.field.z * fade;
        let limit = wind.amplitudes.x * drive;
        let gust = length(shear) / max(limit, 1e-8);
        // Carry wood, local branch joints and cards together through a
        // slow flex that grows with height, independently of blade flutter.
        // Stagger adjacent crowns across the wind front. In storm conditions
        // the gust model already supplies its own rebound.
        let side = vec2<f32>(-wind.field.y, wind.field.x);
        let across = dot(root, side);
        let flex = wind.field.xy * (0.34 * sin(43.0 * phase + 0.31 * across))
                 + side * (0.27 * sin(67.0 * phase - 0.23 * across));
        shear += flex * (limit * (1.0 - smoothstep(0.65, 1.0, wind.field.z)));
        shear *= limit / max(limit, max(length(shear), 1e-8));
        // Once the individual blades are subpixel, fast changes to their
        // normals would sparkle. Fade against the nearest view of the crown
        // so all seats and shadow passes still agree on one pose.
        var fine = 1.0;
        if freeze.params.w != 0.0 {
            var distance_to_crown = 1e30;
            for (var k = 0u; k < u32(freeze.params.z); k++) {
                distance_to_crown = min(distance_to_crown, distance(inst.sphere.xz, freeze.cameras[k].xz) - inst.sphere.w);
            }
            fine = 1.0 - smoothstep(12.0, 36.0, distance_to_crown);
        }
        pulse = leaf_pulse(phase, drive * fine * (0.72 + 0.28 * gust));
    }
    // Triangle vertices lie in the original instance sphere. Height above the
    // anchor is bounded by |centre.y-root.y|+radius, even for unusual meshes.
    let bend = length(shear);
    var displacement = (abs(inst.sphere.y-inst.r1.w)+inst.sphere.w)*bend;
    if pulse < 0.0 {
        // Rotation happens before the root shear. Bound the chord of each
        // hinge by its arc length, including any parent motion.
        let s = f32(u32(-pulse) >> 18u) / (63.0 * 1.65);
        let travel = bitcast<f32>(rig & 0x7fffffffu) * inst.scale;
        displacement += travel * s * (1.0 + 0.75 * (1.0 - s)) * (1.0 + bend);
    }
    output[owner] = vec4<f32>(shear,displacement,pulse);
}
