// A cell describes the same boulder in the river bed and in the wake
// calculation. Only world XZ enters the hash, independent of the patch,
// its LOD and the camera. terrain_field.rs mirrors this in Rust.
const RIVER_OBSTACLE_CELL: f32 = 6.0;

// Centre in metres (x, z), radius in metres, strength (0 = empty cell).
fn river_obstacle(cell: vec2<i32>) -> vec4<f32> {
    // Last term = 30436 * 0xcb1ab31f mod 2^32, as in hash(ix, iz, 30436).
    let h = (bitcast<u32>(cell.x) * 0x8da6b343u) ^ (bitcast<u32>(cell.y) * 0xd8163841u) ^ 0x3257d19cu;
    let s = h * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    let bits = (w >> 22u) ^ w;
    let centre = vec2<f32>(cell) * RIVER_OBSTACLE_CELL + 0.6
        + vec2<f32>(f32(bits & 1023u), f32((bits >> 10u) & 1023u)) * (4.8 / 1023.0);
    let radius = 0.65 + f32((bits >> 20u) & 63u) * (1.0 / 63.0);
    let strength = select(0.30 + f32(bits >> 26u) * (0.70 / 63.0), 0.0, (bits >> 26u) < 10u);
    return vec4<f32>(centre, radius, strength);
}
