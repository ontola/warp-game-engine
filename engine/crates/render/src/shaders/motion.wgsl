struct MotionUniform {
    inverse_current: mat4x4<f32>, current: mat4x4<f32>, previous: mat4x4<f32>,
    camera: vec4<f32>, size: vec4<f32>, flags: vec4<u32>,
    grass: vec4<f32>,
    // Skin table start (vec4s into previous_wind), cluster-vertex and
    // triangle region starts (words into topology), skinned actor count.
    skin: vec4<u32>,
};
struct Instance {
    r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>, sphere: vec4<f32>,
    first_cluster: u32, cluster_count: u32, scale: f32, flags: u32,
};
@group(0) @binding(0) var<uniform> motion: MotionUniform;
@group(0) @binding(1) var<storage,read> current_instances: array<Instance>;
@group(0) @binding(2) var<storage,read> previous_instances: array<Instance>;

// Address/deformation composition is shared in virtual_member.wgsl.
fn current_at(id: u32) -> Instance {
    if (id & VIRTUAL_MEMBER) == 0u { return current_instances[id]; }
    let owner = current_instances[member_owner(id)];
    return compose_member(owner, current_instances[member_template(owner,id)]);
}
fn previous_at(id: u32) -> Instance {
    if (id & VIRTUAL_MEMBER) == 0u { return previous_instances[id]; }
    let owner = previous_instances[member_owner(id)];
    return compose_member(owner, previous_instances[member_template(owner,id)]);
}
@group(0) @binding(3) var<storage,read> current_wind: array<vec4<f32>>;
// Previous wind per slot, then the skin table (count, then per actor:
// owner, first vertex, vertex count, vec4 offset of its previous vertices),
// then last frame's skinned vertices (two vec4s each, Vertex layout).
@group(0) @binding(4) var<storage,read> previous_wind: array<vec4<u32>>;
@group(0) @binding(5) var<storage,read> visible: array<vec2<u32>>;
@group(0) @binding(6) var visibility: texture_2d<u32>;
@group(0) @binding(7) var opaque_depth: texture_depth_2d;
@group(0) @binding(8) var grass_metadata: texture_2d<u32>;
@group(0) @binding(9) var glass_metadata: texture_2d<u32>;
@group(0) @binding(10) var far_color: texture_2d<f32>;
@group(0) @binding(11) var far_distance: texture_2d<f32>;
@group(0) @binding(12) var voxel_color: texture_2d<f32>;
@group(0) @binding(13) var voxel_reprojection: texture_2d<f32>;
@group(0) @binding(14) var meadow_color: texture_2d<f32>;
@group(0) @binding(15) var meadow_reprojection: texture_2d<f32>;
struct Cluster {
    cull: vec4<f32>, parent: vec4<f32>, own: vec4<f32>,
    parent_error: f32, own_error: f32,
    first_tri: u32, tri_count: u32, first_vert: u32, material: u32, depth: u32, pad: u32,
};
@group(0) @binding(16) var<storage,read> topology: array<u32>;
@group(0) @binding(17) var<storage,read> clusters: array<Cluster>;
@group(0) @binding(18) var<storage,read> scene_tables: array<vec4<u32>>;
@group(0) @binding(19) var blade_atlas: texture_2d_array<f32>;
@group(0) @binding(20) var blade_sampler: sampler;
struct MotionOut { @location(0) vector: vec2<f32>, @location(1) depth: f32, @location(2) bias: f32 };
@vertex fn motion_vs(@builtin(vertex_index) index:u32)->@builtin(position) vec4<f32> {
    return vec4<f32>(array<vec2<f32>,3>(vec2<f32>(-1.0,-1.0),vec2<f32>(3.0,-1.0),vec2<f32>(-1.0,3.0))[index],0.0,1.0);
}
fn finite4(v:vec4<f32>)->bool { return all(abs(v)<vec4<f32>(1e30)); }
fn transform(inst:Instance,p:vec3<f32>)->vec3<f32> {
    let v=vec4<f32>(p,1.0);return vec3<f32>(dot(inst.r0,v),dot(inst.r1,v),dot(inst.r2,v));
}
fn rest_root(inst:Instance)->vec3<f32> {return vec3<f32>(inst.r0.w,inst.r1.w,inst.r2.w);}
fn deform(p:vec3<f32>,root_y:f32,shear:vec2<f32>)->vec3<f32> {return p+vec3<f32>(shear.x,0.0,shear.y)*(p.y-root_y);}

