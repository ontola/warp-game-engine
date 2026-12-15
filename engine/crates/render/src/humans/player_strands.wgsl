const PI:f32=3.14159265;
const STRAND_LIMIT:u32=16384u;
const VERTICES_PER_HEAD:u32=STRAND_LIMIT*FIBRE_VERTICES;
struct Groom { fit:mat4x4<f32>, weights:vec4<f32>, tint:vec4<f32>, info:vec4<u32> }
struct Rows { x:vec4<f32>, y:vec4<f32>, z:vec4<f32> }
struct Owner { r:Rows, sphere:vec4<f32>, first:u32, count:u32, scale:f32, flags:u32 }
struct HairView { vp:mat4x4<f32>, focal:f32, slot:u32, clock:f32, heads:u32 }
@group(0) @binding(0) var<uniform> cam:HairView;
@group(0) @binding(1) var<storage,read> heads:array<Groom>;
@group(0) @binding(2) var<storage,read> owners:array<Owner>;
@group(0) @binding(3) var<storage,read> bones:array<Rows>;
@group(0) @binding(4) var<storage,read_write> arguments:array<vec4<u32>>;
// Grown hair (assets warp_hair): ten points per strand, [x, y, z, shade] in
// the groom's fit space. A groom of style 3 draws these; info.w is its first
// strand, weights.x how many it has, weights.y how wide they are drawn.
@group(0) @binding(9) var<storage,read> grown:array<vec4<f32>>;
fn grown_fibre(vid:u32,first:u32,width:f32)->Fibre {
    let side=strip_side(vid);
    let k=strip_point(vid);
    let base=(first+vid/FIBRE_VERTICES)*10u;
    let at=grown[base+k];
    let before=grown[base+max(k,1u)-1u].xyz; let after=grown[base+min(k+1u,9u)].xyz;
    // A strand cut short repeats its last point: no direction, no width.
    let along=after-before;
    let tangent=along*inverseSqrt(max(dot(along,along),1.e-12));
    // Lit as part of a rounded head of hair, not as a lone cylinder.
    let normal=normalize(at.xyz-vec3<f32>(0.,.925,-.008));
    let t=f32(k)/9.;
    let radius=mix(.00013,.00024,strand_hash(base))*(1.-.85*t*t*t*t)*width;
    // Nearby locks share a gust. Use distance from the root, so a cut
    // strand's repeated endpoint stays coincident and short cuts stay still.
    let root=grown[base].xyz;
    let reach=length(at.xyz-root);
    let free=smoothstep(.03,.16,reach)*(1.-smoothstep(.88,.96,at.y));
    let phase=cam.clock*1.9+root.x*17.+root.z*11.-reach*6.;
    let sway=vec3f(.004*sin(phase)+.0015*sin(2.4*phase),0.,.002*cos(phase));
    let p=at.xyz+free*sway;
    return Fibre(p,normal,cross(tangent,normal),tangent,at.w,side,radius,1.);
}
@group(1) @binding(0) var<uniform> view:View;
@group(1) @binding(2) var<uniform> light:Light;
@group(1) @binding(5) var shadow_tex:texture_depth_2d;
@group(1) @binding(6) var shadow_samp:sampler_comparison;
@group(1) @binding(7) var sky_tex:texture_2d<f32>;
fn affine(r:Rows,p:vec4<f32>)->vec4<f32> {
    return vec4<f32>(dot(r.x,p),dot(r.y,p),dot(r.z,p),p.w);
}
// One damped oscillator per fitted head. Track a point ahead of the
// skull centre so a quick turn also imparts momentum. Views share time.
struct Spring { anchor:vec4f, speed:vec4f, lag:vec4f, velocity:vec4f }
@group(0) @binding(5) var<storage,read_write> springs:array<Spring>;
@group(0) @binding(6) var<storage,read> poses_hair:array<Spring>;
fn step_hair(i:u32,anchor:vec3f,style:u32) {
    let old=springs[i];
    let dt=cam.clock-old.anchor.w;
    if dt==0. && old.speed.w>0. {return;}
    let delta=anchor-old.anchor.xyz;
    var state:Spring;
    state.anchor=vec4f(anchor,cam.clock);
    state.speed.w=1.;
    if old.speed.w>0. && dt>0. && dt<.15 && length(delta)<.6 {
        let speed=delta/dt;
        state.speed=vec4f(speed,1.);
        let drag=select(6.,9.,style==4u);
        let omega=select(select(14.,9.,style==5u),24.,style==4u);
        let response=select(.32,.18,style==4u);
        let v=old.velocity.xyz+response*(old.speed.xyz-speed);
        let a=old.lag.xyz;
        // Exact solution between impulses, including low frame rates.
        let decay=exp(-drag*dt);
        let c=decay*cos(omega*dt);
        let s=decay*sin(omega*dt)/omega;
        let x=c*a+s*(v+drag*a);
        let limit=select(.054,.019,style==4u);
        state.lag=vec4f(x*min(1.,limit/max(.0001,length(x))),0.);
        state.velocity=vec4f(c*v-s*(drag*v+(omega*omega+drag*drag)*a),0.);
    }
    springs[i]=state;
}
@compute @workgroup_size(32) fn choose(@builtin(global_invocation_id) gid:vec3<u32>) {
    let i=gid.x; if i>=cam.heads{return;}
    let g=heads[i]; let owner=owners[g.info.x];
    let world=affine(owner.r,affine(bones[g.info.y],g.fit*vec4<f32>(0.,.94,0.,1.)));
    if g.info.z>=4u {
        let point=affine(owner.r,affine(bones[g.info.y],g.fit*vec4f(0.,.965,.059,1.)));
        step_hair(i,point.xyz,g.info.z);
    }
    let clip=cam.vp*world;
    var count=0u;
    if owner.count>0u && (owner.flags & (256u<<cam.slot))==0u && clip.w>.08 && all(abs(clip.xy)<vec2<f32>(clip.w+.45)) {
        let head_pixels=.24*cam.focal/clip.w;
        let close_bob=select(0.,10240.*smoothstep(130.,280.,head_pixels),g.info.z==1u);
        count=u32(6144.*smoothstep(24.,142.,head_pixels)+close_bob);
        // Grown hair has no groom mesh under it: every strand it has, from
        // as far as a head is a few pixels.
        if g.info.z>=4u {count=u32(1536.*smoothstep(8.,56.,head_pixels)+4608.*smoothstep(116.,210.,head_pixels));}
        if g.info.z==3u {count=u32(g.weights.x*smoothstep(4.,40.,head_pixels));}
    }
    arguments[i]=vec4<u32>(count*FIBRE_VERTICES,1u,i*VERTICES_PER_HEAD,0u);
}
struct StrandOut { @builtin(position) clip:vec4<f32>, @location(0) world:vec3<f32>, @location(1) normal:vec3<f32>, @location(2) color:vec3<f32>, @location(3) tangent:vec3<f32>, @location(4) edge:vec3<f32> }
@vertex fn player_strand(@builtin(vertex_index) id:u32)->StrandOut {
    let g=heads[id/VERTICES_PER_HEAD]; let r=owners[g.info.x].r; let b=bones[g.info.y];
    var f:Fibre;
    if g.info.z==3u {f=grown_fibre(id%VERTICES_PER_HEAD,g.info.w,g.weights.y);}
    else {f=grow_strand(id%VERTICES_PER_HEAD,g.info.z,g.info.w,g.weights,cam.clock);}
    var world=affine(r,affine(b,g.fit*vec4<f32>(f.p,1.)));
    if g.info.z>=4u {
        let free=select(1.-smoothstep(.75,.95,f.p.y),smoothstep(.05,.101,length(f.p-vec3f(0.,.943,-.005))),g.info.z==4u);
        world+=poses_hair[id/VERTICES_PER_HEAD].lag*free;
    }
    let normal=normalize(affine(r,affine(b,g.fit*vec4<f32>(f.normal,0.))).xyz);
    let axis=affine(r,affine(b,g.fit*vec4<f32>(f.tangent,0.))).xyz;
    let tangent=axis*inverseSqrt(max(dot(axis,axis),1.e-12));
    let projected=cross(normalize(world.xyz-view.cam.xyz),tangent);
    let across=projected*inverseSqrt(max(dot(projected,projected),1.e-8));
    let pixel=max((cam.vp*world).w,.01)/cam.focal;
    let detail=smoothstep(116.,210.,.24*cam.focal/max(.08,(cam.vp*world).w));
    let radius=f.radius*length(g.fit[1].xyz)*select(1.,mix(1.,select(.31,.67,g.info.z==4u),detail),g.info.z>=4u);
    let filtered=max(radius,.76*pixel);
    let edge=world.xyz+across*(f.side*filtered);
    let grey=floor(f.tint*.5);
    let dye=mix(g.tint.rgb,vec3f(.72,.71,.69),grey/8.)*(f.tint-2.*grey);
    let lengthwise=f32(strip_point(id))/9.;
    let shade=mix(.66,1.08,smoothstep(0.,.78,lengthwise));
    // Long locks leave the scalp together. Attenuate reflected light
    // as well as pigment at the part. Curls use their own radial exposure.
    let roots=select(1.,mix(.38,1.,smoothstep(0.,.32,lengthwise)),g.info.z>=5u);
    return StrandOut(cam.vp*vec4<f32>(edge,1.),world.xyz,normal,dye*shade,tangent,vec3<f32>(f.side,radius/filtered,f.exposure*roots));
}
@fragment fn strand_light(v:StrandOut)->@location(0) vec4<f32> {
    let n=normalize(v.normal);
    let sc=light.shadow_view_proj*vec4<f32>(v.world+n*.03,1.);
    let q=sc.xyz/sc.w;
    var visibility=1.;
    if all(abs(q.xy)<vec2<f32>(1.)) && q.z>0. && q.z<1. {
        visibility=mix(1.,textureSampleCompareLevel(shadow_tex,shadow_samp,q.xy*vec2<f32>(.5,-.5)+.5,q.z),light.sun_color.w);
    }
    let tangent=normalize(v.tangent);
    let longitudinal=dot(tangent,light.sun_dir.xyz);
    let wrap=(.19+.81*max(0.,dot(n,light.sun_dir.xyz)))*sqrt(max(.03,1.-longitudinal*longitudinal));
    let sun=wrap*light.sun_dir.w*visibility;
    let ambient=max(light.sh[0].rgb*.282095,vec3<f32>(light.fog_sampling.z));
    let eye=normalize(view.cam.xyz-v.world);
    let pigment=mix(v.color,vec3<f32>(dot(v.color,vec3<f32>(.3,.59,.11))),.12);
    let sheen=hair_reflection(tangent,n,eye,light.sun_dir.xyz,pigment);
    let direct=pigment*sun+sheen*light.sun_dir.w*visibility;
    let radiance=v.edge.z*(pigment*ambient+direct*light.sun_color.rgb)/PI;
    let ray=v.world-view.cam.xyz; let d=length(ray);
    let alpha=.88*v.edge.y*(1.-smoothstep(.26,1.,abs(v.edge.x)));
    return vec4<f32>(alpha*apply_distance_fog(radiance,d,ray/max(d,.001)),alpha);
}
