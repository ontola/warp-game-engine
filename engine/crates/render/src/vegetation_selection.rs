//! Adapt real cooked plants to shared GPU selection without cloning geometry
//! or creating scene owners per instance. Representation IDs address this table,
//! not transient scene/pool slots. Optical admission uses existing cook evidence.
use super::*;
use crate::foliage_select::{Node, NONE};

#[derive(Clone,Copy,Debug,PartialEq)]
pub enum SelectedRepresentation {
    /// Fine source members on exactly this branch, not its descendants.
    SourceBranch { branch:u32, branch_id:u64 },
    /// Branch zero's aggregate covers the whole plant; others cover their
    /// own members. Keep the original cooked volume/material/normal data.
    Voxel { branch:u32, branch_id:u64, level:u32 },
    /// A spatial group volume transformed by an existing articulated frame.
    GroupVoxel { group:u32, frame_branch:u32, level:u32 },
    /// The same group as textured cards (group 0: the whole plant), in the
    /// frame branch's space. The step between its voxels and its source.
    Card { group:u32, frame_branch:u32 },
}
/// What a card stands off from the source geometry it replaces, metres: the
/// depth of the sprays a card flattens (its wood is cut at 3 cm). At the
/// source cut's floor needles take over some 25 m away at 1440p.
pub const CARD_ERROR_M:f32=0.08;
/// Share of the sway a card holds still that counts as its error. All of it
/// (over a metre in a grown crown) would keep whole trees off cards out to
/// where nobody can see a twig move against its neighbours.
pub const CARD_SWAY_SHARE:f32=0.1;
#[derive(Clone,Debug)]
pub struct SharedSelectionRecipe {
    pub nodes:Vec<Node>,
    pub representations:Vec<SelectedRepresentation>,
    /// Conservative entire-plant animated bound. Used even for the fallback.
    pub sphere:[f32;4],
}

fn enclosing(spheres:&[[f32;4]])->[f32;4] {
    let mut lo=Vec3::splat(f32::INFINITY);let mut hi=Vec3::splat(f32::NEG_INFINITY);
    for s in spheres {let c=Vec3::from_slice(s);lo=lo.min(c-Vec3::splat(s[3]));hi=hi.max(c+Vec3::splat(s[3]));}
    let centre=(lo+hi)*0.5;
    let radius=spheres.iter().map(|s|centre.distance(Vec3::from_slice(s))+s[3]).fold(0.,f32::max);
    centre.extend(radius*1.00001+0.00001).to_array()
}