// Source primitives have stable owner IDs even when several share one branch
// pose. PART_WIND writes branch * attachment-rest into each live instance;
// previous_instances contains those same rows from the last rendered frame.
// A branch pivot moving in world space is motion, not recycled-slot identity.
// Only LIVE_GRASS's camera-resident pool uses its root as the slot identity.
// A skinned surface point: its barycentric position on the current skinned
// triangle (object space), taken on the same triangle of last frame's
// skinned vertices. Zero (reject history) when the triangle is unknown.
fn previous_skinned_local(owner:u32,local:vec3<f32>,cluster:u32,tri:u32)->vec4<f32> {
    let table=motion.skin.x;
    var actor=vec4<u32>(0xffffffffu);
    for (var i=0u;i<motion.skin.w;i++) {
        let a=previous_wind[table+1u+i];
        if a.x==owner {actor=a;break;}
    }
    if actor.x!=owner || cluster>=arrayLength(&clusters) {return vec4<f32>(0.0);}
    let cl=clusters[cluster];
    if tri>=cl.tri_count {return vec4<f32>(0.0);}
    let packed=topology[motion.skin.z+cl.first_tri+tri];
    var now:array<vec3<f32>,3>;var old:array<vec3<f32>,3>;
    for (var k=0u;k<3u;k++) {
        let v=topology[motion.skin.y+cl.first_vert+((packed>>(8u*k))&0xffu)];
        if v<actor.y || v-actor.y>=actor.z {return vec4<f32>(0.0);}
        now[k]=vec3<f32>(bitcast<f32>(topology[v*8u]),bitcast<f32>(topology[v*8u+1u]),bitcast<f32>(topology[v*8u+2u]));
        old[k]=bitcast<vec4<f32>>(previous_wind[actor.w+(v-actor.y)*2u]).xyz;
    }
    let e1=now[1]-now[0];let e2=now[2]-now[0];let d=local-now[0];
    let d00=dot(e1,e1);let d01=dot(e1,e2);let d11=dot(e2,e2);
    let den=d00*d11-d01*d01;
    if !(abs(den)>1e-24) {return vec4<f32>(0.0);}
    let b1=(d11*dot(d,e1)-d01*dot(d,e2))/den;
    let b2=(d00*dot(d,e2)-d01*dot(d,e1))/den;
    return vec4<f32>(old[0]*(1.0-b1-b2)+old[1]*b1+old[2]*b2,1.0);
}

// Match the card mask's inverse rotation. Find the texel visible now and
// carry its UV displacement back through the same triangle into model space.
// Only a moving, resident leaf map needs vertex reads and one atlas sample.
fn previous_card_local(local: vec3<f32>, cl: Cluster, packed: u32, pulse: vec2<f32>) -> vec3<f32> {
    let at = scene_tables[0].x + 2u * cl.material;
    let layer = bitcast<i32>(scene_tables[at].w);
    let params = scene_tables[at + 1u];
    if !has_leaf_map(params.y, layer, bitcast<f32>(params.z)) { return local; }
    // Same residency floor as normal_lod_floor in the cutout raster.
    let maps = scene_tables[scene_tables[2].w];
    if u32(layer) >= maps.z || bitcast<f32>(scene_tables[maps.x + u32(layer)].z) > 0.0 { return local; }

    var points: array<vec3<f32>, 3>;
    var tex: array<vec2<f32>, 3>;
    for (var k = 0u; k < 3u; k++) {
        let v = 8u * topology[motion.skin.y + cl.first_vert + ((packed >> (8u * k)) & 255u)];
        points[k] = bitcast<vec3<f32>>(vec3<u32>(topology[v], topology[v+1u], topology[v+2u]));
        tex[k] = bitcast<vec2<f32>>(vec2<u32>(topology[v+6u], topology[v+7u]));
    }
    let e1 = points[1] - points[0];
    let e2 = points[2] - points[0];
    let d1 = tex[1] - tex[0];
    let d2 = tex[2] - tex[0];
    let n = cross(e1, e2);
    let area2 = dot(n, n);
    let det = d1.x*d2.y - d1.y*d2.x;
    if !(area2 > 1e-24 && abs(det) > 1e-12) { return local; }
    let d = local - points[0];
    let b1 = clamp(dot(cross(d, e2), n) / area2, 0.0, 1.0);
    let b2 = clamp(dot(cross(e1, d), n) / area2, 0.0, 1.0 - b1);
    let uv = tex[0] + b1*d1 + b2*d2;
    let blade = textureSampleLevel(blade_atlas, blade_sampler, uv, layer, 0.0);
    let tag = packed >> 24u;
    let shift = leaf_lookup(pulse.x, tag, blade).xy - leaf_lookup(pulse.y, tag, blade).xy;
    return local + (e1 * (shift.x*d2.y - shift.y*d2.x) + e2 * (d1.x*shift.y - d1.y*shift.x)) / det;
}

