// Composed after the normal scene-lighting source and meadow_common.wgsl.
// Only two extra storage bindings: packed root/owner data and shared recipes.
@group(2) @binding(0) var<uniform> meadow:MeadowSettings;
@group(2) @binding(1) var<storage,read> meadow_pool:array<u32>;
@group(2) @binding(2) var<storage,read> meadow_recipe:array<vec4<f32>>;
@group(2) @binding(3) var<uniform> meadow_draw:vec4<u32>;
// Nonzero only on the native multisampled meadow. Interpolate at covered
// samples so a thin blade cannot extrapolate its bright tip past the triangle.
override MEADOW_SPATIAL_WIDTH:f32=0.0;
struct MeadowVertex {
    @builtin(position) position:vec4<f32>,
    @location(0) @interpolate(perspective, centroid) world:vec3<f32>,
    @location(1) previous_world:vec3<f32>,
    @location(2) @interpolate(perspective, centroid) normal:vec3<f32>,
    @location(3) @interpolate(perspective, centroid) color:vec4<f32>,
    @location(4) @interpolate(flat) opacity:f32,
    // Windswept: tip before AO/clamping and t+1. Zero W selects legacy RGB.
    @location(5) @interpolate(perspective, centroid) blade_color:vec4<f32>,
    @location(6) @interpolate(flat) pigment:u32,
    @location(7) @interpolate(flat) unresolved:f32,
};
// Analytic source material helpers are shared by raster and visibility resolve.
// The basal baked colour is never clamped by the supported seasonal palette;
// multiplying it by four removes root AO. The tip/base ratio reconstructs the
// original (unclamped) tip without adding storage or losing dry-season values.
fn meadow_windswept_tip(base:vec3<f32>,anchor:vec3<f32>)->vec3<f32> {
    let original_base=mix(vec3<f32>(0.02,0.075,0.01),vec3<f32>(0.025,0.1,0.01),meadow_anchor_random(anchor,0x9e3779b9u));
    let original_tip=mix(vec3<f32>(0.65,0.8,0.25),vec3<f32>(0.8,0.9,0.4),meadow_anchor_random(anchor,0x7f4a7c15u));
    return base*(original_tip/original_base);
}
fn meadow_fragment_albedo(color:vec4<f32>,blade_color:vec4<f32>,pigment:u32,edits:vec3<f32>)->vec3<f32> {
    var base=color.rgb;
    if blade_color.w>0.0 {
        let t=clamp(blade_color.w-1.0,0.0,1.0);let t2=t*t;
        // Evaluate pigment and reference density-one AO at the interpolated
        // blade coordinate. Interpolating their baked product makes a coarse
        // triangle much brighter than the same material on six segments.
        base=clamp(mix(color.rgb,blade_color.rgb,t2*t2)*(0.25+0.75*t2),vec3<f32>(0.0),vec3<f32>(1.0));
        base*=meadow_unpack_tint(pigment)*edits;
    }
    return clamp(base,vec3<f32>(0.0),vec3<f32>(1.0));
}
fn meadow_read4(offset:u32)->vec4<f32> {
    return bitcast<vec4<f32>>(vec4<u32>(meadow_pool[offset],meadow_pool[offset+1u],meadow_pool[offset+2u],meadow_pool[offset+3u]));
}
fn meadow_source_owner(instance:u32,lod:u32,capacity:u32)->u32 {
    if lod>=3u || instance>=capacity || arrayLength(&meadow_pool)<meadow_pool_words(capacity,meadow.wind_history.w) {return 0xffffffffu;}
    return meadow_pool[capacity*meadow_plant_words(meadow.wind_history.w)+lod*capacity+instance];
}
fn meadow_windswept_source_pose(address:u32,anchor:vec4<f32>,root:vec4<f32>,yaw:vec4<f32>,sc:vec4<f32>,
    wind:MeadowBladeWind)->MeadowDeformed {
    let point=meadow_recipe[address];let normal=meadow_recipe[address+1u];
    let h=meadow_blade_coordinate(normal.w,anchor.w,meadow_rest_lean(anchor.xyz));
    return meadow_deform_blade_with_wind(point.xyz,normal.xyz,normal.xyz,anchor,root,yaw,sc,meadow,h,wind);
}
// Fold the wind-deformed blade in the terrain's tangent frame. The root
// remains attached, the width survives flattening, and the transformed
// length stays within the conservative placement/road-clearance sphere.
fn meadow_press_blade(world:vec3<f32>,pivot:vec3<f32>,yaw:vec4<f32>,root:vec4<f32>,stamp:u32)->vec4<f32> {
    if stamp==0u {return vec4<f32>(world,0.0);}
    let address=u32(meadow.dispatch.x)+stamp;
    let center=meadow_recipe[address];
    let pose=meadow_recipe[address+1u];
    let right=vec2<f32>(-pose.y,pose.x);
    let delta=pivot.xz-center.xz;
    let local=vec2<f32>(dot(delta,right),dot(delta,pose.xy));
    let edge=abs(local)-pose.zw;
    let fringe=clamp(meadow.support.y*root.w,0.5,1.3);
    let vertical=meadow_pressure_height(root.xyz-center.xyz,yaw.zw);
    let pressure=center.w*vertical*(1.0-smoothstep(0.06,fringe,max(edge.x,edge.y)));
    let across=clamp(local.x/pose.z,-1.0,1.0);
    let along=0.72-1.6*smoothstep(0.55,1.05,-local.y/pose.w);
    let push=right*(1.4*across)+pose.xy*along;
    let direction=push*inverseSqrt(max(0.01,dot(push,push)));
    let raw=meadow_ground_shear(world-pivot,-yaw.zw);
    let laid=raw.xz*0.42+direction*(max(0.0,raw.y)*0.90);
    let folded=vec3<f32>(laid.x,clamp(raw.y*0.06,0.0,0.04),laid.y);
    return vec4<f32>(mix(world,pivot+meadow_ground_shear(folded,yaw.zw),pressure),pressure);
}
// One implementation serves ordinary raster vertices and reconstruction of
// an actually visible primitive. Recipe indices, habitat and wind stay exact.
fn meadow_source_vertex(vertex:u32,owner:u32,lod:u32,capacity:u32)->MeadowVertex {
    var out:MeadowVertex;out.position=vec4<f32>(2.0,2.0,2.0,1.0);
    if lod>=3u || owner>=capacity || arrayLength(&meadow_pool)<meadow_pool_words(capacity,meadow.wind_history.w) {return out;}
    let offset=owner*meadow_plant_words(meadow.wind_history.w);let root=meadow_read4(offset);let yaw=meadow_read4(offset+4u);
    let owner_info=meadow_pool[offset+10u];
    let variant=owner_info&3u;if variant>=3u {return out;}
    let mesh=bitcast<vec4<u32>>(meadow_recipe[variant*3u+lod]);
    if vertex>=mesh.y {return out;}
    let address=MEADOW_RECIPE_VERTICES+(mesh.x+vertex)*4u;
    if address+3u>=arrayLength(&meadow_recipe) {return out;}
    let point=meadow_recipe[address];
    let anchor=meadow_recipe[address+3u];
    let pivot_world=meadow_yaw(anchor.xyz,yaw.xy);
    if !meadow_road_anchor_allowed(meadow_pool[offset+8u],bitcast<f32>(meadow_pool[offset+9u]),
        pivot_world.xz,root.xz+pivot_world.xz,meadow.grid.z) {return out;}
    // A far blade whose share others have taken over stops here, before wind.
    var widening=1.0;
    if anchor.w>0.0 && lod>0u {
        widening=meadow_blade_widening(vertex/3u,meadow_blade_share(root.xyz,root.w,view.cam));
        if widening<=0.0 {return out;}
    }
    let normal=meadow_recipe[address+1u];let color=meadow_recipe[address+2u];
    let branch=min(u32(max(point.w,0.0)),3u);
    var sc=vec4<f32>(0.0,1.0,0.0,1.0);
    var deformed:MeadowDeformed;var wind:MeadowBladeWind;
    if anchor.w>0.0 {
        wind=meadow_wind_at_anchor(anchor.xyz,root,yaw,meadow);
        deformed=meadow_windswept_source_pose(address,anchor,root,yaw,sc,wind);
    } else {
        sc=meadow_read4(offset+12u+branch*4u);
        deformed=meadow_deform_vertex(point.xyz,normal,normal.xyz,anchor,root,yaw,sc,meadow);
    }
    out.world=deformed.world;out.previous_world=deformed.previous_world;out.normal=deformed.normal;
    if anchor.w>0.0 && lod==0u && normal.w>0.0 && normal.w<1.0 {
        let current=meadow_lod_factor(root.xyz,root.w,view.cam.xyz);
        let prior_camera=select(view.cam.xyz,meadow.previous_camera.xyz,meadow.previous_camera.w>0.5);
        let previous=meadow_lod_factor(root.xyz,root.w,prior_camera);
        if max(current,previous)>0.0 {
            let stride=array<u32,3>(33u,3u,3u)[lod];
            let coarse=bitcast<vec4<u32>>(meadow_recipe[variant*3u+1u]);
            let first=MEADOW_RECIPE_VERTICES+(coarse.x+(vertex/stride)*3u)*4u;
            if first+11u>=arrayLength(&meadow_recipe) {return out;}
            let left=meadow_windswept_source_pose(first,anchor,root,yaw,sc,wind);
            let right=meadow_windswept_source_pose(first+4u,anchor,root,yaw,sc,wind);
            let tip=meadow_windswept_source_pose(first+8u,anchor,root,yaw,sc,wind);
            let morphed=meadow_morph_pose(deformed,left,right,tip,
                meadow_coarse_weights(vertex,stride,normal.w),vec2<f32>(current,previous));
            out.world=morphed.world;out.previous_world=morphed.previous_world;out.normal=morphed.normal;
        }
    }
    if widening!=1.0 && normal.w<=0.0 {
        // Both base corners lie on the ground about the fixed root, where the
        // wind angle is zero, so the width scales about it and the tip stays.
        let base=root.xyz+meadow_ground_shear(pivot_world,yaw.zw);
        out.world=base+(out.world-base)*widening;
        out.previous_world=base+(out.previous_world-base)*widening;
    }
    if owner_info>3u {
        let pivot=root.xyz+meadow_ground_shear(pivot_world,yaw.zw);
        let pressed=meadow_press_blade(out.world,pivot,yaw,root,(owner_info>>2u)&32767u);
        out.world=pressed.xyz;
        out.previous_world=meadow_press_blade(out.previous_world,pivot,yaw,root,owner_info>>17u).xyz;
        let flat_normal=meadow_ground_normal(vec3<f32>(0.0,1.0,0.0),yaw.zw);
        out.normal=meadow_safe_normal(mix(out.normal,flat_normal,pressed.w));
    }
    let pigment=meadow_unpack_tint(meadow_pool[offset+11u]);
    // A small, continuous blade pigment gradient survives source LOD cuts.
    // The actual shared scene lighting below still determines shade and sun.
    let height=clamp(point.y/max(meadow.shape.z,0.001),0.0,1.0);
    let blade_tint=select(mix(vec3<f32>(0.91,0.94,0.86),vec3<f32>(1.10,1.04,0.98),height),vec3<f32>(1.0),anchor.w>0.0);
    out.color=vec4<f32>(color.rgb*pigment*blade_tint*meadow.edits.rgb,color.w);
    out.blade_color=vec4<f32>(0.0);out.pigment=0u;
    if anchor.w>0.0 && meadow_recipe[0].w<0.5 {
        // The authored 6/1/1-segment cuts retain one contiguous triangle
        // stream per blade (33/3/3 vertices), including its basal colour.
        let stride=array<u32,3>(33u,3u,3u)[lod];
        let first=(vertex/stride)*stride;
        let root_color=meadow_recipe[MEADOW_RECIPE_VERTICES+(mesh.x+first)*4u+2u].rgb;
        let base=root_color*4.0;
        out.color=vec4<f32>(base,color.w);
        out.blade_color=vec4<f32>(meadow_windswept_tip(base,anchor.xyz),normal.w+1.0);
        out.pigment=meadow_pool[offset+11u];
        if MEADOW_SPATIAL_WIDTH>0.0 {
            // The projected mean width of the tapered triangle is half its
            // basal width. Keep the weight constant across the tuft and LODs.
            let z=max((view.view_proj*vec4<f32>(root.xyz,1.0)).w,0.001);
            let pixels=0.5*MEADOW_SPATIAL_WIDTH*root.w*view.cam.w/z;
            out.unresolved=1.0-smoothstep(0.25,1.5,pixels);
        }
    }
    out.opacity=1.0-smoothstep(meadow.shape.w,meadow.range.x,meadow_source_distance(root.xyz-view.cam.xyz,meadow.lods[0].w));
    if meadow.support.z>0.5 {out.opacity=1.0;}
    out.position=view.view_proj*vec4<f32>(out.world,1.0);return out;
}
@vertex
fn meadow_vs(@builtin(vertex_index) vertex:u32,@builtin(instance_index) instance:u32)->MeadowVertex {
    let owner=meadow_source_owner(instance,meadow_draw.x,meadow_draw.y);
    return meadow_source_vertex(vertex,owner,meadow_draw.x,meadow_draw.y);
}
@fragment fn meadow_depth_fs(in:MeadowVertex) {
    // True source triangles have no photo alpha. The very same geometry and
    // opacity condition are used by the nearest-depth lighting pass.
    if in.opacity<=0.0 {discard;}
}
fn meadow_headlights(p:vec3<f32>,n:vec3<f32>,v:vec3<f32>,base:vec3<f32>,rough:f32)->vec3<f32> {
    let f0=vec3<f32>(0.04);
    let specular_weight=clamp(env_brdf(f0,rough,max(dot(n,v),1e-4)),vec3<f32>(0.0),vec3<f32>(1.0));
    let budget=clamp(base,vec3<f32>(0.0),vec3<f32>(1.0))*(1.0-specular_weight)/PI;
    var result=vec3<f32>(0.0);
    for(var index=0u;index<incident_light_count(p);index++) {
        let towards=incident_light_position(index)-p;
        let bias=n*select(-1.0,1.0,dot(n,towards)>=0.0);
        let lamp=incident_light_sample(index,p,bias);
        if all(lamp.irradiance==vec3<f32>(0.0)) {continue;}
        let ndl=dot(n,lamp.direction);
        result+=lamp.irradiance*(budget*(0.75*max(ndl,0.0)+0.25*max(-ndl,0.0))+ggx(n,v,lamp.direction,rough,f0));
    }
    return result;
}
fn meadow_color_with_geometric(in:MeadowVertex,geometric:vec3<f32>)->vec4<f32> {
    if in.opacity<=0.0 {discard;}
    let p=in.world;let v=meadow_safe_normal(view.cam.xyz-p);
    var n=meadow_safe_normal(in.normal);if dot(n,v)<0.0 {n=-n;}
    let geo_n=geometric*select(-1.0,1.0,dot(geometric,n)>=0.0);
    var base=meadow_fragment_albedo(in.color,in.blade_color,in.pigment,meadow.edits.rgb);
    let rough=clamp(in.color.w,0.04,1.0);
    // At grazing angles the tips hide most of the darker lower blade.
    // Approach the turf's mean pigment as the procedural meadow fades,
    // including on single-sampled paths where unresolved is zero.
    let turf=select(0.0,1.0-in.opacity,meadow.lods[0].w!=0u);
    let weight=max(0.85*in.unresolved,smoothstep(0.0,0.70,turf));
    if weight>0.0 && in.blade_color.w>0.0 {
        // Integrate pigment and occlusion over 2*(1-t), the same source
        // area as meadow_windswept::mean_albedo. Retain the local tint.
        let mean=in.color.rgb*0.375+(in.blade_color.rgb-in.color.rgb)*(1.0/60.0+3.0/112.0);
        let tinted_mean=mean*meadow_unpack_tint(in.pigment)*meadow.edits.rgb;
        // Interpolate in perceptual space: linear RGB interpolation lets
        // small bright tips wash out the lower blade before tone mapping.
        let average=clamp(tinted_mean,vec3<f32>(0.0),vec3<f32>(1.0));
        let filtered=mix(sqrt(base),sqrt(average),weight);
        base=filtered*filtered;
    }
    let l=light.sun_dir.xyz;var shadow=1.0;
    if light.sun_dir.w>0.0 {
        shadow=mix(1.0,shadow_at_surface(p,n*sign(dot(n,l)+1e-4),geo_n,0.0),light.sun_color.w);
        shadow*=cloud_sun_transmittance(p,l,light.clouds,light.cloud_motion);
    }
    let sun_e=light.sun_color.rgb*light.sun_dir.w*shadow;
    let sky_vis=sky_visibility(p,n);let back_sky_vis=sky_visibility(p,-n);
    let refl=reflect(-v,n);let contact=contact_visibility(p+n*0.025,n,refl,0xffffffffu);
    let bounce=gi.bounce.rgb*(gi.bounce.w*sky_vis+light.sun_dir.w*max(light.sun_dir.y,0.0)*shadow);
    var reflection_vis=sky_vis;if rough<0.55 {reflection_vis=reflected_visibility(p,n,refl);}
    let front_ambient=(sky_irradiance(n)*sky_vis+bounce*(1.0-sky_vis))*contact.x;
    let back_ambient=(sky_irradiance(-n)*back_sky_vis+bounce*(1.0-back_sky_vis))*contact.x;
    let spec_contact=mix(contact.y,contact.x,smoothstep(0.08,0.6,rough));
    let env=mix(bounce/PI,environment(refl,rough,bounce),reflection_vis)*spec_contact;
    let response=thin_foliage_response(base,n,v,rough,1.0,0.0,sun_e,front_ambient,back_ambient,env);
    let direct=response.direct+meadow_headlights(p,n,v,base,rough);
    let style = styled_light(-1, 64u, p, n, base, direct+response.indirect+response.specular, shadow);
    var rad=apply_distance_fog(style.radiance,distance(p,view.cam.xyz),-v);
    if light.sky.z>0.5 && light.sky.z<1.5 {rad=vec3<f32>(sky_vis)*6000.0;}
    else if light.sky.z>1.5 && light.sky.z<2.5 {rad=base*6000.0;}
    else if light.sky.z>2.5 && light.sky.z<3.5 {rad=direct;}
    else if light.sky.z>3.5 && light.sky.z<4.5 {rad=response.indirect;}
    else if light.sky.z>4.5 && light.sky.z<5.5 {rad=response.specular;}
    else if light.sky.z>5.5 && light.sky.z<6.5 {rad=vec3<f32>(contact.x)*6000.0;}
    else if light.sky.z>6.5 && light.sky.z<7.5 {rad=vec3<f32>(reflection_vis)*6000.0;}
    return vec4<f32>(rad*in.opacity,in.opacity);
}
fn meadow_color(in:MeadowVertex)->vec4<f32> {
    // Source geometry derivatives must be evaluated before any rejection.
    // Surface-cache fragments supply their sampled source normal instead:
    // derivatives of nearest atlas sample positions are not face geometry.
    let geometric=meadow_safe_normal(cross(dpdx(in.world),dpdy(in.world)));
    return meadow_color_with_geometric(in,geometric);
}
@fragment fn meadow_fs(in:MeadowVertex)->@location(0) vec4<f32> {return meadow_color(in);}
struct MeadowMotionOut {@location(0) color:vec4<f32>,@location(1) reprojection:vec4<f32>};
@fragment fn meadow_motion_fs(in:MeadowVertex)->MeadowMotionOut {
    var out:MeadowMotionOut;out.color=meadow_color(in);
    // The exact nearest source surface, before jitter removal/projection by
    // motion.wgsl. First-frame history has zero delta but still valid depth.
    out.reprojection=vec4<f32>(in.previous_world-in.world,distance(in.world,view.cam.xyz));return out;
}
