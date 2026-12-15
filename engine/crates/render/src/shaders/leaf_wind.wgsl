// For an ordinary card tree the fourth coefficient is a negative integer.
// Two signed 12-bit samples fit exactly in a finite f32, including on WebGPU.
// Zero means no flutter. Positive values are reserved for batch addresses.
fn leaf_shear(pulse: f32, tag: u32) -> vec2<f32> {
    if pulse >= 0.0 || tag == 0u { return vec2<f32>(0.0); }
    let bits = u32(-pulse);
    let wave = (vec2<f32>(f32(bits & 4095u), f32(bits >> 12u)) - 2048.0) / 65536.0;
    // Rotate the two modes per spray. The signed weights have length
    // <= 7 + sqrt(0.5) before division, so this cannot amplify the wave.
    let mix_axis = (vec2<f32>(f32(tag & 15u), f32(tag >> 4u)) - 8.0) / 8.0;
    return mix_axis * wave.x + vec2<f32>(-mix_axis.y, mix_axis.x) * wave.y;
}
