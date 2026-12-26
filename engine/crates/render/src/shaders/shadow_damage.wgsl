// Exact caster history, not a hash: collisions must not retain obsolete depth.
// One history serves every cached sun map (the shared map and each view's
// clipmap levels): a changed caster marks its old and new bounds as 64x64
// tiles in every active map. Both producers use world bounds.
struct Source {rows:array<vec4<f32>,3>,sphere:vec4<f32>,tail:vec4<u32>};
struct Volume {inverse:array<vec4<f32>,3>,low:vec4<f32>,high:vec4<f32>,identity:vec4<u32>};
// control: force, size, shift x, shift y (i32); live.x: tracked this frame,
// live.y: keep (0), reset (1), or move deferred damage with the depth (2).
struct Map {vp:mat4x4<f32>,control:vec4<u32>,live:vec4<u32>};
const MAX_MAPS:u32=33u;
// control.x: map count, control.y: any map forced, control.z: skinned bodies
// took another pose since the last frame, control.w: f32 texels a caster must
// span in a level of over 10 cm a texel (cull.wgsl small_caster).
struct State {counts:vec4<u32>,control:vec4<u32>,maps:array<Map,33>};
struct Snapshot {words:array<vec4<u32>,8>};
@group(0) @binding(0) var<uniform> state:State;
@group(0) @binding(1) var<storage,read> sources:array<Source>;
@group(0) @binding(2) var<storage,read> volumes:array<Volume>;
@group(0) @binding(3) var<storage,read> choices:array<u32>;
@group(0) @binding(4) var<storage,read_write> history:array<Snapshot>;
// 128 words (one 512-byte mask) per map slot.
@group(0) @binding(5) var<storage,read_write> damage:array<atomic<u32>>;

