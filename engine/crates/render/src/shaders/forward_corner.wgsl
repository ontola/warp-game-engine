
// Behind forward_lit.wgsl for a surface with a `game_corner` (shaders.rs
// `has_corner`): the vertex stage unpacks each corner's uv and the
// interpolators blend the result, so `surface_corner` gives the same here as
// in the shade pass, where all three corners are at hand.
struct CornerOut {@builtin(position) @invariant pos:vec4<f32>,@location(0) world:vec3<f32>,@location(1) normal:vec3<f32>,@location(2) uv:vec2<f32>,
 @location(3) @interpolate(flat) material:u32,@location(4) local:vec3<f32>,@location(5) @interpolate(flat) owner:u32,
 @location(6) @interpolate(flat) root:vec2<f32>,
 @location(7) a:vec4<f32>,@location(8) b:vec4<f32>,@location(9) c:vec4<f32>,@location(10) d:vec4<f32>};

@vertex fn vs_corner(@location(0) position:vec3<f32>,@location(1) normal:vec3<f32>,@location(2) uv:vec2<f32>,
 @location(3) r0:vec4<f32>,@location(4) r1:vec4<f32>,@location(5) r2:vec4<f32>,@location(6) material:u32,@location(7) flags:u32,@location(8) rigid:u32,@location(9) owner:u32)->CornerOut {
 let o=vertex(position,normal,uv,r0,r1,r2,material,rigid,owner);
 var k=SurfaceCorner(vec4<f32>(0.0),vec4<f32>(0.0),vec4<f32>(0.0),vec4<f32>(0.0));
 if (materials[o.material].flags&32768u)!=0u {k=game_corner(u32(-2-materials[o.material].layer),o.uv);}
 return CornerOut(o.pos,o.world,o.normal,o.uv,o.material,o.local,o.owner,o.root,k.a,k.b,k.c,k.d);
}

var<private> corner_smooth:SurfaceCorner;
fn surface_corner(s:SurfaceIn)->SurfaceCorner {return corner_smooth;}
fn shade_corner(in:CornerOut)->vec4<f32> {
 corner_smooth=SurfaceCorner(in.a,in.b,in.c,in.d);
 return shade(Out(in.pos,in.world,in.normal,in.uv,in.material,in.local,in.owner,in.root));
}
@fragment fn fs_corner(in:CornerOut)->@location(0) vec4<f32> {
 let c=shade_corner(in);return vec4<f32>(encode_srgb(c.rgb),c.a);
}
@fragment fn fs_corner_srgb(in:CornerOut)->@location(0) vec4<f32> {return shade_corner(in);}
