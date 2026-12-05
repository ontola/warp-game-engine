// Rest-pose crown mass. ALL levels use additive extinction; this intentionally
// replaces the old max-union proxy. Wind is not a structural tree revision.
struct Instance {
    r0:vec4<f32>, r1:vec4<f32>, r2:vec4<f32>, sphere:vec4<f32>,
    first_cluster:u32, cluster_count:u32, scale:f32, flags:u32,
};
struct Parameters {
    origins:array<vec4<f32>,3>, dims:vec4<u32>, mass:vec4<f32>, state:vec4<u32>,
    // Fixed-point mass per level (canopy.rs level_scales).
    scales:vec4<f32>,
};
@group(0) @binding(4) var<storage,read> instances:array<Instance>;
@group(1) @binding(0) var<uniform> params:Parameters;
@group(1) @binding(1) var<storage,read_write> density:array<atomic<u32>>;
// Instance IDs followed by shared 8-word local leaf bounds. ID zero keeps
// compatibility for foliage without a supported source leaf material.
@group(1) @binding(3) var<storage,read> source_crowns:array<u32>;
// Crowns too large for one thread at some level live past the mass levels
// in `density`, from word params.dims.w: indirect dispatch arguments (x,
// y = crown count, z), a pad word, then their instance indices. Sharing the
// buffer keeps this shader within WebGPU's eight storage buffers per stage.
const MAX_LARGE_CROWNS:u32=65535u;

// canopy.rs MAX_CROWN_CELLS and footprint_bound: past this many cells at a
// level a crown is filled row by row (`large`), where canopy.rs guarantees
// the pitch is at most an eighth of its smallest radius.
const MAX_CROWN_CELLS:f32=32768.0;
fn footprint_cells(radii:vec3<f32>,pitch:f32)->f32 {
    let n=ceil(2.0*radii/pitch)+vec3<f32>(2.0);
    return n.x*n.y*n.z;
}

// Bounded quadrature over cell/crown overlap. At coarse pitches a crown's
// centre can lie anywhere inside a cell: sampling only its centre loses it.
fn cell_mass(cell:vec3<i32>,pitch:f32,centre:vec3<f32>,radii:vec3<f32>,fine:bool,support:vec2<f32>,compact:bool)->f32 {
    let lower=vec3<f32>(cell)*pitch;
    if fine && (!compact || (lower.y>=support.x && lower.y+pitch<=support.y)) {
        let q=(lower+vec3<f32>(pitch*0.5)-centre)/radii;
        return max(1.0-dot(q,q),0.0)*pitch*pitch*pitch;
    }
    var lo=max(lower,centre-radii);var hi=min(lower+vec3<f32>(pitch),centre+radii);
    if compact {lo.y=max(lo.y,support.x);hi.y=min(hi.y,support.y);}
    if any(hi<=lo) {return 0.0;}
    let midpoint=(lo+hi)*0.5;let half_size=(hi-lo)*0.5;
    let nodes=array<f32,3>(-0.7745966692,0.0,0.7745966692);
    let weights=array<f32,3>(0.5555555556,0.8888888889,0.5555555556);
    var sum=0.0;
    for(var z=0u;z<3u;z++) {for(var y=0u;y<3u;y++) {for(var x=0u;x<3u;x++) {
        let p=midpoint+half_size*vec3<f32>(nodes[x],nodes[y],nodes[z]);
        let q=(p-centre)/radii;
        sum+=max(1.0-dot(q,q),0.0)*weights[x]*weights[y]*weights[z];
    }}}
    return sum*half_size.x*half_size.y*half_size.z;
}

