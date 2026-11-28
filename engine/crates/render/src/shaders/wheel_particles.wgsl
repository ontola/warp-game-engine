struct ParticleUniform {
    output_vp:mat4x4<f32>,depth_vp:mat4x4<f32>,shadow_vp:mat4x4<f32>,near_vp:mat4x4<f32>,
    camera_time:vec4<f32>,right_near:vec4<f32>,up:vec4<f32>,sun_dir:vec4<f32>,sun_color:vec4<f32>,
    ambient:vec4<f32>,shadow:vec4<f32>,size:vec4<f32>,
};
struct Particle {position_radius:vec4<f32>,velocity_born:vec4<f32>,normal_life:vec4<f32>,color_kind:vec4<f32>,params:vec4<f32>};
@group(0) @binding(0) var<uniform> fx:ParticleUniform;
@group(0) @binding(1) var<storage,read> births:array<Particle>;
@group(0) @binding(2) var<storage,read> order:array<u32>;
@group(0) @binding(3) var scene_depth:texture_depth_2d;
@group(0) @binding(4) var far_shadow:texture_depth_2d;
@group(0) @binding(5) var near_shadow:texture_depth_2d;
@group(0) @binding(6) var shadow_sampler:sampler_comparison;
struct ParticleVertex {
    @builtin(position) position:vec4<f32>,@location(0) uv:vec2<f32>,@location(1) world:vec3<f32>,
    @location(2) normal:vec3<f32>,@location(3) @interpolate(flat) id:u32,
    @location(4) @interpolate(flat) sunlight:f32,@location(5) @interpolate(flat) age:f32,
    @location(6) @interpolate(flat) fade:f32,
};
fn particle_shadow(map:texture_depth_2d,vp:mat4x4<f32>,texel:f32,p:vec3<f32>)->f32 {
    let c=vp*vec4<f32>(p+fx.sun_dir.xyz*texel,1.0);let uv=c.xy*vec2<f32>(0.5,-0.5)+0.5;
    if any(uv<vec2<f32>(0.0))||any(uv>vec2<f32>(1.0))||c.z<0.0||c.z>1.0{return 1.0;}
    let d=vec2<f32>(0.35)/vec2<f32>(textureDimensions(map));
    return 0.5*(textureSampleCompareLevel(map,shadow_sampler,uv-d,c.z)+textureSampleCompareLevel(map,shadow_sampler,uv+d,c.z));
}
fn particle_sun(p:vec3<f32>)->f32 {
    var s=particle_shadow(far_shadow,fx.shadow_vp,fx.shadow.x,p);
    if fx.shadow.z>0.5 {
        let c=fx.near_vp*vec4<f32>(p,1.0);
        if c.z>=0.0&&c.z<=1.0{let weight=1.0-smoothstep(0.45,0.95,length(c.xy));
            if weight>0.0{s=mix(s,particle_shadow(near_shadow,fx.near_vp,fx.shadow.y,p),weight);}}
    }
    return mix(1.0,s,fx.sun_dir.w);
}
fn spin(v:vec3<f32>,angle:f32)->vec3<f32>{
    let a=vec3<f32>(0.4364358,0.8728716,0.2182179);let c=cos(angle);let s=sin(angle);
    return v*c+cross(a,v)*s+a*dot(a,v)*(1.0-c);
}
fn rock_corner(i:u32,seed:f32,chip:bool)->vec3<f32>{
    let p=array<vec3<f32>,6>(vec3<f32>(0.,1.,0.),vec3<f32>(0.,-1.,0.),vec3<f32>(1.,0.,0.),vec3<f32>(0.,0.,1.),vec3<f32>(-1.,0.,0.),vec3<f32>(0.,0.,-1.))[i];
    if chip {
        // A split chip has an uneven rim and offset faces above and below it.
        let tilt=sin(seed+f32(i)*2.13);
        let side=cos(seed*1.61+f32(i)*3.57);
        return p*vec3<f32>(0.88,0.39,0.74)*(0.85+0.13*tilt)
            +vec3<f32>(0.22*side,0.13*tilt,0.19*tilt);
    }
    return p*vec3<f32>(0.75+0.22*sin(seed),0.66+0.15*cos(seed*1.7),0.9)*(0.85+0.15*sin(f32(i)*2.1+seed));
}
@vertex fn particle_vs(@builtin(vertex_index) v:u32,@builtin(instance_index) instance:u32)->ParticleVertex {
    let id=order[instance];let p=births[id];let age=max(0.0,fx.camera_time.w-p.velocity_born.w);let kind=u32(p.color_kind.w);
    let drag=p.params.z;let travel=(1.0-exp(-drag*age))/drag;
    var center=p.position_radius.xyz+p.velocity_born.xyz*travel-vec3<f32>(0.,p.params.y*(age/drag-travel/drag),0.);
    let angle=p.params.x+age*(7.0+2.0*sin(p.params.x));var offset=vec3<f32>(0.0);var normal=vec3<f32>(0.,1.,0.);var uv=vec2<f32>(0.0);
    let dust=kind==4u||kind==5u;let radius=p.position_radius.w*select(1.0,1.0+age*2.2,dust);
    // Sand flies as a loose spray of grains: a billboard speckled with grains.
    let sheet=kind==7u;
    if dust||kind==2u||sheet {
        let q=array<vec2<f32>,6>(vec2<f32>(-1.,-1.),vec2<f32>(1.,-1.),vec2<f32>(-1.,1.),vec2<f32>(-1.,1.),vec2<f32>(1.,-1.),vec2<f32>(1.,1.))[min(v,5u)];
        // Remaining vertices collapse to a point; only two dust/grass triangles.
        uv=select(vec2<f32>(0.0),q,v<6u);
        if dust||sheet {offset=(fx.right_near.xyz*uv.x+fx.up.xyz*uv.y)*radius;normal=normalize(fx.camera_time.xyz-center);}
        else {
            let width=(0.04+0.06*(1.0-uv.y))*uv.x;let bend=0.25*(uv.y*uv.y);
            offset=spin(vec3<f32>(width,uv.y,bend)*radius,angle);normal=spin(vec3<f32>(0.,0.,1.),angle);
        }
    } else {
        let face=v/3u;let side=face%4u;let a=rock_corner(select(0u,1u,face>=4u),p.params.x,kind==0u);
        let b=rock_corner(2u+side,p.params.x,kind==0u);let c=rock_corner(2u+(side+1u)%4u,p.params.x,kind==0u);
        offset=spin(array<vec3<f32>,3>(a,b,c)[v%3u]*radius,angle);
        normal=normalize(cross(b-a,c-a));normal*=select(-1.0,1.0,dot(normal,a+b+c)>0.0);normal=spin(normal,angle);
    }
    // Short-lived ballistic fragments disappear into their local contact plane.
    // This is not a rigid-body collision or a terrain collider query.
    var fade=1.0;
    if !dust&&!sheet {
        let clip=fx.output_vp*vec4<f32>(center,1.0);
        let w=max(clip.w,fx.right_near.w);
        let pixels_per_metre=abs((fx.output_vp*vec4<f32>(fx.up.xyz,0.0)).y)*0.5*fx.size.y/w;
        let radius_px=radius*pixels_per_metre;
        // A subpixel chip can cover part of a pixel. Only expand the base mesh.
        let grow=clamp(0.55/max(radius_px,1e-6),1.0,8.0);
        offset*=grow;
        fade=1.0/(grow*grow);

        let decay=exp(-drag*age);
        let velocity=p.velocity_born.xyz*decay-vec3<f32>(0.,p.params.y*(1.0-decay)/drag,0.);
        let streak=velocity/120.0;
        let delta=fx.output_vp*vec4<f32>(streak,0.0);
        let streak_px=length((delta.xy-clip.xy/w*delta.w)*fx.size.xy*(0.5/w));
        if streak_px>1e-4 {
            // Bound the shutter footprint in this view, including for chips moving
            // directly past the camera. It must never inherit the subpixel enlargement.
            let retained=min(1.0,clamp(2.0*radius_px,0.75,2.0)/streak_px);
            offset+=streak*(0.5*retained*select(-1.0,1.0,dot(offset,streak)>0.0));
            let width_px=2.0*radius_px*grow;
            fade*=width_px/(width_px+streak_px*retained);
        }
        if kind==0u&&dot(velocity,p.normal_life.xyz)<0.0 {
            let clearance=dot(center-p.position_radius.xyz,p.normal_life.xyz)+radius;
            fade*=smoothstep(0.0,2.0*radius,clearance);
        }
    }
    if !dust&&dot(center-p.position_radius.xyz,p.normal_life.xyz)< -radius {center=vec3<f32>(0.0);offset=vec3<f32>(0.0);}
    let world=center+offset;
    return ParticleVertex(fx.output_vp*vec4<f32>(world,1.0),uv,world,normal,id,particle_sun(center),age,fade);
}
@fragment fn particle_fs(input:ParticleVertex)->@location(0) vec4<f32>{
    let p=births[input.id];let kind=u32(p.color_kind.w);let dust=kind==4u||kind==5u;
    let clip=fx.depth_vp*vec4<f32>(input.world,1.0);let uv=clip.xy/clip.w*vec2<f32>(0.5,-0.5)+0.5;
    if clip.w<=0.0||any(uv<vec2<f32>(0.0))||any(uv>vec2<f32>(1.0)){discard;}
    let dims=vec2<i32>(textureDimensions(scene_depth));let pixel=clamp(vec2<i32>(uv*vec2<f32>(dims)),vec2<i32>(0),dims-1);
    let gap=fx.right_near.w/max(textureLoad(scene_depth,pixel,0),1e-9)-clip.w;if gap<=0.0{discard;}
    let lifetime=p.normal_life.w;let age=input.age;var alpha=p.params.w*input.fade*(1.0-smoothstep(lifetime*0.65,lifetime,age));
    // A piece a hand's width from the lens is far out of focus and fills the
    // screen as a sharp shard otherwise: fade debris out inside 1.5 m.
    if !dust {alpha*=smoothstep(0.3,1.5,distance(input.world,fx.camera_time.xyz));}
    var n=normalize(input.normal);var light=vec3<f32>(0.0);
    // Debris is a real convex mesh. Reject back faces explicitly so opaque
    // fragments cannot paint their hidden side over their visible front side.
    if !dust&&kind!=2u&&kind!=7u&&dot(n,fx.camera_time.xyz-input.world)<=0.0{discard;}
    if kind==7u {
        // Grains: a hashed speckle, denser in the middle of the clump.
        let q=input.uv;let cell=floor((q*0.5+0.5)*16.0)+vec2<f32>(p.params.x*13.0,p.params.x*7.0);
        let h=fract(sin(dot(cell,vec2<f32>(12.9898,78.233)))*43758.5453);
        let radial=max(0.0,1.0-dot(q,q));
        alpha*=select(0.0,1.0,h<radial*0.7)*clamp(gap/0.02,0.0,1.0);
        // Grains face every way: on average half of each is in the sun.
        light=(fx.ambient.rgb*0.8+fx.sun_color.rgb*0.5*input.sunlight)/3.14159265;
    } else if dust {
        let q=input.uv;let seed=p.params.x;
        // Smooth overlapping lobes retain density through the puff interior;
        // every outside edge tends continuously to zero, never a square cutout.
        let lobe=0.84+0.12*sin(q.x*4.2+seed)*sin(q.y*4.9-seed+age);
        let radial=max(0.0,1.0-dot(q,q)/(lobe*lobe));
        let detail=0.75+0.25*sin(q.x*7.3+q.y*3.7+seed)*sin(q.y*6.1-q.x*2.9+seed*1.4);
        alpha*=radial*radial*detail*smoothstep(0.0,0.06,age)*clamp(gap/max(0.12,p.position_radius.w*2.0),0.0,1.0);
        // Low-order, single-scattering appearance. Existing sun shadows keep
        // a dust cloud under trees from receiving an unoccluded sun highlight.
        let direction=normalize(fx.camera_time.xyz-input.world);let phase=(0.8+0.2*pow(max(0.0,dot(-direction,fx.sun_dir.xyz)),3.0))/12.5663706;
        light=fx.ambient.rgb/3.14159265+fx.sun_color.rgb*phase*input.sunlight;
    } else {
        if kind==2u {n=faceForward(n,normalize(input.world-fx.camera_time.xyz),n);}
        let sky=0.4+0.6*max(0.0,n.y);
        var sun=max(0.0,dot(n,fx.sun_dir.xyz));
        // Thin leaves let sunlight through: lit from behind they glow, not go black.
        if kind==2u {sun=max(sun,0.5*abs(dot(n,fx.sun_dir.xyz)));}
        light=(fx.ambient.rgb*sky+fx.sun_color.rgb*sun*input.sunlight)/3.14159265;
        alpha*=clamp(gap/max(0.005,p.position_radius.w*0.3),0.0,1.0);
    }
    if alpha<0.0001{discard;}
    return vec4<f32>(p.color_kind.rgb*light*alpha,alpha);
}
