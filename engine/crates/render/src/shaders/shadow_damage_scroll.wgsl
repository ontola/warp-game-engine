// Reproject retained sun depth: exact integer XY translations, and a new
// depth range along the same light axis (orthographic depth is linear, so
// new z = scale * old z + offset; 1 and 0 when the range is unchanged).
// control: force, size, shift x, shift y (i32), one uniform per map slot.
struct Scroll {control:vec4<u32>,depth:vec4<f32>};
@group(0) @binding(0) var<uniform> state:Scroll;
@group(0) @binding(1) var previous:texture_depth_2d;
@vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32> {
    let p=array<vec2<f32>,3>(vec2<f32>(-1.,-1.),vec2<f32>(3.,-1.),vec2<f32>(-1.,3.));
    return vec4<f32>(p[i],0.,1.);
}
@fragment fn fs(@builtin(position) p:vec4<f32>)->@builtin(frag_depth) f32 {
    let old=vec2<i32>(p.xy)-bitcast<vec2<i32>>(state.control.zw);
    if any(old<vec2<i32>(0)) || any(old>=vec2<i32>(i32(state.control.y))) {return 1.;}
    let z=textureLoad(previous,old,0);
    // An empty texel (the clear value) holds no caster at any range.
    if z>=1. {return 1.;}
    return clamp(z*state.depth.x+state.depth.y,0.,1.);
}
