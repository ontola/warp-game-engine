const PI:f32=3.14159265;
// A full head of hair (16384), a beard (14000), brows and lashes (7480).
const STRAND_LIMIT:u32=37864u;
// A grown strand is a curve through its ten points, two segments to each
// span: 19 pairs of edges and the two that join the strips.
const GROWN_VERTICES:u32=40u;
const VERTICES_PER_HEAD:u32=STRAND_LIMIT*GROWN_VERTICES;
// A small head needs no curve between the ten points of a strand, and not
// every strand: a share of them, each as much wider, as long as they stay
// about half a pixel wide.
const COARSE_VERTICES:u32=22u;
fn strand_share(head_pixels:f32)->f32 {return clamp(head_pixels/330.,.125,1.);}
fn grown_vertices(share:f32)->u32 {return select(GROWN_VERTICES,COARSE_VERTICES,share<.6);}
struct Groom { fit:mat4x4<f32>, weights:vec4<f32>, tint:vec4<f32>, info:vec4<u32> }
struct Rows { x:vec4<f32>, y:vec4<f32>, z:vec4<f32> }
struct Owner { r:Rows, sphere:vec4<f32>, first:u32, count:u32, scale:f32, flags:u32 }
struct HairView { vp:mat4x4<f32>, focal:f32, slot:u32, clock:f32, heads:u32 }
@group(0) @binding(0) var<uniform> cam:HairView;
@group(0) @binding(1) var<storage,read> heads:array<Groom>;
@group(0) @binding(2) var<storage,read> owners:array<Owner>;
@group(0) @binding(3) var<storage,read> bones:array<Rows>;
@group(0) @binding(4) var<storage,read_write> arguments:array<vec4<u32>>;
// Grown hair (assets warp_hair::packed): ten points per strand. A groom of
// style 3 draws these; info.w is its first strand, weights.x how many it
// has, weights.y how wide they are drawn, weights.z the jaw's bone,
// weights.w the head's size in pixels from which they start to show.
@group(0) @binding(9) var<storage,read> grown:array<vec4<u32>>;
fn grown_at(i:u32)->vec3f {
    let q=grown[i].xy;
    return .5*vec3f(unpack2x16snorm(q.x),unpack2x16snorm(q.y).x)+vec3f(0.,.85,0.);
}
// Optical depth of hair and head towards +x -x +y -y and +z -z.
struct Within { a:vec4f, b:vec2f }
fn grown_within(i:u32)->Within {
    let a=unpack4x8unorm(grown[i].z); let b=unpack4x8unorm(grown[i].w).xy;
    return Within(64.*a*a,64.*b*b);
}
struct Grown { fibre:Fibre, lengthwise:f32, within:Within, hash:f32, free:f32, part:u32, ride:vec3f }
fn grown_fibre(vid:u32,first:u32,width:f32,share:f32)->Grown {
    let vertices=grown_vertices(share);
    let edge=clamp(vid%vertices,1u,vertices-2u)-1u;
    let side=select(-1.,1.,edge%2u==1u);
    let half_step=edge/2u*select(1u,2u,vertices==COARSE_VERTICES);
    let k=min(half_step/2u,8u);
    let f=.5*f32(half_step-2u*k);
    let base=(first+vid/vertices)*10u;
    let p0=grown_at(base+max(k,1u)-1u); let p1=grown_at(base+k);
    let p2=grown_at(base+k+1u); let p3=grown_at(base+min(k+2u,9u));
    // Catmull-Rom, so a coil is round and a long hair has no corners.
    let m1=.5*(p2-p0); let m2=.5*(p3-p1);
    let c=-3.*p1+3.*p2-2.*m1-m2; let d=2.*p1-2.*p2+m1+m2;
    var p=((d*f+c)*f+m1)*f+p1;
    let along=(3.*d*f+2.*c)*f+m1;
    // A strand cut short repeats its last point: no direction, no width.
    let tangent=along*inverseSqrt(max(dot(along,along),1.e-12));
    let normal=normalize(p-vec3<f32>(0.,.925,-.008));
    let t=(f32(k)+f)/9.;
    let hash=strand_hash(base);
    let radius=mix(.00013,.00024,hash)*(1.-.9*t*t*t)*width*unpack4x8unorm(grown[base].w).w/share;
    // Nearby locks share a gust. Use distance from the root, so a cut
    // strand's repeated endpoint stays coincident and short cuts stay still.
    let root=grown_at(base);
    let reach=length(p-root);
    let free=smoothstep(.03,.16,reach)*(1.-smoothstep(.88,.96,p.y));
    let phase=cam.clock*1.9+root.x*17.+root.z*11.-reach*6.;
    p+=free*vec3f(.004*sin(phase)+.0015*sin(2.4*phase),0.,.002*cos(phase));
    let w0=grown_within(base+k); let w1=grown_within(base+k+1u);
    let within=Within(mix(w0.a,w1.a,f),mix(w0.b,w1.b,f));
    let tone=grown[base].y>>16u;
    let tint=f32(tone&255u)/127.5+2.*f32((tone>>8u)&15u);
    // What it moves with: the jaw (0), its brow (1) or its lid (2).
    let part=tone>>14u;
    var ride=vec3f(unpack4x8unorm(grown[base].w).z,0.,0.);
    if part==2u {
        // The tip of a lash comes down further than its root: it turns.
        ride=vec3f(unpack4x8snorm(grown[base].w).z,unpack4x8snorm(grown[base+1u].w).z,unpack4x8snorm(grown[base+2u].w).z)*(1.+.6*t);
    }
    // A lash is as thin as a hair of a brow and tapers all the way.
    let thin=select(select(1.,1.1-.6*t,part==1u),.8*(1.-.45*t),part==2u);
    return Grown(Fibre(p,normal,cross(tangent,normal),tangent,tint,side,radius*thin,1.),t,within,hash,free,part,ride);
}
// Where the head has a point of grown hair, before the body's own place: a
// beard goes with the jaw, brows and lashes with the bones before it
// (warp_human FaceRig: six of the lids, two smiles, two brows, the jaw).
fn grown_world(g:Groom,own:Grown)->vec4f {
    let p=g.fit*vec4f(own.fibre.p,1.);
    let head=affine(bones[g.info.y],p);
    let jaw=u32(g.weights.z);
    if own.part==2u {
        return head+own.ride.x*(affine(bones[jaw-10u],p)-head)+own.ride.y*(affine(bones[jaw-8u],p)-head)
            +own.ride.z*(affine(bones[jaw-6u],p)-head);
    }
    if own.ride.x==0. {return head;}
    if own.part==1u {return mix(head,affine(bones[jaw-select(2u,1u,p.x>0.)],p),.5*own.ride.x);}
    return mix(head,affine(bones[jaw],p),own.ride.x);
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
// lag.w: the share of its strands the head draws in this view (choose).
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
// Only hair grown from the scalp: a helmet's wearer has brows and lashes left.
fn casts(g:Groom)->bool {return g.info.z==3u && g.weights.w<=4.;}
@compute @workgroup_size(32) fn choose(@builtin(global_invocation_id) gid:vec3<u32>) {
    let i=gid.x; if i>=cam.heads{return;}
    let g=heads[i]; let owner=owners[g.info.x];
    let world=affine(owner.r,affine(bones[g.info.y],g.fit*vec4<f32>(0.,.94,0.,1.)));
    // The camera's pass moves the springs, once a view; a sun map does not.
    if g.info.z>=3u && cam.slot<16u {
        let point=affine(owner.r,affine(bones[g.info.y],g.fit*vec4f(0.,.965,.059,1.)));
        step_hair(i,point.xyz,g.info.z);
    }
    let clip=cam.vp*world;
    // How far hair reaches from the middle of the head, in this view: in a
    // close-up the middle can be well out of the picture.
    let reach=.4*vec2f(length(vec3f(cam.vp[0].x,cam.vp[1].x,cam.vp[2].x)),length(vec3f(cam.vp[0].y,cam.vp[1].y,cam.vp[2].y)));
    var count=0u;
    var share=1.;
    // A sun map (slot 16 and up) takes every head in it, also one hidden
    // from its own player's view.
    let sun=cam.slot>=16u;
    if owner.count>0u && (sun || (owner.flags & (256u<<cam.slot))==0u) && clip.w>.08 && all(abs(clip.xy)<vec2f(clip.w)+reach) {
        let head_pixels=.24*cam.focal/clip.w;
        let close_bob=select(0.,10240.*smoothstep(130.,280.,head_pixels),g.info.z==1u);
        count=u32(6144.*smoothstep(24.,142.,head_pixels)+close_bob);
        // Grown hair has no groom mesh under it: every strand it has, from
        // as far as a head is a few pixels.
        if g.info.z>=4u {count=u32(1536.*smoothstep(8.,56.,head_pixels)+4608.*smoothstep(116.,210.,head_pixels));}
        if g.info.z==3u {
            share=strand_share(head_pixels);
            count=u32(g.weights.x*share*smoothstep(g.weights.w,4.*g.weights.w,head_pixels));
        }
        // Only grown hair casts its strands (the others have a groom mesh
        // that does): a share of them, drawn a texel wide.
        if sun {
            share=SUN_SHARE;
            count=select(0u,u32(g.weights.x*share*smoothstep(4.,40.,head_pixels)),casts(g));
        }
    }
    // For the vertices of this view's draw, which follows.
    if g.info.z>=3u {springs[i].lag.w=share;}
    arguments[i]=vec4<u32>(count*select(FIBRE_VERTICES,grown_vertices(share),g.info.z==3u),1u,i*VERTICES_PER_HEAD,0u);
}
// The colour of a strand: the head's to the power `pigment`, or greyed, in
// the strand's own shade.
fn strand_dye(g:Groom,tint:f32,pigment:f32)->vec3f {
    let grey=floor(tint*.5);
    return mix(pow(max(g.tint.rgb,vec3f(1.e-4)),vec3f(pigment)),vec3f(.72,.71,.69),grey/8.)*(tint-2.*grey);
}
// The share of a head's strands that cast into a sun map.
const SUN_SHARE:f32=.25;
// Into a sun map (cam.vp its projection, cam.focal its texels per metre):
// a ribbon across the sun's direction, at least a texel wide, so a strand
// far thinner than a texel still lands in the map.
@vertex fn strand_shadow(@builtin(vertex_index) id:u32)->@builtin(position) vec4<f32> {
    let g=heads[id/VERTICES_PER_HEAD]; let r=owners[g.info.x].r; let b=bones[g.info.y];
    let own=grown_fibre(id%VERTICES_PER_HEAD,g.info.w,SUN_SHARE*g.weights.y,SUN_SHARE);
    let f=own.fibre;
    let world=affine(r,grown_world(g,own));
    let lag=.75*own.free*poses_hair[id/VERTICES_PER_HEAD].lag.xyz;
    let tangent=affine(r,affine(b,g.fit*vec4<f32>(f.tangent,0.))).xyz;
    let towards=vec3<f32>(cam.vp[0].z,cam.vp[1].z,cam.vp[2].z);
    let projected=cross(towards,tangent);
    let across=projected*inverseSqrt(max(dot(projected,projected),1.e-12));
    // Fair hair passes on most of the light it meets (`through`). The map
    // holds only what stops it: the lighter the hair, the fewer hairs.
    let dye=strand_dye(g,f.tint,1.);
    let stops=step(fract(own.hash*61.7),1.-.72*sqrt(clamp(dot(dye,vec3f(.2126,.7152,.0722)),0.,1.)));
    // A lash a texel wide would darken the whole hollow under the eye.
    let radius=max(f.radius*length(g.fit[1].xyz),.5/cam.focal)*step(1.e-6,dot(tangent,tangent))*select(stops,0.,own.part==2u);
    return cam.vp*vec4<f32>(world.xyz+lag+across*(f.side*radius),1.);
}
struct StrandOut {
    @builtin(position) clip:vec4<f32>, @location(0) world:vec3<f32>, @location(1) normal:vec3<f32>,
    @location(2) color:vec3<f32>, @location(3) tangent:vec3<f32>,
    // Side of the ribbon, how much of its pixels it covers, the crowd cuts'
    // own exposure (2: a hair of a brow or a lash), and which strand it is (0 to 1).
    @location(4) edge:vec4<f32>,
    // Grown hair: optical depth towards the sun (-1 for the crowd's cuts)
    // and the irradiance of the sky that reaches it, per unit of tint.
    @location(5) within:vec4<f32>,
}
// Metres the coloured strands are drawn in front of the depth they are
// tested against: hair this close behind the front of the mass still shows.
override AHEAD:f32=0.;
// Light that has gone through hair is scattered on more than it is
// swallowed when the hair is fair: it dims less and takes the hair's tint.
fn through(depth:f32,tint:vec3f)->vec3f {
    return exp(-depth*(1.-.72*sqrt(clamp(tint,vec3f(0.),vec3f(1.)))));
}
@vertex fn player_strand(@builtin(vertex_index) id:u32)->StrandOut {
    let g=heads[id/VERTICES_PER_HEAD]; let r=owners[g.info.x].r; let b=bones[g.info.y];
    var f:Fibre;
    var lengthwise:f32;
    var own:Grown;
    let is_grown=g.info.z==3u;
    if is_grown {own=grown_fibre(id%VERTICES_PER_HEAD,g.info.w,g.weights.y,poses_hair[id/VERTICES_PER_HEAD].lag.w);f=own.fibre;lengthwise=own.lengthwise;}
    else {
        let vid=id%VERTICES_PER_HEAD;
        f=grow_strand(vid,g.info.z,g.info.w,g.weights,cam.clock);
        lengthwise=f32(strip_point(vid))/9.;
        own.hash=strand_hash(g.info.w+vid/FIBRE_VERTICES);
    }
    var world=affine(r,affine(b,g.fit*vec4<f32>(f.p,1.)));
    if is_grown {world=affine(r,grown_world(g,own));}
    if g.info.z>=4u {
        let free=select(1.-smoothstep(.75,.95,f.p.y),smoothstep(.05,.101,length(f.p-vec3f(0.,.943,-.005))),g.info.z==4u);
        world+=vec4f(poses_hair[id/VERTICES_PER_HEAD].lag.xyz*free,0.);
    }
    // Hanging hair trails the head; short hair is not free to.
    if is_grown {world+=vec4f(.75*own.free*poses_hair[id/VERTICES_PER_HEAD].lag.xyz,0.);}
    let normal=normalize(affine(r,affine(b,g.fit*vec4<f32>(f.normal,0.))).xyz);
    let axis=affine(r,affine(b,g.fit*vec4<f32>(f.tangent,0.))).xyz;
    let tangent=axis*inverseSqrt(max(dot(axis,axis),1.e-12));
    let eye=normalize(view.cam.xyz-world.xyz);
    let projected=cross(eye,tangent);
    let across=projected*inverseSqrt(max(dot(projected,projected),1.e-8));
    let pixel=max((cam.vp*world).w,.01)/cam.focal;
    let detail=smoothstep(116.,210.,.24*cam.focal/max(.08,(cam.vp*world).w));
    let radius=f.radius*length(g.fit[1].xyz)*select(1.,mix(1.,select(.31,.67,g.info.z==4u),detail),g.info.z>=4u);
    let filtered=max(radius,.76*pixel);
    let edge=world.xyz+across*(f.side*filtered)+eye*AHEAD;
    // No two hairs of a head hold as much pigment.
    let dye=strand_dye(g,f.tint,select(1.,.86+.28*own.hash,is_grown));
    var shade=mix(.66,1.08,smoothstep(0.,.78,lengthwise));
    var within=vec4f(-1.,0.,0.,0.);
    if is_grown {
        // The mass itself shades the roots.
        shade=mix(.88,1.06,lengthwise);
        // The head's axes in the world, to read the depths by.
        let x=normalize(affine(r,affine(b,g.fit*vec4f(1.,0.,0.,0.))).xyz);
        let y=normalize(affine(r,affine(b,g.fit*vec4f(0.,1.,0.,0.))).xyz);
        let z=normalize(affine(r,affine(b,g.fit*vec4f(0.,0.,1.,0.))).xyz);
        let s=vec3f(dot(light.sun_dir.xyz,x),dot(light.sun_dir.xyz,y),dot(light.sun_dir.xyz,z));
        let q=own.within;
        let toward=vec3f(select(q.a.y,q.a.x,s.x>0.),select(q.a.w,q.a.z,s.y>0.),select(q.b.y,q.b.x,s.z>0.));
        // The sky through each of the six sides: its mean and its slope
        // (the first four harmonics), dimmed by what is in the way.
        let sides=array<f32,6>(q.a.x,q.a.y,q.a.z,q.a.w,q.b.x,q.b.y);
        var axes=array<vec3f,6>(x,-x,y,-y,z,-z);
        // The ground's return, as of every surface (shade.wgsl
        // surface_bounce): sun and sky off a middling ground.
        let ground=.16*(.886227*light.sh[0].rgb+1.023328*light.sh[1].rgb+light.sun_color.rgb*light.sun_dir.w*max(light.sun_dir.y,0.));
        var sky=vec3f(0.);
        for (var i=0u;i<6u;i++) {
            let n=axes[i];
            let e=.886227*light.sh[0].rgb+1.023328*(light.sh[3].rgb*n.x+light.sh[1].rgb*n.y+light.sh[2].rgb*n.z);
            // A hair at the surface has one side open and four half: together
            // they make the light on a surface facing out.
            sky+=mix(ground,max(e,vec3f(0.)),.5+.5*n.y)*through(sides[i],dye)*.3;
        }
        within=vec4f(dot(s*s,toward),sky);
    }
    // Long locks leave the scalp together. Attenuate reflected light
    // as well as pigment at the part. Curls use their own radial exposure.
    let roots=select(1.,mix(.38,1.,smoothstep(0.,.32,lengthwise)),g.info.z>=5u);
    return StrandOut(cam.vp*vec4<f32>(edge,1.),world.xyz,normal,dye*shade,tangent,
        vec4<f32>(f.side,radius/filtered,select(f.exposure*roots,2.,is_grown && own.part!=0u),own.hash),within);
}
// The front of the hair, solid and in the depth buffer: a strand thinner
// than a pixel is in it or not as a whole, as often as it covers its pixels.
@fragment fn strand_front(v:StrandOut)->@location(0) vec4<f32> {
    // Brows and lashes are single hairs on bright skin, not a mass: soft only.
    if v.edge.z>1.5 || abs(v.edge.x)>.7 || .88*v.edge.y<v.edge.w {discard;}
    return vec4f(strand_radiance(v),1.);
}
// And the strands within AHEAD of it, soft at their edges.
@fragment fn strand_light(v:StrandOut)->@location(0) vec4<f32> {
    let alpha=.88*v.edge.y*(1.-smoothstep(.26,1.,abs(v.edge.x)));
    return alpha*vec4f(strand_radiance(v),1.);
}
fn strand_radiance(v:StrandOut)->vec3f {
    let n=normalize(v.normal);
    let grown_hair=v.within.x>=0.;
    // The sun map holds this head and its hair as well, too coarse to shade
    // hair by. The strands carry that themselves: look past them.
    let from_=select(v.world+n*.03,v.world+light.sun_dir.xyz*.32,grown_hair);
    let sc=light.shadow_view_proj*vec4<f32>(from_,1.);
    let q=sc.xyz/sc.w;
    var visibility=1.;
    if all(abs(q.xy)<vec2<f32>(1.)) && q.z>0. && q.z<1. {
        visibility=mix(1.,textureSampleCompareLevel(shadow_tex,shadow_samp,q.xy*vec2<f32>(.5,-.5)+.5,q.z),light.sun_color.w);
    }
    var tangent=normalize(v.tangent);
    let eye=normalize(view.cam.xyz-v.world);
    let pigment=mix(v.color,vec3<f32>(dot(v.color,vec3<f32>(.3,.59,.11))),.12);
    let lux=light.sun_dir.w*visibility;
    let longitudinal=dot(tangent,light.sun_dir.xyz);
    let across=sqrt(max(.03,1.-longitudinal*longitudinal));
    var radiance:vec3f;
    if grown_hair {
        // No hair lies exactly along its lock: tilt each a little its own
        // way, and the highlight breaks into strands.
        tangent=normalize(tangent+n*.16*(v.edge.w-.5));
        // A brow is dry and lies every way: it shines less than combed hair.
        let sheen=hair_reflection(tangent,n,eye,light.sun_dir.xyz,pigment)*select(1.,.22,v.edge.z>1.5);
        let sun=lux*light.sun_color.rgb;
        let room=vec3f(light.fog_sampling.z);
        // The sky's own reflection off the hairs: all that is seen of
        // black hair in the shade.
        radiance=(select(.055,.012,v.edge.z>1.5)*v.within.yzw+pigment*(v.within.yzw+room+.62*across*sun*through(v.within.x,v.color))+sheen*sun*exp(-v.within.x))/PI;
    } else {
        let wrap=(.19+.81*max(0.,dot(n,light.sun_dir.xyz)))*across;
        let ambient=max(light.sh[0].rgb*.282095,vec3<f32>(light.fog_sampling.z));
        let sheen=hair_reflection(tangent,n,eye,light.sun_dir.xyz,pigment);
        radiance=v.edge.z*(pigment*ambient+(pigment*wrap+sheen)*lux*light.sun_color.rgb)/PI;
    }
    let ray=v.world-view.cam.xyz; let d=length(ray);
    return apply_distance_fog(radiance,d,ray/max(d,.001));
}
