// SceneTables has a three-vec4 header, then the static baked tree rigs.
// Both the cluster map and joint links are one-based so zero means rigid.
fn tree_rig_row(id: u32) -> vec4<u32> {
    return scene_tables[2u + id];
}

// Postmultiply an instance by a rotation about a model-space hinge.
// Acting on rows also carries the inverse transpose used for bark normals.
fn limb_row(row: vec4<f32>, pivot: vec3<f32>, axis: vec3<f32>, cs: vec2<f32>) -> vec4<f32> {
    let v = row.xyz * cs.x + cross(row.xyz, axis) * cs.y + axis * (dot(axis, row.xyz) * (1.0-cs.x));
    return vec4<f32>(v, row.w + dot(row.xyz - v, pivot));
}

fn hinge(inst: Instance, id: u32, spec: vec4<u32>, phase: f32, strength: f32, planting: vec2<f32>) -> Instance {
    let pivot = bitcast<vec4<f32>>(tree_rig_row(id));
    let reach = bitcast<f32>(spec.x) * inst.scale;
    let angle = branch_angle(reach, bitcast<f32>(spec.y), pivot.w, phase, strength, planting);
    let heading = bitcast<f32>(spec.w);
    let axis = vec3<f32>(-sin(heading), 0.0, cos(heading));
    let cs = vec2<f32>(cos(angle), sin(angle));
    var posed = inst;
    posed.r0 = limb_row(inst.r0, pivot.xyz, axis, cs);
    posed.r1 = limb_row(inst.r1, pivot.xyz, axis, cs);
    posed.r2 = limb_row(inst.r2, pivot.xyz, axis, cs);
    return posed;
}

// A two-level rig shares the travelling pulse across raster, shadow,
// shading and both motion snapshots. Keep the unposed root for trunk sway.
fn baked_branch(inst: Instance, flags: u32, tri: u32, pulse: f32) -> Instance {
    let base = flags >> 2u;
    if base == 0u || pulse >= 0.0 { return inst; }
    let id = tree_rig_row(base + tri / 4u)[tri % 4u];
    if id == 0u { return inst; }
    let spec = tree_rig_row(id + 1u);
    let bits = u32(-pulse);
    let phase = f32(bits & 262143u) * (6.28318530718 / 262144.0);
    // Undo the soft blade gain used by leaf_pulse. This also keeps the
    // branch response smooth through the fine-detail distance fade.
    let strength = f32(bits >> 18u) / (63.0 * 1.65);
    let planting = vec2<f32>(inst.r0.w, inst.r2.w);
    var parent = inst;
    if spec.z != 0u {
        parent = hinge(inst, spec.z, tree_rig_row(spec.z + 1u), phase, strength, planting);
    }
    return hinge(parent, id, spec, phase, strength, planting);
}
