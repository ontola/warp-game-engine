struct Source {rows:array<vec4<f32>,3>,sphere:vec4<f32>,first:u32,count:u32,scale:f32,flags:u32};
struct Volume {inverse:array<vec4<f32>,3>,low:vec4<f32>,high:vec4<f32>,identity:vec4<u32>};
struct Branch {rest:array<vec4<f32>,3>,source:Source,volume:Volume,low:vec4<f32>,high:vec4<f32>,animation:vec4<f32>,info:vec4<u32>};
struct Root {rows:array<vec4<f32>,3>,scale:vec4<f32>,info:vec4<u32>};
struct Node {sphere:vec4<f32>,error:vec4<f32>,links:vec4<u32>};
struct Slot {key:vec4<u32>,history:vec4<u32>};
// roots.w: the asset publication epoch, copied in from asset_pages[0].w
// right before the materialize pass (foliage_runtime.rs).
struct State {wind:vec4<f32>,counts:vec4<u32>,catalog:vec4<u32>,tables:vec4<u32>,roots:vec4<u32>,motion_planes:array<vec4<f32>,32>};
@group(0) @binding(0) var<uniform> state:State;
// The selector's hierarchy (nodes from 0) and roots (from vec4 state.catalog.x)
// in one read-only binding (foliage_select.rs Region::catalog), read by field.
@group(0) @binding(1) var<storage,read> catalog:array<vec4<u32>>;
fn node_sphere(i:u32)->vec4<f32> {return bitcast<vec4<f32>>(catalog[i*3u]);}
fn root_rows(i:u32)->array<vec4<f32>,3> {let b=state.catalog.x+i*5u;return array<vec4<f32>,3>(bitcast<vec4<f32>>(catalog[b]),bitcast<vec4<f32>>(catalog[b+1u]),bitcast<vec4<f32>>(catalog[b+2u]));}
fn root_scale(i:u32)->vec4<f32> {return bitcast<vec4<f32>>(catalog[state.catalog.x+i*5u+3u]);}
fn root_info(i:u32)->vec4<u32> {return catalog[state.catalog.x+i*5u+4u];}
fn root_at(i:u32)->Root {return Root(root_rows(i),root_scale(i),root_info(i));}
// Branch rigs (18 vec4 each, from 0), representations (from state.tables.x)
// and root proxies (Volume, 6 vec4 each, from state.tables.y) in one
// read-only binding (foliage_runtime.rs ForestTables).
@group(0) @binding(3) var<storage,read> tables:array<vec4<u32>>;
fn table_f(k:u32)->vec4<f32> {return bitcast<vec4<f32>>(tables[k]);}
fn table_source(b:u32)->Source {let w=tables[b+4u];return Source(array<vec4<f32>,3>(table_f(b),table_f(b+1u),table_f(b+2u)),table_f(b+3u),w.x,w.y,bitcast<f32>(w.z),w.w);}
fn table_volume(b:u32)->Volume {return Volume(array<vec4<f32>,3>(table_f(b),table_f(b+1u),table_f(b+2u)),table_f(b+3u),table_f(b+4u),tables[b+5u]);}
fn branch_info(i:u32)->vec4<u32> {return tables[i*18u+17u];}
fn branch_at(i:u32)->Branch {let b=i*18u;return Branch(array<vec4<f32>,3>(table_f(b),table_f(b+1u),table_f(b+2u)),table_source(b+3u),table_volume(b+8u),table_f(b+14u),table_f(b+15u),table_f(b+16u),tables[b+17u]);}
fn representation_at(i:u32)->vec4<u32> {return tables[state.tables.x+i];}
fn proxy_at(i:u32)->Volume {return table_volume(state.tables.y+i*6u);}
@group(0) @binding(5) var<storage,read> slots:array<Slot>;
// The selector's per-tree demand (vec4 per record, from 0) and fallback words
// (from vec4 state.roots.z) in one read-only binding (Region::per_tree).
@group(0) @binding(6) var<storage,read> per_tree:array<vec4<u32>>;
fn publication_at(i:u32)->vec4<u32> {return per_tree[i];}
// The low byte of camera demand holds the shared terrain fraction. Use
// half the fractional part of low.w so its integer part keeps the draw mode
// and high.w retains the entire appearance seed at every distance.
fn terrain_fraction(tree:u32)->f32 {return f32(publication_at(tree).y&255u)*(0.5/255.0);}
fn fallback_at(t:u32)->u32 {return per_tree[state.roots.z+t/4u][t%4u];}
@group(0) @binding(8) var<storage,read_write> sources:array<Source>;
@group(0) @binding(9) var<storage,read_write> volumes:array<Volume>;
// Choices (2 per slot, from 0, read by the cull and shadow damage as their
// own buffer), then per-root history (state.roots.x) and root poses
// (state.roots.y), all plain words in one binding.
@group(0) @binding(10) var<storage,read_write> choices:array<u32>;
fn history_at(i:u32)->vec4<u32> {let b=state.roots.x+i*4u;return vec4<u32>(choices[b],choices[b+1u],choices[b+2u],choices[b+3u]);}
fn set_history(i:u32,v:vec4<u32>) {let b=state.roots.x+i*4u;choices[b]=v.x;choices[b+1u]=v.y;choices[b+2u]=v.z;choices[b+3u]=v.w;}
fn pose_row(b:u32)->vec4<f32> {return bitcast<vec4<f32>>(vec4<u32>(choices[b],choices[b+1u],choices[b+2u],choices[b+3u]));}
fn root_pose_at(i:u32)->array<vec4<f32>,3> {let b=state.roots.y+i*12u;return array<vec4<f32>,3>(pose_row(b),pose_row(b+4u),pose_row(b+8u));}
fn set_pose_row(b:u32,r:vec4<f32>) {let u=bitcast<vec4<u32>>(r);choices[b]=u.x;choices[b+1u]=u.y;choices[b+2u]=u.z;choices[b+3u]=u.w;}
fn set_root_pose(i:u32,m:array<vec4<f32>,3>) {let b=state.roots.y+i*12u;set_pose_row(b,m[0]);set_pose_row(b+4u,m[1]);set_pose_row(b+8u,m[2]);}
// publication_at: branch count, consumer roles, direct representation+1, fault.
// Frame-local shared ancestry, bounded by selected slots and cooked depth.
struct PoseEntry {key:atomic<u32>,pad0:u32,pad1:u32,pad2:u32,rows:array<vec4<f32>,3>};
@group(0) @binding(13) var<storage,read_write> pose_cache:array<PoseEntry>;
@group(0) @binding(14) var<storage,read_write> pose_work:array<atomic<u32>>;
@group(0) @binding(16) var<uniform> pose_level:vec4<u32>;
fn pose_hash(key:u32)->u32 {var h=key;h=(h^(h>>16u))*0x7feb352du;h=(h^(h>>15u))*0x846ca68bu;return (h^(h>>16u))&(arrayLength(&pose_cache)-1u);}
fn pose_key(root:u32,branch:u32)->u32 {return root*state.counts.w+branch+1u;}
fn pose_find(key:u32)->u32 {
 let start=pose_hash(key);let mask=arrayLength(&pose_cache)-1u;
 for(var probe=0u;probe<128u;probe++) {let at=(start+probe)&mask;let found=atomicLoad(&pose_cache[at].key);if found==key {return at;}if found==0u {break;}}
 return 0xffffffffu;
}
fn multiply(a:array<vec4<f32>,3>,b:array<vec4<f32>,3>)->array<vec4<f32>,3> {
 var out:array<vec4<f32>,3>;
 for(var i=0u;i<3u;i++){out[i]=a[i].x*b[0]+a[i].y*b[1]+a[i].z*b[2]+vec4<f32>(0.,0.,0.,a[i].w);}return out;
}
fn point(m:array<vec4<f32>,3>,p:vec3<f32>)->vec3<f32>{let v=vec4<f32>(p,1.);return vec3<f32>(dot(m[0],v),dot(m[1],v),dot(m[2],v));}
fn inverse(m:array<vec4<f32>,3>)->array<vec4<f32>,3> {
 let a=cross(m[1].xyz,m[2].xyz);let b=cross(m[2].xyz,m[0].xyz);let c=cross(m[0].xyz,m[1].xyz);
 let d=1./dot(m[0].xyz,a);let t=vec3<f32>(m[0].w,m[1].w,m[2].w);
 let x=vec3<f32>(a.x,b.x,c.x)*d;let y=vec3<f32>(a.y,b.y,c.y)*d;let z=vec3<f32>(a.z,b.z,c.z)*d;
 return array<vec4<f32>,3>(vec4<f32>(x,-dot(x,t)),vec4<f32>(y,-dot(y,t)),vec4<f32>(z,-dot(z,t)));
}
fn rotate(m:array<vec4<f32>,3>,axis:vec3<f32>,angle:f32)->array<vec4<f32>,3> {
 let c=cos(angle);let s=sin(angle);let k=1.-c;let x=axis.x;let y=axis.y;let z=axis.z;
 let r=array<vec3<f32>,3>(vec3<f32>(c+x*x*k,x*y*k-z*s,x*z*k+y*s),vec3<f32>(y*x*k+z*s,c+y*y*k,y*z*k-x*s),vec3<f32>(z*x*k-y*s,z*y*k+x*s,c+z*z*k));
 var out:array<vec4<f32>,3>;for(var i=0u;i<3u;i++){out[i]=vec4<f32>(r[i].x*m[0].xyz+r[i].y*m[1].xyz+r[i].z*m[2].xyz,m[i].w);}return out;
}
// One affine pose is shared by source, volume, shadow and motion history.
// Local y=0 is invariant: whole patches no longer rotate their basal anchors.
fn deform(m:array<vec4<f32>,3>,axis:vec3<f32>,angle:f32,mode:u32)->array<vec4<f32>,3> {
 if mode==0u {return rotate(m,axis,angle);}
 let height=vec3<f32>(m[0].y,m[1].y,m[2].y);
 let n=normalize(height);let wind=vec3<f32>(state.wind.x,0.,state.wind.y);
 let tangent=wind-n*dot(wind,n);
 // Do not normalize a near-zero projected wind: that would amplify it.
 let shear=tangent*(sin(angle)*length(height));
 var out=m;for(var k=0u;k<3u;k++){out[k].y+=shear[k];}return out;
}
// Fade only the motion relative to the parent as its peak tip travel
// becomes subpixel. Use the same envelope as branch_angle (independent
// of the oscillator phase), including the longest path through children.
// Evaluate once per joint, shared by every representation and shadow.
fn motion_weight(pivot:vec3<f32>,reach:f32,max_angle:f32)->f32 {
 if state.catalog.y==0u {return 1.0;}
 let drive=state.wind.z*(1.0+0.75*(1.0-state.wind.z));
 let travel=reach*abs(max_angle)*drive;
 var metres_per_pixel=1e30;
 for(var i=0u;i<state.catalog.y;i++){
  let plane=state.motion_planes[i];
  // Nearest supported depth in the most detailed camera. Preserve full
  // motion when the camera plane crosses the joint's support.
  let nearest=abs(dot(plane,vec4<f32>(pivot,1.0)))-length(plane.xyz)*reach;
  if nearest<=0.0 {return 1.0;}
  metres_per_pixel=min(metres_per_pixel,nearest);
 }
 return smoothstep(0.25,1.5,travel/metres_per_pixel);
}
// animation.w holds the supported length in tree space. Grass patches
// and fixed roots keep their original response. Use a rest row for uniform
// planting scale, since the conservative culling scale varies with yaw.
fn joint_angle(a:vec4<f32>,pivot:vec3<f32>,plant:array<vec4<f32>,3>)->f32 {
 if a.w==0.0 {return a.x*state.wind.z*sin(state.wind.w*a.y+a.z);}
 let reach=a.w*length(plant[0].xyz);
 let weight=motion_weight(pivot,reach,a.x);
 if weight==0.0 {return 0.0;}
 let local=state.wind.w-dot(pivot.xz,state.wind.xy)*(6.28318530718/(120.0*12.0));
 return weight*branch_angle(reach,a.x,a.z,local,state.wind.z,vec2<f32>(plant[0].w,plant[2].w));
}
fn pose(root:Root,branch:u32)->array<vec4<f32>,3> {
 // Cook validation bounds ancestry at 64; branch data is shared, not copied
 // for every tree. Evaluate only selected branch chains, including ancestors.
 var stack:array<u32,64>;var n=0u;var b=branch;
 loop {stack[n]=b;n++;b=branch_info(b).x;if b==0xffffffffu || n==64u {break;}}
 var m=root.rows;let axis=normalize(vec3<f32>(-state.wind.y,0.,state.wind.x));
 loop {if n==0u {break;}n--;let part=branch_at(stack[n]);m=multiply(m,part.rest);
  m=deform(m,axis,joint_angle(part.animation,vec3<f32>(m[0].w,m[1].w,m[2].w),root.rows),part.info.w);}
 return m;
}
fn cached_pose(root:u32,branch:u32)->array<vec4<f32>,3> {
 if branch_info(branch).x==0xffffffffu {return root_pose_at(root);}
 let at=pose_find(pose_key(root,branch));
 if at!=0xffffffffu {return pose_cache[at].rows;}
 // Bounded hash overflow cannot lose a pose or substitute an old generation.
 return pose(root_at(root),branch);
}
@compute @workgroup_size(64)
fn prepare_root_poses(@builtin(global_invocation_id) id:vec3<u32>) {
 let i=id.x;if i>=state.counts.z || root_info(i).w!=0u {return;}
 set_root_pose(i,pose(root_at(i),root_info(i).z));
}
@compute @workgroup_size(64)
fn request_poses(@builtin(global_invocation_id) id:vec3<u32>) {
 let i=id.x;if i>=state.counts.x || slots[i].history.z==0u {return;}
 let root=slots[i].key.x;var branch=representation_at(slots[i].key.z).x;
 loop {
  let part=branch_at(branch);if part.info.x==0xffffffffu {break;}
  let key=pose_key(root,branch);let start=pose_hash(key);let mask=arrayLength(&pose_cache)-1u;var found=false;var probe=0u;
  for(var attempt=0u;attempt<128u;attempt++) {
   let at=(start+probe)&mask;let claim=atomicCompareExchangeWeak(&pose_cache[at].key,0u,key);
   if claim.exchanged {
    let index=atomicAdd(&pose_work[part.info.z],1u);
    if index<state.counts.x {atomicStore(&pose_work[128u+part.info.z*state.counts.x+index],at);}
    atomicAdd(&pose_work[65],1u);found=true;break;
   }
   if claim.old_value==key {found=true;break;}
   // A spurious weak failure at an empty cell must retry that SAME cell.
   if claim.old_value!=0u {probe++;}
  }
  if !found {atomicAdd(&pose_work[64],1u);}
  branch=part.info.x;
 }
}
@compute @workgroup_size(64)
fn evaluate_poses(@builtin(global_invocation_id) id:vec3<u32>) {
 let depth=pose_level.x;let i=id.x;if i>=min(atomicLoad(&pose_work[depth]),state.counts.x) {return;}
 let at=atomicLoad(&pose_work[128u+depth*state.counts.x+i]);let key=atomicLoad(&pose_cache[at].key)-1u;
 let root=key/state.counts.w;let branch=key%state.counts.w;let part=branch_at(branch);
 var m=multiply(cached_pose(root,part.info.x),part.rest);
 let axis=normalize(vec3<f32>(-state.wind.y,0.,state.wind.x));
 m=deform(m,axis,joint_angle(part.animation,vec3<f32>(m[0].w,m[1].w,m[2].w),root_rows(root)),part.info.w);
 pose_cache[at].rows=m;atomicAdd(&pose_work[66],1u);
}
// Appearance identity must survive transient branch allocation and page IO.
// A finite exactly representable float carries 24 hash bits in unused high.w.
fn appearance_seed(root:u32,branch:u32)->f32 {
 var h=(root*0x9e3779b9u) ^ (root_info(root).y*0x85ebca6bu) ^ (branch*0xc2b2ae35u);
 h=(h^(h>>16u))*0x7feb352du;return f32((h^(h>>15u))&0xffffffu)+1.;
}
fn bounds(v:Volume,m:array<vec4<f32>,3>,lo:vec3<f32>,hi:vec3<f32>)->Volume {
 var result=v;var low=vec3<f32>(1e30);var high=-low;
 for(var i=0u;i<8u;i++){let p=point(m,vec3<f32>(select(lo.x,hi.x,(i&1u)!=0u),select(lo.y,hi.y,(i&2u)!=0u),select(lo.z,hi.z,(i&4u)!=0u)));low=min(low,p);high=max(high,p);}
 result.low=vec4<f32>(low,0.);result.high=vec4<f32>(high,0.);return result;
}
@compute @workgroup_size(64)
fn materialize(@builtin(global_invocation_id) id:vec3<u32>) {
 let i=id.x;
 if i<state.counts.x {
  let slot=slots[i];let owner=state.counts.y+i;
  if slot.history.z==0u {sources[owner].sphere.w=-1.;sources[owner].first=0u;choices[i]=0u;choices[i+state.counts.x]=0u;return;}
  let root=root_at(slot.key.x);let rep=representation_at(slot.key.z);
  let branch=branch_at(select(rep.x,rep.w-1u,rep.w!=0u));let m=cached_pose(slot.key.x,rep.x);
  var source=branch.source;source.rows=m;let bound=node_sphere(slot.key.y);
  source.sphere=vec4<f32>(point(root.rows,bound.xyz),bound.w*root.scale.x);
  source.scale=length(root.rows[0].xyz);
  // ||I + uv^T|| <= 1 + |u| |v|. Basal mode has only one moving
  // child level, so this conservatively bounds every virtual source sphere.
  if branch.info.w==1u {source.scale*=1.+abs(sin(branch.animation.x));}source.flags=(source.flags&~128u)|(slot.history.w&128u);
  // A voxel choice emits no source members, including shadow passes.
  if rep.y==1u {source.first=0u;}
  sources[owner]=source;
  var volume=bounds(branch.volume,m,branch.low.xyz,branch.high.xyz);volume.inverse=inverse(m);volume.identity.x=owner;
  volume.low.w=terrain_fraction(slot.key.x);
  volume.high.w=appearance_seed(slot.key.x,rep.x);
  let roles=slot.history.w&768u;
  let visibility=select(1024u,0u,(roles&256u)!=0u)|select(2048u,0u,(roles&512u)!=0u);
  volumes[i]=volume;choices[i]=select(3u,select(0u,1u|(rep.z<<2u)|512u|4096u,rep.y==1u),(roles&256u)!=0u)|visibility;
  // Preserve the independently selected shadow representation. Source
  // leaves cast source geometry; replacing them with adaptive voxels here
  // violates the selected error and unnecessarily couples source residency
  // to every voxel mip. Voxel shadow selections retain adaptive mip choice:
  // the choice waits for its selected mip and the coarser ones only
  // (voxel_page_dependencies), and the sun pass steps to a coarser level
  // when the one its texel wants is not resident.
  choices[i+state.counts.x]=select(3u,select(0u,765u,rep.y==1u),(roles&512u)!=0u)|visibility;
 }else {
  let tree=i-state.counts.x;if tree>=state.counts.z {return;}
  let root=root_at(tree);let original=proxy_at(tree);
  if root.info.w!=0u {
   var hidden=original;hidden.low.w=1.;volumes[i]=hidden;volumes[i+state.counts.z]=hidden;
   sources[original.identity.x].sphere.w=-1.;return;
  }
  let m=root_pose_at(tree);let delta=multiply(m,original.inverse);
  let roles=publication_at(tree).y&768u;
  var histories:array<u32,2>;var changed=false;
  let previous=history_at(tree);var epoch=previous.z&128u;
  for(var consumer=0u;consumer<2u;consumer++) {
   let publication=tree+consumer*state.counts.z;let role=256u<<consumer;
   let direct=publication_at(publication).z;
   var volume=bounds(original,delta,original.low.xyz,original.high.xyz);volume.inverse=inverse(m);
   var history=0u;
   // Consumer deadlines fall back only that consumer. Physical publication
   // faults (low bits) still suppress both partial cuts atomically.
   if (fallback_at(tree)&(role|7u))!=0u && (roles&role)!=0u {history=0xffffffffu;}
   else if direct!=0u {
    let rep=representation_at(direct-1u);let branch=branch_at(rep.x);
    volume=bounds(branch.volume,m,branch.low.xyz,branch.high.xyz);volume.inverse=inverse(m);
    volume.identity=vec4<u32>(original.identity.x,branch.volume.identity.y+rep.z,1u,branch.volume.identity.w);
    history=direct;
   }
   volume.low.w=1.;
   if history!=0u && (roles&role)!=0u {volume.low.w=select(3.,2.,consumer==1u)+terrain_fraction(tree);}
   volume.high.w=appearance_seed(tree,root.info.z);volumes[i+consumer*state.counts.z]=volume;
   histories[consumer]=history;
   let old=history_at(publication);let live_role=select(0u,role,history!=0u && (roles&role)!=0u);
   changed=changed || old.w!=state.roots.w || old.x!=history || old.y!=root.info.y || (live_role&~old.z)!=0u;
  }
  if changed {epoch^=128u;}
  for(var consumer=0u;consumer<2u;consumer++) {
   let role=256u<<consumer;let live_role=select(0u,role,histories[consumer]!=0u && (roles&role)!=0u);
   set_history(tree+consumer*state.counts.z,vec4<u32>(histories[consumer],root.info.y,epoch|live_role,state.roots.w));
  }
  let owner=original.identity.x;var source=sources[owner];source.rows=m;
  source.flags=(source.flags&~128u)|epoch;
  // One canonical source owner/pose and appearance seed for both root draws.
  // Preserve the authored crown sphere used for canopy density.
  sources[owner]=source;
 }
}