/// Offline cook evidence, before spatial error or residency budgets apply.
#[derive(Clone,Debug,serde::Serialize)]
pub struct SelectionEvidence {
    pub branches:usize,pub root_voxel_candidates:usize,pub admitted_root_candidates:usize,
    pub geometry_groups:usize,pub geometry_volume_assets:usize,
    pub voxel_candidates:usize,pub admitted_voxel_candidates:usize,
    pub root_errors:Vec<[f32;3]>,
    /// Geometry groups (the runtime voxel chain under the root): voxel
    /// candidates, admitted ones, groups left with none admitted, and the
    /// worst [coverage, colour] error among rejected candidates.
    pub group_voxel_candidates:usize,pub admitted_group_candidates:usize,
    pub groups_without_admitted:usize,pub worst_rejected_group_errors:[f32;2],
}
pub(super) fn admission_footprint(c:&crate::aggregate_lod::Candidate,p:crate::aggregate_lod::Policy)->Option<f32> {
    if !p.allow_sampled_optics || c.source_only {return None;}
    if c.voxel_coverage_error<=p.max_coverage_error && c.voxel_color_error<=p.max_color_error {return Some(0.);}
    c.filtered.iter().filter(|f|f.footprint_m.is_finite() && f.footprint_m>0. && f.coverage_error<=p.max_coverage_error && f.color_error<=p.max_color_error)
        .map(|f|f.footprint_m).min_by(f32::total_cmp)
}
fn admitted(c:&crate::aggregate_lod::Candidate,p:crate::aggregate_lod::Policy)->bool {admission_footprint(c,p).is_some()}
impl CookedPlant {
    pub fn selection_evidence(&self,policy:crate::aggregate_lod::Policy)->SelectionEvidence {
        let root=self.branches.first().map(|b|b.aggregate.as_slice()).unwrap_or(&[]);
        SelectionEvidence {
            geometry_groups:self.geometry.len(),geometry_volume_assets:self.stats.geometry_volume_assets,
            branches:self.branches.len(),root_voxel_candidates:root.iter().filter(|c|!c.source_only).count(),
            admitted_root_candidates:root.iter().filter(|c|admitted(c,policy)).count(),
            voxel_candidates:self.branches.iter().flat_map(|b|&b.aggregate).filter(|c|!c.source_only).count(),
            admitted_voxel_candidates:self.branches.iter().flat_map(|b|&b.aggregate).filter(|c|admitted(c,policy)).count(),
            root_errors:root.iter().filter(|c|!c.source_only).map(|c|[c.spatial_error,c.voxel_coverage_error,c.voxel_color_error]).collect(),
            group_voxel_candidates:self.geometry.iter().flat_map(|g|&g.aggregate).filter(|c|!c.source_only).count(),
            admitted_group_candidates:self.geometry.iter().flat_map(|g|&g.aggregate).filter(|c|admitted(c,policy)).count(),
            groups_without_admitted:self.geometry.iter().filter(|g|g.volume.is_some()&&!g.aggregate.iter().any(|c|admitted(c,policy))).count(),
            worst_rejected_group_errors:self.geometry.iter().flat_map(|g|&g.aggregate).filter(|c|!admitted(c,policy))
                .fold([0f32;2],|w,c|[w[0].max(c.voxel_coverage_error),w[1].max(c.voxel_color_error)]),
        }
    }
    /// Build once per species/recipe. No world placements, camera or near-tree
    /// count participate. Fine branches retain exact source membership IDs.
    /// This adapter currently admits measured VOXEL candidates and exact-source
    /// leaves. It does not export measured simplified-triangle alternatives.
    pub fn shared_selection_recipe(&self,policy:crate::aggregate_lod::Policy)->Result<SharedSelectionRecipe,String> {
        self.selection_recipe(policy,false)
    }
    /// With `cards`, every voxel chain that has a cooked card mesh ends in
    /// it, and only the card's children hold the group's source.
    pub(crate) fn selection_recipe(&self,policy:crate::aggregate_lod::Policy,cards:bool)->Result<SharedSelectionRecipe,String> {
        let cards=self.cards.as_ref().filter(|_|cards);
        if ![policy.max_coverage_error,policy.max_color_error].iter().all(|v|v.is_finite()&&*v>=0.&&*v<=1.) {
            return Err("invalid shared foliage optical policy".into());
        }
        let root=self.branches.first().ok_or("empty cooked plant")?;
        let volume=root.volume.as_ref().ok_or("shared selection requires a cooked whole-subtree root")?;
        if root.aggregate.is_empty() || volume.levels.is_empty() || root.parent.is_some() {
            return Err("shared selection requires cook_aggregate hierarchy/evidence".into());
        }
        let mut bounds=Vec::with_capacity(self.branches.len());
        for (i,b) in self.branches.iter().enumerate() {
            let mut local=Vec::new();
            for p in self.placements.iter().filter(|p|p.branch==i) {
                let sphere=self.primitives[p.primitive].mesh.sphere;
                let m=p.rest;let c=m.transform_point3(Vec3::from_slice(&sphere));
                // Conservative for authored shear as well as rotated/nonuniform scale.
                let row=(0..3).map(|r|m.row(r).truncate().abs().element_sum()).fold(0.,f32::max);
                let col=(0..3).map(|c|m.col(c).truncate().abs().element_sum()).fold(0.,f32::max);
                let scale=(row*col).sqrt();
                local.push(c.extend(sphere[3]*scale).to_array());
            }
            if let Some(asset)=b.volume.as_ref().filter(|_|i!=0) {
                let (lo,hi)=support(asset);local.push(((lo+hi)*0.5).extend((hi-lo).length()*0.5).to_array());
            }
            if local.is_empty(){bounds.push(None);continue;}
            let s=enclosing(&local);let c=b.assembly_rest.transform_point3(Vec3::from_slice(&s));
            let mut lever=Vec3::from_slice(&s).length()+s[3];let mut wind=0.;let mut k=i;
            loop {
                let branch=&self.branches[k];wind+=2.*(branch.max_angle*0.5).sin()*lever;
                if let Some(parent)=branch.parent {lever+=branch.rest.w_axis.truncate().length();k=parent as usize;}else{break;}
            }
            bounds.push(Some(c.extend(s[3]+wind).to_array()));
        }
        let mut root_bounds=bounds.iter().flatten().copied().collect::<Vec<_>>();
        let (lo,hi)=support(volume);let center=root.assembly_rest.transform_point3((lo+hi)*0.5);
        root_bounds.push(center.extend((hi-lo).length()*0.5+root.aggregate_motion_error).to_array());
        let sphere=enclosing(&root_bounds);
        let mut recipe=SharedSelectionRecipe {nodes:Vec::new(),representations:Vec::new(),sphere};
        // Resident fallback exists even if no root voxel meets the optical
        // policy. flags bit 0 prohibits normal selection of that fallback.
        recipe.representations.push(SelectedRepresentation::Voxel {branch:0,branch_id:root.id,level:volume.levels.len()as u32-1});
        recipe.nodes.push(Node {sphere,error:[0.;4],links:[1,0,0,1]});
        let candidates=|branch:usize| {
            let b=&self.branches[branch];
            let mut result=b.aggregate.iter().filter(|c|admitted(c,policy))
                .copied().collect::<Vec<_>>();
            result.sort_by(|a,b|b.spatial_error.total_cmp(&a.spatial_error).then(b.level.cmp(&a.level)));
            result
        };
        // A level's spatial error is its cell plus how far wind may move what
        // it holds still. A finer level of the same group moves no better, so
        // only the group's finest level carries the motion: that is where
        // the cut decides to split. With the motion on every level a grown
        // tree (over a metre of sway) stepped to its finest level wherever
        // that sway was more than the target, 150 m out with cells under a
        // pixel, and the splats ran out before the near trees got theirs.
        let level_error=|c:&crate::aggregate_lod::Candidate,volume:&VoxelAsset,finest:bool| {
            if finest {c.spatial_error} else {c.spatial_error.min(1.5*3.0f32.sqrt()*volume.levels[c.level as usize].cell_size)}
        };
        let push_chain=|recipe:&mut SharedSelectionRecipe,branch:usize,bound:[f32;4]|->Result<(),String> {
            let chain=candidates(branch);let last=chain.len().saturating_sub(1);
            for (k,c) in chain.into_iter().enumerate() {
                if !c.spatial_error.is_finite() || c.spatial_error<0. || self.branches[branch].volume.as_ref().is_none_or(|a|c.level as usize>=a.levels.len()) {
                    return Err("invalid cooked aggregate candidate".into());
                }
                let rep=recipe.representations.len()as u32;
                recipe.representations.push(SelectedRepresentation::Voxel {branch:branch as u32,branch_id:self.branches[branch].id,level:c.level});
                let next=recipe.nodes.len()as u32+1;
                let error=level_error(&c,self.branches[branch].volume.as_ref().unwrap(),k==last && !(branch==0 && cards.is_some_and(|c|c.has(0))));
                recipe.nodes.push(Node {sphere:bound,error:[error,admission_footprint(&c,policy).unwrap(),0.,0.],links:[next,0,rep,0]});
            }
            Ok(())
        };
        push_chain(&mut recipe,0,sphere)?;
        fn push_card(recipe:&mut SharedSelectionRecipe,group:u32,frame_branch:u32,motion:f32,bound:[f32;4]) {
            let rep=recipe.representations.len()as u32;let next=recipe.nodes.len()as u32+1;
            recipe.representations.push(SelectedRepresentation::Card {group,frame_branch});
            recipe.nodes.push(Node {sphere:bound,error:[CARD_ERROR_M+CARD_SWAY_SHARE*motion,0.,0.,0.],links:[next,0,rep,0]});
        }
        if cards.is_some_and(|c|c.has(0)) {push_card(&mut recipe,0,0,root.aggregate_motion_error,sphere);}
        let root_chain=recipe.nodes.len();
        // `above`: the finest cell of the nearest group above that has levels.
        fn emit_group(plant:&CookedPlant,group:usize,above:f32,recipe:&mut SharedSelectionRecipe,bounds:&[Option<[f32;4]>],policy:crate::aggregate_lod::Policy,
            cards:Option<&crate::plant_mesh_lod::ForestCards>,
            push_chain:&impl Fn(&mut SharedSelectionRecipe,usize,[f32;4])->Result<(),String>)->Result<(),String> {
            let g=&plant.geometry[group];
            if let Some(branch)=g.source_branch {
            let branch=branch as usize;let b=&plant.branches[branch];
            let bound=bounds[branch].ok_or("source branch has no bounds")?;
            let start=recipe.nodes.len();
            // Root volume represents ALL branches, so never reuse it as the
            // voxel alternative of the root's own trunk members.
            if branch!=0 {push_chain(recipe,branch,bound)?;}
            let rep=recipe.representations.len()as u32;
            recipe.representations.push(SelectedRepresentation::SourceBranch {branch:branch as u32,branch_id:b.id});
            let end=recipe.nodes.len()as u32+1;
            recipe.nodes.push(Node {sphere:bound,error:[0.;4],links:[NONE,end,rep,0]});
            for node in &mut recipe.nodes[start..] {node.links[1]=end;}
            }else {
                let start=recipe.nodes.len();let mut above=above;
                // A group between the whole plant and its branches is a step of
                // the cut only if it shows finer cells than what it replaces.
                // A grown oak's half crown fits 60 cm cells where the whole
                // tree has 30: stopping there drew balls.
                let finer=|volume:&VoxelAsset|g.aggregate.iter().filter(|c|!c.source_only && admitted(c,policy)).map(|c|volume.levels[c.level as usize].cell_size).fold(f32::INFINITY,f32::min);
                if let Some(volume)=g.volume.as_ref().filter(|v|finer(v)<above) {
                    above=finer(volume);
                    let mut components=g.members.iter().map(|&m|bounds[plant.placements[m as usize].branch].unwrap()).collect::<Vec<_>>();
                    let (lo,hi)=support(volume);let frame=&plant.branches[g.frame_branch as usize];
                    let center=frame.assembly_rest.transform_point3((lo+hi)*0.5);
                    components.push(center.extend((hi-lo).length()*0.5+wind_margin(plant,g.frame_branch as usize,volume,1.0)+g.motion_error).to_array());
                    let bound=enclosing(&components);
                    let mut candidates=g.aggregate.iter().filter(|c|admitted(c,policy)).collect::<Vec<_>>();
                    candidates.sort_by(|a,b|b.spatial_error.total_cmp(&a.spatial_error).then(b.level.cmp(&a.level)));
                    let last=candidates.len().saturating_sub(1);let card=cards.is_some_and(|c|c.has(group as u32));
                    for (k,c) in candidates.into_iter().enumerate() {
                        let rep=recipe.representations.len()as u32;let next=recipe.nodes.len()as u32+1;
                        recipe.representations.push(SelectedRepresentation::GroupVoxel {group:group as u32,frame_branch:g.frame_branch,level:c.level});
                        let error=if k==last && !card {c.spatial_error} else {c.spatial_error.min(1.5*3.0f32.sqrt()*volume.levels[c.level as usize].cell_size)};
                        recipe.nodes.push(Node {sphere:bound,error:[error,admission_footprint(c,policy).unwrap(),0.,0.],links:[next,0,rep,0]});
                    }
                    if card {push_card(recipe,group as u32,g.frame_branch,g.motion_error,bound);}
                }
                let chain_end=recipe.nodes.len();
                for child in g.children.ok_or("geometry group has neither children nor source")? {
                    emit_group(plant,child as usize,above,recipe,bounds,policy,cards,push_chain)?;
                }
                let end=recipe.nodes.len()as u32;
                if start<chain_end {
                    let mut bound=recipe.nodes[start].sphere;let center=Vec3::from_slice(&bound);
                    for node in &recipe.nodes[chain_end..] {bound[3]=bound[3].max(center.distance(Vec3::from_slice(&node.sphere))+node.sphere[3]);}
                    for node in &mut recipe.nodes[start..chain_end] {node.links[1]=end;node.sphere=bound;}
                }
            }
            Ok(())
        }
        if self.geometry.is_empty(){return Err("shared selection requires cooked geometry groups".into());}
        let whole=candidates(0).iter().map(|c|volume.levels[c.level as usize].cell_size).fold(f32::INFINITY,f32::min);
        emit_group(self,0,whole,&mut recipe,&bounds,policy,cards,&push_chain)?;
        let end=recipe.nodes.len()as u32;
        if end as usize==root_chain {return Err("shared plant has no source leaves".into());}
        let mut sphere=sphere;let center=Vec3::from_slice(&sphere);
        for node in &recipe.nodes[root_chain..] {sphere[3]=sphere[3].max(center.distance(Vec3::from_slice(&node.sphere))+node.sphere[3]);}
        recipe.sphere=sphere;
        for node in &mut recipe.nodes[..root_chain] {node.links[1]=end;node.sphere=sphere;}
        Ok(recipe)
    }
}