// One workgroup owns a map. Snapshot all rows before overwriting any source
// word when the pending mask moves across a row or across its two words.
var<workgroup> old_mask:array<u32,128>;
@compute @workgroup_size(64)
fn reset(@builtin(workgroup_id) group:vec3<u32>, @builtin(local_invocation_index) row:u32) {
 let m=group.x;
 let map=state.maps[m];
 if map.live.y==0u {return;}
 let base=m*128u;
 if map.live.y==2u {
  old_mask[2u*row]=atomicLoad(&damage[base+2u*row]);
  old_mask[2u*row+1u]=atomicLoad(&damage[base+2u*row+1u]);
  workgroupBarrier();
  storageBarrier();
 }
 let shift=bitcast<vec2<i32>>(map.control.zw);
 let tile_size=i32(map.control.y/64u);
 for(var half=0u;half<2u;half++) {
  let word=2u*row+half;
  var bits=0u;
  if map.control.x!=0u {bits=0xffffffffu;}
  else if any(shift!=vec2<i32>(0)) {
   for(var k=0u;k<32u;k++) {
    let tile=vec2<i32>(i32(half*32u+k),i32(row));
    let low=tile*tile_size-shift;
    let high=low+vec2<i32>(tile_size-1);
    if any(low<vec2<i32>(0)) || any(high>=vec2<i32>(i32(map.control.y))) {
     bits|=1u<<k;
    } else if map.live.y==2u {
     // The new tile's texels came from up to 2x2 old tiles (one when the
     // move is a whole number of tiles): damaged when any of them was.
     let a=vec2<u32>(low/tile_size);let b=vec2<u32>(high/tile_size);
     var hit=0u;
     for(var y=a.y;y<=b.y;y++){for(var x=a.x;x<=b.x;x++) {
      hit|=(old_mask[y*2u+x/32u]>>(x%32u))&1u;
     }}
     bits|=hit<<k;
    }
   }
  }
  atomicStore(&damage[base+word],bits);
 }
}
fn all_dirty(m:u32) {for(var i=0u;i<128u;i++){atomicStore(&damage[m*128u+i],0xffffffffu);}}
fn mark(m:u32,low:vec3<f32>,high:vec3<f32>) {
 let vp=state.maps[m].vp;let size=f32(state.maps[m].control.y);
 var lo=vec2<f32>(1e30);var hi=vec2<f32>(-1e30);var zlo=1e30;var zhi=-1e30;
 for(var k=0u;k<8u;k++) {
  let p=vec3<f32>(select(low.x,high.x,(k&1u)!=0u),select(low.y,high.y,(k&2u)!=0u),select(low.z,high.z,(k&4u)!=0u));
  let q=vp*vec4<f32>(p,1.);
  // Unsupported/singular projection must invalidate, never retain stale pixels.
  if !(q.w>0.000001) {all_dirty(m);return;}
  let uv=vec2<f32>(q.x/q.w*.5+.5,.5-q.y/q.w*.5);
  lo=min(lo,uv);hi=max(hi,uv);zlo=min(zlo,q.z/q.w);zhi=max(zhi,q.z/q.w);
 }
 // Two texels cover raster footprint/rounding at tile boundaries. Receiver
 // filtering reads neighboring texels; those stay valid independently.
 let margin=vec2<f32>(2./size);lo-=margin;hi+=margin;
 if any(hi<vec2<f32>(0.)) || any(lo>vec2<f32>(1.)) || zhi<0. || zlo>1. {return;}
 let a=vec2<u32>(clamp(floor(lo*64.),vec2<f32>(0.),vec2<f32>(63.)));
 let b=vec2<u32>(clamp(floor(hi*64.),vec2<f32>(0.),vec2<f32>(63.)));
 // One atomic per touched 32-tile word of each row, not one per tile: a
 // swaying crown marks its whole box in every clipmap level each frame.
 for(var y=a.y;y<=b.y;y++){for(var w=a.x/32u;w<=b.x/32u;w++) {
  let first=max(a.x,w*32u)-w*32u;let last=min(b.x,w*32u+31u)-w*32u;
  let bits=select((2u<<last)-1u,0xffffffffu,last==31u)&~((1u<<first)-1u);
  atomicOr(&damage[m*128u+y*2u+w],bits);
 }}
}
// `across`: the diameter of what small_caster may leave out, else 0.
fn mark_bounds(low:vec3<f32>,high:vec3<f32>,across:f32) {
 for(var m=0u;m<min(state.control.x,MAX_MAPS);m++) {
  if across>0. {
   let vp=state.maps[m].vp;
   let texels=.5*f32(state.maps[m].control.y)*length(vec3<f32>(vp[0].x,vp[1].x,vp[2].x));
   if texels<10. && across*texels<bitcast<f32>(state.control.w) {continue;}
  }
  if state.maps[m].live.x!=0u && state.maps[m].control.x==0u {mark(m,low,high);}
 }
}
// `slot`: a GPU forest branch slot, whose shadow choice (words[6].x) says
// what it casts, by the rules the sun passes read it with: its voxels only
// as a sun caster (choice 1, sun mode 2: voxel_forest.wgsl
// volume_sun_splats_impl), its source only while not hidden from shadows
// (bit 11: cull.wgsl). A slot the camera alone uses, and a free slot, cast
// nothing. The camera holds nearly every slot: the ~400 it reassigns each
// frame in flight marked their tiles in all eight clipmap levels, and the
// outer levels redrew 300 to 650 tiles each time their turn came.
fn mark_snapshot(s:Snapshot,voxel:bool,slot:bool) {
 if slot {
  let choice=s.words[6].x;
  if voxel {if (choice&3u)!=1u || ((choice>>8u)&3u)!=2u {return;}}
  else if (choice&2048u)!=0u {return;}
 }
 if voxel {
  let lo=bitcast<vec4<f32>>(s.words[3]);let hi=bitcast<vec4<f32>>(s.words[4]);
  // The fractional terrain fade changes caster coverage, not its role.
  let mode=floor(lo.w);
  if (mode==0. || mode==2.) && s.words[5].z!=0u {mark_bounds(lo.xyz,hi.xyz,0.);}
 }else {
  // NO_SHADOW: it casts nothing, so its moves uncover nothing.
  if (s.words[4].w&4u)!=0u {return;}
  let bound=bitcast<vec4<f32>>(s.words[3]);
  // A virtual owner has its encoded member count in first_cluster. No source
  // payload (first_cluster=0) is also the GPU forest voxel replacement marker.
  if bound.w>=0. && (s.words[4].x!=0u || s.words[4].y!=0u) {
   let kind=(s.words[4].w>>24u)&7u;
   mark_bounds(bound.xyz-vec3<f32>(bound.w),bound.xyz+vec3<f32>(bound.w),select(2.*bound.w,0.,kind==1u || kind==2u));
  }
 }
}
// Procedural terrain patches are re-tessellated around the camera: their
// sphere and cluster change with camera LOD while the surface stays the same
// (within the LOD's own error). Counting that as a moved caster redrew most
// sun clipmap tiles every frame in flight (~300 patches per frame, Mancave 12
// November). Their history still follows, so a later real change compares
// against the current patch. After a cut the error is far larger: then
// Renderer::redraw_sun_maps. KERN_SUN_TERRAIN_LOD_DAMAGE=1: old behaviour.
override TERRAIN_LOD_DAMAGE:bool=false;
override REPORT_CHANGED_CASTERS:bool=false;
fn terrain_patch(s:Snapshot)->bool {let flags=s.words[4].w;return (flags&128u)!=0u && ((flags>>24u)&7u)==1u;}
@compute @workgroup_size(64) fn track(@builtin(global_invocation_id) id:vec3<u32>) {
 let i=id.x;if i>=state.counts.x+state.counts.y {return;}
 let voxel=i>=state.counts.x;var now:Snapshot;var slot=false;
 if voxel {
  let index=i-state.counts.x;let v=volumes[index];
  for(var k=0u;k<3u;k++){now.words[k]=bitcast<vec4<u32>>(v.inverse[k]);}
  now.words[3]=bitcast<vec4<u32>>(v.low);now.words[4]=bitcast<vec4<u32>>(v.high);now.words[5]=v.identity;
  slot=index<state.counts.z;
  if slot {now.words[6].x=choices[index+state.counts.z];}
 }else {
  let s=sources[i];for(var k=0u;k<3u;k++){now.words[k]=bitcast<vec4<u32>>(s.rows[k]);}
  now.words[3]=bitcast<vec4<u32>>(s.sphere);now.words[4]=s.tail;
  slot=i>=state.counts.w && i-state.counts.w<state.counts.z;
  if slot {now.words[6].x=choices[i-state.counts.w+state.counts.z];}
 }
 let old=history[i];var changed=false;var first=8u;
 for(var k=0u;k<8u;k++){let differs=any(old.words[k]!=now.words[k]);if REPORT_CHANGED_CASTERS && differs && first==8u {first=k;}changed=changed || differs;}
 let retessellated=!TERRAIN_LOD_DAMAGE && !voxel && terrain_patch(now) && terrain_patch(old);
 if changed && !retessellated {
  mark_snapshot(old,voxel,slot);mark_snapshot(now,voxel,slot);
  // Diagnostics (KERN_SUN_DAMAGE_REPORT): changed casters by kind and by
  // the first differing snapshot row, after the masks.
  if REPORT_CHANGED_CASTERS {atomicAdd(&damage[MAX_MAPS*128u+select(0u,8u,voxel)+first],1u);}
 }
 // A skinned body (flag 64) moves its limbs within its sphere while its
 // instance stays the same.
 else if !voxel && state.control.z!=0u && (now.words[4].w&64u)!=0u {mark_snapshot(now,false,slot);}
 // A forced map is wholly dirty; it still resynchronizes the history.
 if changed || state.control.y!=0u {history[i]=now;}
}
