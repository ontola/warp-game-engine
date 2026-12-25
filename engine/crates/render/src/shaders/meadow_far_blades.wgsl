// Far blades are thinner than a pixel, and a patch keeps forty of them. Once
// their mean width falls under meadow.distances.y pixels, a patch draws fewer
// and wider ones that cover the same area, down to the share in distances.x
// (zero draws them all). The last source LOD holds only the blades that are
// left by then. Never before the six-segment cut, so near grass is untouched.
const MEADOW_BLADE_WIDTH:f32=0.04;
fn meadow_blade_share(root:vec3<f32>,scale:f32,camera:vec4<f32>)->f32 {
    if meadow.distances.x<=0.0 || meadow.wind_history.w<=0.5 {return 1.0;}
    let reach=max(6.0,0.5*MEADOW_BLADE_WIDTH*camera.w/meadow.distances.y);
    return clamp(scale*reach/max(distance(root,camera.xyz),1e-3),meadow.distances.x,1.0);
}
// Sum over j=0,1,2,... of clamp((x-j)/MEADOW_BLADE_FADE,0,1).
const MEADOW_BLADE_FADE:f32=6.0;
fn meadow_faded_blades(x:f32)->f32 {
    if x<=0.0 {return 0.0;}
    if x>=MEADOW_BLADE_FADE {return x-0.5*(MEADOW_BLADE_FADE-1.0);}
    let whole=floor(x);
    return (whole+1.0)*(x-whole+0.5*whole)/MEADOW_BLADE_FADE;
}
// Width factor of one blade. The recipe orders a patch's blades so that any
// leading part is spread evenly. A blade that goes narrows over a stretch of
// distance, together with a few others, and the rest take over its width.
fn meadow_blade_widening(blade:u32,share:f32)->f32 {
    if share>=1.0 {return 1.0;}
    let all=f32(meadow.lods[1].y/3u);let kept=f32(meadow.lods[2].y/3u);
    if kept>=all {return 1.0;}
    let extra=all-kept;let floor_share=meadow.distances.x;
    let x=(share-floor_share)/(1.0-floor_share)*(extra+MEADOW_BLADE_FADE);
    let drawn=kept+meadow_faded_blades(x)-meadow_faded_blades(x-extra);
    let index=f32(blade);
    let weight=select(clamp((x-(index-kept))/MEADOW_BLADE_FADE,0.0,1.0),1.0,index<kept);
    return weight*all/drawn;
}