// Share of a crown's mass kept at a level too coarse to resolve it (canopy.rs
// clumping_on): a ray that meets the crown passes its whole chord, so the
// field must carry the share of light the crown blocks, not its mean depth tau.
// tau is the crown's mean chord (4V/S) times its mean density (0.4 of the
// centre for the 1 - q^2 profile). Cells finer than a quarter of the
// smallest radius resolve the crown and keep its full mass; the share fades
// in up to a pitch of that radius.
fn clump_share(radii:vec3<f32>,pitch:f32)->f32 {
    if params.mass.w<0.5 {return 1.0;}
    let a=radii.x;let b=radii.y;let c=radii.z;
    let p=1.6075; // Thomsen's ellipsoid surface approximation
    let surface=4.0*3.14159265359*pow((pow(a*b,p)+pow(a*c,p)+pow(b*c,p))/3.0,1.0/p);
    let volume=(4.0/3.0)*3.14159265359*a*b*c;
    let tau=params.mass.z*0.4*4.0*volume/surface;
    if tau<1e-4 {return 1.0;}
    // Its chords' mean transmittance, as a sphere of that mean depth: depth
    // (15/8) tau u^1.5 at area fraction u from the rim (4-point Gauss).
    let nodes=vec4<f32>(0.0694318442,0.3300094782,0.6699905218,0.9305681558);
    let weights=vec4<f32>(0.1739274226,0.3260725774,0.3260725774,0.1739274226);
    let through=dot(weights,exp(-1.875*tau*pow(nodes,vec4<f32>(1.5))));
    let share=(1.0-through)/tau;
    let r=min(a,min(b,c));
    return mix(1.0,share,smoothstep(0.25*r,r,pitch));
}

// Monotone encoding lets zero-cleared atomicMax accumulate both upper bounds
// and negated lower bounds, including below-datum trees. Empty cells have no mass.
fn ordered_float(v:f32)->u32 {
    let bits=bitcast<u32>(v);
    return select(bits^0x80000000u,~bits,(bits&0x80000000u)!=0u);
}

struct Crown { centre:vec3<f32>, radii:vec3<f32>, support:vec2<f32>, mass:f32 };
fn crown(index:u32)->Crown {
    let inst=instances[index];
    let r=inst.sphere.w;
    var centre=inst.sphere.xyz+vec3<f32>(0.0,r*0.25,0.0);
    var radii=vec3<f32>(r*0.38,r*0.62,r*0.38);
    var source_centre=centre;var source_radii=radii;
    var source_id=0u;
    if index<params.state.z {source_id=source_crowns[index];}
    if source_id!=0u {
        let at=params.state.z+source_id*8u;
        let c=vec3<f32>(bitcast<f32>(source_crowns[at]),bitcast<f32>(source_crowns[at+1u]),bitcast<f32>(source_crowns[at+2u]));
        let h=vec3<f32>(bitcast<f32>(source_crowns[at+4u]),bitcast<f32>(source_crowns[at+5u]),bitcast<f32>(source_crowns[at+6u]));
        source_centre=vec3<f32>(dot(inst.r0.xyz,c)+inst.r0.w,dot(inst.r1.xyz,c)+inst.r1.w,dot(inst.r2.xyz,c)+inst.r2.w);
        source_radii=vec3<f32>(dot(abs(inst.r0.xyz),h),dot(abs(inst.r1.xyz),h),dot(abs(inst.r2.xyz),h));
    }
    if (params.state.w&1u)!=0u {centre=source_centre;radii=source_radii;}
    let mass=(8.0*3.14159265359/15.0)*radii.x*radii.y*radii.z;
    let compact=(params.state.w&2u)!=0u;
    let support=vec2<f32>(source_centre.y-source_radii.y,source_centre.y+source_radii.y);
    // A badly placed legacy proxy must not deposit invisible mass with no
    // reconstruction support. Keep XY and its original mass, move only its
    // integration Y envelope to the actual source as a bounded fallback.
    if compact && (centre.y+radii.y<=support.x || centre.y-radii.y>=support.y) {
        centre.y=source_centre.y;radii.y=source_radii.y;
    }
    return Crown(centre,radii,support,mass);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid:vec3<u32>) {
    let index=gid.x+gid.y*65535u*64u;
    if index>=params.state.y || index>=arrayLength(&instances) {return;}
    if (instances[index].flags&1u)==0u {return;}
    let c=crown(index);
    let centre=c.centre;let radii=c.radii;let support=c.support;let mass=c.mass;
    let compact=(params.state.w&2u)!=0u;
    var large=false;
    let dims=vec3<i32>(params.dims.xyz);
    let level_count=params.dims.x*params.dims.y*params.dims.z;
    for(var level=0u;level<3u;level++) {
        if (params.state.x&(1u<<level))==0u {continue;}
        let pitch=params.origins[level].w;
        let origin=params.origins[level].xyz;
        if any(centre+radii<origin) || any(centre-radii>origin+vec3<f32>(dims)*pitch) {continue;}
        if footprint_cells(radii,pitch)>MAX_CROWN_CELLS {large=true;continue;}
        // Absolute grid indices, so normalization is identical across every
        // snapped resident window. Normalize before clipping resident cells.
        let lo=vec3<i32>(floor((centre-radii)/pitch));
        let hi=vec3<i32>(floor((centre+radii)/pitch));
        let resident=vec3<i32>(round(origin/pitch));
        let fine=pitch<=0.5*min(radii.x,min(radii.y,radii.z));
        var integral=0.0;
        for(var z=lo.z;z<=hi.z;z++) {for(var y=lo.y;y<=hi.y;y++) {for(var x=lo.x;x<=hi.x;x++) {
            integral+=cell_mass(vec3<i32>(x,y,z),pitch,centre,radii,fine,support,compact);
        }}}
        if integral<=0.0 {continue;}
        let factor=mass*clump_share(radii,pitch)/integral;
        let write_lo=max(lo,resident);let write_hi=min(hi,resident+dims-vec3<i32>(1));
        for(var z=write_lo.z;z<=write_hi.z;z++) {for(var y=write_lo.y;y<=write_hi.y;y++) {for(var x=write_lo.x;x<=write_hi.x;x++) {
            let cell=vec3<i32>(x,y,z);
            let value=u32(round(cell_mass(cell,pitch,centre,radii,fine,support,compact)*factor*params.scales[level]));
            if value==0u {continue;}
            let q=vec3<u32>(cell-resident);
            let offset=level*level_count*select(1u,3u,compact)+(q.z*params.dims.y+q.y)*params.dims.x+q.x;
            atomicAdd(&density[offset],value);
            if compact {
                atomicMax(&density[offset+level_count],ordered_float(-support.x));
                atomicMax(&density[offset+2u*level_count],ordered_float(support.y));
            }
        }}}
    }
    if large {
        let k=atomicAdd(&density[params.dims.w+1u],1u);
        if k<MAX_LARGE_CROWNS {atomicStore(&density[params.dims.w+4u+k],index);}
    }
}