fn previous_source_point(owner:u32,world:vec3<f32>,cluster:u32,tri:u32)->vec4<f32> {
    let slot=member_slot(owner);
    if slot>=arrayLength(&current_instances) || slot>=arrayLength(&previous_instances)
        || slot>=arrayLength(&current_wind) || slot>=arrayLength(&previous_wind) {return vec4<f32>(0.0);}
    var now=current_at(owner);var old=previous_at(owner);
    if old.cluster_count==0u || now.first_cluster!=old.first_cluster || now.cluster_count!=old.cluster_count
        // Category provenance cannot change geometry or motion history.
        || ((now.flags^old.flags)&~(7u<<24u))!=0u
        || ((now.flags&8u)!=0u && any(rest_root(now)!=rest_root(old))) {return vec4<f32>(0.0);}
    // Match raster's actual affine wind buffer (zero for PART_WIND). The full
    // cofactor inverse is required: a nonuniform root followed by a rotated
    // child/primitive attachment can produce a nonorthogonal world basis.
    var current = current_wind[slot];
    var prior = bitcast<vec4<f32>>(previous_wind[slot]);
    var pivot = now.r1.w;
    var prior_pivot = old.r1.w;
    // Keep the owner pulses before a batch lookup replaces w with the
    // planting's root height, which can also be negative.
    let pulses = vec2<f32>(current.w, prior.w);
    var packed = 0u;
    if current.w != 0.0 || prior.w != 0.0 {
        if cluster >= arrayLength(&clusters) || tri >= clusters[cluster].tri_count { return vec4<f32>(0.0); }
        packed = topology[motion.skin.z + clusters[cluster].first_tri + tri];
        let member = packed >> 24u;
        // Invert the current posed basis and apply the previous one below.
        // Batch root heights are not pulses, even below sea level.
        now = baked_branch(now, clusters[cluster].pad, tri, pulses.x);
        old = baked_branch(old, clusters[cluster].pad, tri, pulses.y);
        if current.w > 0.0 {
            let first = u32(current.w);
            let last = u32(current_wind[first - 1u].w) - 1u;
            current = current_wind[first + min(last, member)];
            pivot = current.w;
        }
        if prior.w > 0.0 {
            let first = u32(prior.w);
            let last = u32(bitcast<vec4<f32>>(previous_wind[first - 1u]).w) - 1u;
            prior = bitcast<vec4<f32>>(previous_wind[first + min(last, member)]);
            prior_pivot = prior.w;
        }
    }
    let rest=deform(world,pivot,-current.xy)-rest_root(now);
    let co0=cross(now.r1.xyz,now.r2.xyz);let co1=cross(now.r2.xyz,now.r0.xyz);let co2=cross(now.r0.xyz,now.r1.xyz);
    let determinant=dot(now.r0.xyz,co0);
    if !(abs(determinant)>1e-12 && abs(determinant)<1e20) {return vec4<f32>(0.0);}
    let local=(co0*rest.x+co1*rest.y+co2*rest.z)/determinant;
    // A live blade is rigid about its own local attachment. Remove the
    // current blade pose and apply the previous one inside the old branch.
    if (owner & VIRTUAL_MEMBER) != 0u && cluster < arrayLength(&clusters)
        && (clusters[cluster].pad & LIVE_BLADE_CLUSTER) != 0u && tri < clusters[cluster].tri_count {
        let cl = clusters[cluster];
        let first = topology[motion.skin.z + cl.first_tri + tri] & 255u;
        let v = topology[motion.skin.y + cl.first_vert + first] * 8u;
        let blade_uv = vec2<f32>(bitcast<f32>(topology[v+6u]), bitcast<f32>(topology[v+7u]));
        if live_leaf_uv(blade_uv) {
            let current_id = member_template(current_instances[slot], owner);
            let old_id = member_template(previous_instances[slot], owner);
            let a = live_leaf_pose(blade_uv, current_wind[current_id].w, rest_root(now).xz);
            let b = live_leaf_pose(blade_uv, bitcast<vec4<f32>>(previous_wind[old_id]).w, rest_root(old).xz);
            let unturned = live_leaf_point(local, vec4<f32>(a.xyz, -a.w));
            return vec4<f32>(transform(old, live_leaf_point(unturned, b)), 1.0);
        }
    }
    // Skinned vertices change object-space shape: follow the triangle.
    if (now.flags&64u)!=0u {
        if cluster==0xffffffffu {return vec4<f32>(0.0);}
        let before=previous_skinned_local(owner,local,cluster,tri);
        if before.w==0.0 {return before;}
        return vec4<f32>(transform(old,before.xyz),1.0);
    }
    var old_local = local;
    // A zero pulse on either side is a transition to or from frozen wind.
    if (packed >> 24u) != 0u && pulses.x != pulses.y && max(pulses.x, pulses.y) <= 0.0 {
        old_local = previous_card_local(local, clusters[cluster], packed, pulses);
    }
    return vec4<f32>(deform(transform(old,old_local),prior_pivot,prior.xy),1.0);
}

