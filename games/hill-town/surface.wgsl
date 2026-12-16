// Metre-scaled materials shared by stepped landings, party walls and
// hand-cut roof planes. Resolve individual joints only up close.
struct SurfaceIn {
    kind: u32, instance: u32, p: vec3<f32>, local: vec3<f32>, n: vec3<f32>,
    dir: vec3<f32>, bary: vec3<f32>, uv0: vec2<f32>, uv1: vec2<f32>, uv2: vec2<f32>,
    dx: vec3<f32>, dy: vec3<f32>, tint: vec3<f32>, rough: f32, metal: f32,
    scale: f32, time: f32,
};
struct SurfaceOut {
    albedo: vec3<f32>, normal: vec3<f32>, rough: f32, metal: f32, emission: vec3<f32>,
};

fn borgo_stone(p: vec2<f32>, aa: f32, wall: bool) -> f32 {
    let size=select(vec2<f32>(.47,.24),vec2<f32>(.62,.31),wall);
    let row=floor(p.y/size.y);
    let cell=p/size+vec2<f32>(warp_h11(row)*.6,0.0);
    let d=(.5-abs(fract(cell)-.5))*size;
    let edge=min(d.x,d.y);
    let joint=(1.0-smoothstep(.002,.012+aa,edge))*warp_fade(.06,aa);
    let wear=warp_noise(p*8.0)*.10+warp_h21(floor(cell))*.20;
    return (.84+wear)*(1.0-.54*joint);
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    var out=SurfaceOut(s.tint,s.n,.83,0.0,vec3<f32>(0.0));
    let aa=clamp(max(length(s.dx),length(s.dy))*.58,.002,.5);
    let side=abs(s.n.y)<.64;
    let u=select(s.p.z,s.p.x,abs(s.n.z)>abs(s.n.x));
    let p=select(s.p.xz,vec2<f32>(u,s.p.y),side);
    if s.kind==1u || s.kind==4u {
        out.albedo*=borgo_stone(p,aa,side);
    } else if s.kind==2u {
        let wash=warp_noise(p*.51);
        out.albedo*=.81+.27*wash;
        if !SURFACE_LOW_DETAIL && aa<.10 {
            out.albedo*=.88+.23*warp_noise(p*36.0);
        }
    } else if s.kind==3u {
        let downhill=normalize(s.n.xz);
        let crosswise=vec2<f32>(-downhill.y,downhill.x);
        let uv=vec2<f32>(dot(crosswise,s.p.xz),dot(downhill,s.p.xz))/vec2<f32>(.22,.33);
        let roll=fract(uv.x)-.5;
        let lip=1.0-smoothstep(.01,.13+aa,fract(uv.y));
        let visible=warp_fade(.10,aa);
        out.albedo*=(.73+.40*warp_h21(floor(uv)))*(1.0-visible*(.35*lip+.58*roll*roll));
        out.normal=normalize(s.n+vec3<f32>(crosswise.x,0,crosswise.y)*roll*visible*.83);
    } else if s.kind==5u {
        out.albedo*=.78+.36*warp_noise(p*vec2<f32>(36.,1.24));
    } else if s.kind==6u {
        let tiles=(p.xy+vec2<f32>(p.y,-p.x))*1.78;
        let d=abs(fract(tiles)-.5);
        let gap=smoothstep(.465,.49,max(d.x,d.y))*warp_fade(.12,aa);
        out.albedo=mix(s.tint*(.82+.31*warp_h21(floor(tiles))),vec3<f32>(.51,.35,.2),gap);
        if d.x+d.y>.82 { out.albedo=vec3<f32>(.09,.16,.17); }
    } else if s.kind==7u {
        let ripple=warp_noise(p*vec2<f32>(.29,1.67)+s.time*.05);
        out.albedo*=.80+.35*ripple;
        out.rough=.30;
    } else if s.kind==8u {
        let d=abs(fract((p+vec2<f32>(p.y,-p.x))*3.6)-.5);
        if max(d.x,d.y)<.19 { out.albedo=vec3<f32>(.76,.49,.20); }
    }
    return out;
}