// One thread per resident (z, y) row of one large crown: the crown is smooth
// at this pitch, so its cells' midpoint masses sum to its analytic mass and
// need no normalization pass over its (up to millions of) cells.
@compute @workgroup_size(64)
fn large(@builtin(global_invocation_id) gid:vec3<u32>) {
    if gid.x>=params.dims.y*params.dims.z {return;}
    let index=atomicLoad(&density[params.dims.w+4u+gid.y]);
    let c=crown(index);
    let dims=vec3<i32>(params.dims.xyz);
    let level_count=params.dims.x*params.dims.y*params.dims.z;
    for(var level=0u;level<3u;level++) {
        if (params.state.x&(1u<<level))==0u {continue;}
        let pitch=params.origins[level].w;
        let origin=params.origins[level].xyz;
        if any(c.centre+c.radii<origin) || any(c.centre-c.radii>origin+vec3<f32>(dims)*pitch) {continue;}
        if footprint_cells(c.radii,pitch)<=MAX_CROWN_CELLS {continue;}
        let lo=vec3<i32>(floor((c.centre-c.radii)/pitch));
        let hi=vec3<i32>(floor((c.centre+c.radii)/pitch));
        let resident=vec3<i32>(round(origin/pitch));
        let y=resident.y+i32(gid.x%params.dims.y);let z=resident.z+i32(gid.x/params.dims.y);
        if y<lo.y || y>hi.y || z<lo.z || z>hi.z {continue;}
        let factor=clump_share(c.radii,pitch)*params.scales[level];
        for(var x=max(lo.x,resident.x);x<=min(hi.x,resident.x+dims.x-1);x++) {
            let cell=vec3<i32>(x,y,z);
            let value=u32(round(cell_mass(cell,pitch,c.centre,c.radii,true,c.support,false)*factor));
            if value==0u {continue;}
            let q=vec3<u32>(cell-resident);
            atomicAdd(&density[level*level_count+(q.z*params.dims.y+q.y)*params.dims.x+q.x],value);
        }
    }
}