// Previous-frame clip position of the second visible surface under a mixed
// transparent pixel. Both surfaces lie on the same current ray, so their
// previous screen separation is exactly their relative motion in pixels.
fn second_layer_clip(ndc:vec2<f32>,depth:f32,owner:u32,cluster:u32,tri:u32,voxel:bool)->vec4<f32> {
    let point=motion.inverse_current*vec4<f32>(ndc,depth,1.0);
    if depth==0.0 {return motion.previous*vec4<f32>(point.xyz,0.0);}
    if !finite4(point) || abs(point.w)<1e-10 {return vec4<f32>(0.0);}
    let world=point.xyz/point.w;
    if voxel {return motion.previous*vec4<f32>(world,1.0);}
    let old=previous_source_point(owner,world,cluster,tri);
    if old.w==0.0 {return vec4<f32>(0.0);}
    return motion.previous*old;
}

@fragment fn motion_fs(@builtin(position) position:vec4<f32>)->MotionOut {
    let pixel=vec2<i32>(position.xy);
    let ndc=vec2<f32>(position.x*motion.size.z*2.0-1.0,1.0-position.y*motion.size.w*2.0);
    var out:MotionOut;out.vector=vec2<f32>(0.0);out.depth=textureLoad(opaque_depth,pixel,0);out.bias=0.0;
    var owner=0xffffffffu;
    // The opaque surface's cluster and triangle, while it owns the motion.
    var cluster=0xffffffffu;var tri=0u;
    // A rasterized voxel (bit 31 of the visibility id, shade.wgsl
    // VOXEL_SURFACE): reprojected as still world points. Moving them with
    // their owner's pose (through the splat records) was tried and left
    // crowns speckled in terrain_fly, so branch sway is not followed yet.
    var voxel=false;
    if out.depth>0.0 {
        let id=textureLoad(visibility,pixel,0).r;
        voxel=(id&0x80000000u)!=0u;
        let slot=id>>7u;
        if !voxel {
            if slot>=arrayLength(&visible) {out.bias=1.0;return out;}
            owner=visible[slot].x;cluster=visible[slot].y;tri=id&127u;
        }
    }
    var grass=vec2<u32>(0u);var glass=vec2<u32>(0u);
    if motion.flags.y!=0u {grass=textureLoad(grass_metadata,pixel,0).rg;}
    if motion.flags.z!=0u {glass=textureLoad(glass_metadata,pixel,0).rg;}
    let grass_alpha=f32(grass.x&255u)/255.0;
    let glass_alpha=f32(glass.x&255u)/255.0;
    var meadow_alpha=0.0;
    if motion.grass.w>0.5 {meadow_alpha=clamp(textureLoad(meadow_color,pixel,0).a,0.0,1.0);}
    let underlying_transmission=(1.0-meadow_alpha)*(1.0-glass_alpha);
    let opaque=out.depth;
    let opaque_owner=owner;let opaque_cluster=cluster;let opaque_voxel=voxel;
    var mixed_background=grass_alpha>0.0 || meadow_alpha>0.0;
    // Production order: voxel, old grass, meadow, glass. Later layers attenuate
    // earlier contributions; a faint front layer must not take motion ownership.
    out.bias=4.0*grass_alpha*(1.0-grass_alpha)*(1.0-meadow_alpha);
    if grass_alpha*underlying_transmission>=0.5 {
        let d=bitcast<f32>(grass.y);
        if d>=opaque && d<=1.0 {owner=(grass.x>>8u)-1u;cluster=0xffffffffu;voxel=false;out.depth=d;}
    }
    if glass_alpha>=0.5 {
        let d=bitcast<f32>(glass.y);
        if d>=opaque && d<=1.0 {owner=(glass.x>>8u)-1u;cluster=0xffffffffu;voxel=false;out.depth=d;}
    }
    // Statistical distant grass has no tracked individual surface. Use its
    // optical centroid only when dominant and bias history by its coverage;
    // never pretend that an opaque ground vector describes swaying needles.
    var layer_current=vec4<f32>(0.0);var layer_previous=vec4<f32>(0.0);
    var grass_coverage=grass_alpha;
    if motion.flags.w!=0u {
        let q=clamp(pixel/2,vec2<i32>(0),vec2<i32>(textureDimensions(far_color))-1);
        let far=textureLoad(far_color,q,0);let horizontal_distance=textureLoad(far_distance,q,0).r;
        let near_weight=select(grass_distance_opacity(horizontal_distance,motion.grass.xy),grass_alpha,grass_alpha>0.0);
        let contribution=far.a*(1.0-near_weight)*underlying_transmission;
        mixed_background=mixed_background || contribution>0.0;
        grass_coverage=clamp(grass_alpha+far.a*(1.0-near_weight),0.0,1.0);
        if contribution>0.0 && horizontal_distance>0.0 {
            out.bias=max(out.bias,contribution);
            if contribution>=0.5 {
                // The colour/distance were traced at the half-resolution ray
                // centre and store horizontal distance, not full ray length.
                let centre=min(vec2<f32>(q*2)+1.0,motion.size.xy-0.5);
                let half_ndc=centre*motion.size.zw*vec2<f32>(2.0,-2.0)+vec2<f32>(-1.0,1.0);
                let direction4=motion.inverse_current*vec4<f32>(half_ndc,0.0,1.0);
                let direction=normalize(direction4.xyz);
                let point=motion.camera.xyz+direction*(horizontal_distance/max(length(direction.xz),1e-8));
                let clip=motion.current*vec4<f32>(point,1.0);
                if clip.w>0.0 && clip.z/clip.w>=out.depth {
                    layer_current=vec4<f32>(point,1.0);layer_previous=layer_current;owner=0xffffffffu;out.depth=clip.z/clip.w;
                }
            }
        }
    }
    // The voxel layer precedes the grass blend and glass in production. Its
    // integrator weights all overlapping branch motions by the same extinction
    // as color. One centroid cannot encode multiple moving/background layers,
    // so partial coverage biases history even when the background stays owner.
    if motion.grass.z>0.5 {
        let alpha=textureLoad(voxel_color,pixel,0).a;
        let contribution=clamp(alpha,0.0,1.0)*(1.0-grass_coverage)*underlying_transmission;
        mixed_background=mixed_background || contribution>0.0;
        out.bias=max(out.bias,4.0*contribution*(1.0-contribution));
        if contribution>0.0 {
            let reprojection=textureLoad(voxel_reprojection,pixel,0);
            let direction4=motion.inverse_current*vec4<f32>(ndc,0.0,1.0);
            let ray=direction4.xyz-motion.camera.xyz*direction4.w;
            if !finite4(reprojection) || !(reprojection.w>0.0) || !finite4(direction4) || dot(ray,ray)<1e-20 {
                out.bias=1.0;
            } else if contribution>=0.5 {
                let point=motion.camera.xyz+normalize(ray)*reprojection.w;
                let clip=motion.current*vec4<f32>(point,1.0);
                if finite4(clip) && clip.w>0.0 && clip.z/clip.w>=opaque && clip.z/clip.w<=1.0 {
                    layer_current=vec4<f32>(point,1.0);
                    layer_previous=vec4<f32>(point+reprojection.xyz,1.0);
                    owner=0xffffffffu;out.depth=clip.z/clip.w;
                } else {out.bias=1.0;}
            }
        }
    }
    // Meadow supplies the previous position of the very same procedural blade
    // point, evaluated with the previous rendered wind clock. Camera-resident
    // list indices never act as owner IDs and cannot inherit a recycled slot.
    let meadow_contribution=meadow_alpha*(1.0-glass_alpha);
    out.bias=max(out.bias,4.0*meadow_contribution*(1.0-meadow_contribution));
    if meadow_contribution>0.0 {
        let reprojection=textureLoad(meadow_reprojection,pixel,0);
        let direction4=motion.inverse_current*vec4<f32>(ndc,0.0,1.0);
        let ray=direction4.xyz-motion.camera.xyz*direction4.w;
        if !finite4(reprojection) || !(reprojection.w>0.0) || !finite4(direction4) || dot(ray,ray)<1e-20 {
            out.bias=1.0;
        } else if meadow_contribution>=0.5 {
            let point=motion.camera.xyz+normalize(ray)*reprojection.w;
            let clip=motion.current*vec4<f32>(point,1.0);
            if finite4(clip) && clip.w>0.0 && clip.z/clip.w>=opaque && clip.z/clip.w<=1.0 {
                layer_current=vec4<f32>(point,1.0);
                layer_previous=vec4<f32>(point+reprojection.xyz,1.0);
                owner=0xffffffffu;out.depth=clip.z/clip.w;
            } else {out.bias=1.0;}
        }
    }
    // Reset rejects correspondence, not the current frame's selected depth.
    if motion.flags.x!=0u {out.bias=1.0;return out;}
    var current=motion.inverse_current*vec4<f32>(ndc,out.depth,1.0);
    var previous=current;
    if layer_current.w!=0.0 {current=layer_current;previous=layer_previous;}
    else if out.depth<=0.0 {current.w=0.0;previous.w=0.0;}
    else {
        if !finite4(current) || abs(current.w)<1e-10 {out.bias=1.0;return out;}
        current=vec4<f32>(current.xyz/current.w,1.0);
        if voxel {previous=current;} else {
            previous=previous_source_point(owner,current.xyz,cluster,tri);
            if previous.w==0.0 {out.bias=1.0;return out;}
        }
    }
    let a=motion.current*current;let b=motion.previous*previous;
    if !finite4(a) || !finite4(b) || a.w<=1e-7 || b.w<=1e-7 {out.bias=1.0;return out;}
    let prev_ndc=b.xy/b.w;
    let vector=(prev_ndc-a.xy/a.w)*vec2<f32>(0.5,-0.5)*motion.size.xy;
    if !all(abs(vector)<vec2<f32>(32752.0)) {out.bias=1.0;return out;}
    if glass_alpha>0.0 && glass_alpha<1.0 {
        let ambiguity=4.0*glass_alpha*(1.0-glass_alpha);
        // A single motion vector can represent glass and scenery when they
        // reproject to the same pixel, including a cabin moving with its car.
        // Separate moving layers, unknown history, and mixed foliage retain
        // the conventional coverage-based rejection.
        var disagreement=1.0;
        if !mixed_background {
            var second:vec4<f32>;
            if glass_alpha>=0.5 {
                second=second_layer_clip(ndc,opaque,opaque_owner,opaque_cluster,tri,opaque_voxel);
            } else {
                second=second_layer_clip(ndc,bitcast<f32>(glass.y),(glass.x>>8u)-1u,0xffffffffu,0u,false);
            }
            if finite4(second) && second.w>1e-7 {
                let separation=length((second.xy/second.w-prev_ndc)*0.5*motion.size.xy);
                disagreement=smoothstep(0.25,1.25,separation);
            }
        }
        out.bias=max(out.bias,ambiguity*disagreement);
    }
    out.vector=vector;
    if any(abs(prev_ndc)>vec2<f32>(1.0)) {out.bias=1.0;}
    return out;
}
