//! The OpenXR session and frame loop, shared by the Quest (Android) host
//! and the PC host (any OpenXR runtime: Virtual Desktop, Quest Link, SteamVR).
use anyhow::{Context, Result, ensure};
use openxr as xr;
use crate::{Eye, Game, Pose, Tracking};
use std::time::{Duration,Instant};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

/// How the game's picture reaches the eye images.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Present {
    /// The game draws straight into the eye images (Quest's minimum renderer).
    Direct,
    /// The game draws both eyes side by side into its own texture (the full
    /// renderer on a PC), copied into the eye images; `scale` of the
    /// runtime's recommended size per axis.
    Copy { scale: f32 },
}

pub(crate) fn pose(p:xr::Posef)->Pose {
    Pose {position:glam::Vec3::new(p.position.x,p.position.y,p.position.z),
        orientation:glam::Quat::from_xyzw(p.orientation.x,p.orientation.y,p.orientation.z,p.orientation.w)}
}
const VIEW:xr::ViewConfigurationType=xr::ViewConfigurationType::PRIMARY_STEREO;
const HUD:[u32;2]=crate::HUD_SIZE;
fn swapchain(session:&xr::Session<xr::Vulkan>,size:[u32;2],layers:u32)->Result<xr::Swapchain<xr::Vulkan>> {
    Ok(session.create_swapchain(&xr::SwapchainCreateInfo {create_flags:xr::SwapchainCreateFlags::EMPTY,
        usage_flags:xr::SwapchainUsageFlags::COLOR_ATTACHMENT|xr::SwapchainUsageFlags::TRANSFER_DST,
        format:ash::vk::Format::R8G8B8A8_SRGB.as_raw() as _,sample_count:1,width:size[0],height:size[1],face_count:1,array_size:layers,mip_count:1})?)
}

/// The share of a picture (seen with `fov`) that triangles in tangents cover.
fn covered(fov:&xr::Fovf,vertices:&[[f32;2]],indices:&[u32])->f32 {
    let at=|i:u32|vertices.get(i as usize).map_or(glam::Vec2::ZERO,|v|glam::Vec2::from(*v));
    let picture=(fov.angle_right.tan()-fov.angle_left.tan())*(fov.angle_up.tan()-fov.angle_down.tan());
    indices.chunks_exact(3).map(|t| {let a=at(t[0]);(at(t[1])-a).perp_dot(at(t[2])-a).abs()*0.5}).sum::<f32>()/picture.abs().max(1e-6)
}

/// What the lens never shows of each eye's picture: triangles in clip space.
fn hidden_area(session:&xr::Session<xr::Vulkan>,views:&[xr::View])->[Vec<[f32;2]>;2] {
    std::array::from_fn(|i| {
        let fov=&views[i].fov;
        match session.get_visibility_mask_khr(VIEW,i as u32,xr::VisibilityMaskTypeKHR::HIDDEN_TRIANGLE_MESH) {
            Ok(mask)=>{
                let vertices:Vec<_>=mask.vertices.iter().map(|v|[v.x,v.y]).collect();
                log::info!("Eye {i}: the lens hides {:.1}% of the picture ({} triangles), fov {fov:?}",covered(fov,&vertices,&mask.indices)*100.0,mask.indices.len()/3);
                in_clip(fov,&vertices,&mask.indices)
            }
            Err(e)=>{log::warn!("lens mask of eye {i}: {e}");Vec::new()}
        }
    })
}

/// Triangles in tangents, as clip space corners of the picture `fov` shows.
fn in_clip(fov:&xr::Fovf,vertices:&[[f32;2]],indices:&[u32])->Vec<[f32;2]> {
    let (l,r,u,d)=(fov.angle_left.tan(),fov.angle_right.tan(),fov.angle_up.tan(),fov.angle_down.tan());
    indices.chunks_exact(3).filter(|t|t.iter().all(|&k|(k as usize)<vertices.len())).flatten()
        .map(|&k| {let [x,y]=vertices[k as usize];[(x-l)/(r-l)*2.0-1.0,(y-d)/(u-d)*2.0-1.0]}).collect()
}

/// The OpenXR session's frame loop until the runtime or `stop` ends it.
pub(crate) fn run<P:xr::PlatformInfo+?Sized>(entry:xr::Entry, platform:&P, mut game:impl Game, stop:Arc<AtomicBool>, present:Present)->Result<()> {
    let available=entry.enumerate_extensions()?;
    ensure!(available.khr_vulkan_enable,"OpenXR runtime lacks XR_KHR_vulkan_enable");
    let mut extensions=xr::ExtensionSet::default();
    extensions.khr_vulkan_enable=true;
    #[cfg(target_os = "android")] { extensions.khr_android_create_instance=true; }
    extensions.fb_display_refresh_rate=available.fb_display_refresh_rate;
    extensions.ext_performance_settings=available.ext_performance_settings;
    extensions.khr_visibility_mask=available.khr_visibility_mask;
    let instance=entry.create_instance(&xr::ApplicationInfo {application_name:game.name(),application_version:1,
        engine_name:"Warp",engine_version:1,api_version:xr::Version::new(1,0,0)},&extensions,&[],platform)?;
    let system=instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    let config=instance.enumerate_view_configuration_views(system,VIEW)?;
    ensure!(config.len()==2,"runtime did not return two stereo views");
    // Full resolution recommended by the runtime for its lens distortion.
    let size=[config.iter().map(|v|v.recommended_image_rect_width).max().unwrap(),
        config.iter().map(|v|v.recommended_image_rect_height).max().unwrap()];
    // A PC renderer may draw fewer pixels than the runtime recommends; the
    // compositor scales the eye images up.
    let size=match present { Present::Copy{scale}=>size.map(|s|((s as f32*scale.clamp(0.2,1.0)) as u32).max(64)), Present::Direct=>size };
    let (bridge,binding)=unsafe {crate::vulkan::Bridge::new(&instance,system)}?;
    log::info!("Warp OpenXR GPU {}, eye size {:?}",bridge.gpu.info.name,size);
    game.diagnose(&bridge.gpu).map_err(anyhow::Error::msg)?;
    let (session,mut waiter,mut stream)=unsafe {instance.create_session::<xr::Vulkan>(system,&binding)}?;
    let desired_refresh=if extensions.fb_display_refresh_rate {
        let rates=session.enumerate_display_refresh_rates()?;
        log::info!("Supported display rates: {rates:?}");
        game.refresh_rate().filter(|requested| {
            let supported=rates.iter().any(|r|(*r-requested).abs()<0.1);
            if !supported {log::warn!("Requested {requested} Hz is not exposed by this runtime");}
            supported
        })
    }else {None};
    ensure!(session.enumerate_swapchain_formats()?.contains(&(ash::vk::Format::R8G8B8A8_SRGB.as_raw() as u32)),"runtime lacks RGBA8 sRGB swapchain");
    // LOCAL remains valid with Quest's stationary boundary, where STAGE can
    // be created successfully yet reports invalid poses. The game calibrates
    // eye height once, so neither a floor nor a room setup is required.
    let stage=session.create_reference_space(xr::ReferenceSpaceType::LOCAL,xr::Posef::IDENTITY).context("LOCAL reference space")?;
    let head=session.create_reference_space(xr::ReferenceSpaceType::VIEW,xr::Posef::IDENTITY)?;
    let mut actions=crate::actions::Actions::new(&instance,&session)?;
    let mut color=swapchain(&session,size,1)?;
    let mut right=swapchain(&session,size,1)?;
    let mut ui=swapchain(&session,HUD,1)?;
    let mut vision=swapchain(&session,[1,1],1)?;
    let mut vision_bg=swapchain(&session,[1,1],1)?;
    let color_targets=unsafe{bridge.import_targets(&color.enumerate_images()?,size)}?;
    let right_targets=unsafe{bridge.import_targets(&right.enumerate_images()?,size)}?;
    let ui_targets=unsafe{bridge.import_targets(&ui.enumerate_images()?,HUD)}?;
    let vision_targets=unsafe{bridge.import_targets(&vision.enumerate_images()?,[1,1])}?;
    let vision_bg_targets=unsafe{bridge.import_targets(&vision_bg.enumerate_images()?,[1,1])}?;
    let mut hud=render::hud::HudRenderer::new(&bridge.gpu,wgpu::TextureFormat::Rgba8UnormSrgb).map_err(anyhow::Error::msg)?;
    let mut running=false; let mut focused=false; let mut destroyed=false;
    let mut event=xr::EventDataBuffer::new(); let mut last=Instant::now(); let mut recentered=false;
    let profile=std::path::Path::new("xr-profile").exists();
    let mut detail=[0.0f64;5];let mut detail_max=[0.0f64;5];
    let mut in_flight=std::collections::VecDeque::<wgpu::SubmissionIndex>::new();
    let mut longest=0.0f64;
    let mut frames=0u64; let mut report=Instant::now(); let mut timings=[0.0f64;6];
    #[cfg(not(target_os = "android"))]
    let mut mirror=match present { Present::Copy{..}=>crate::mirror::Mirror::open(game.name(),&bridge.instance,&bridge.adapter,&bridge.gpu), Present::Direct=>None };
    #[cfg(not(target_os = "android"))]
    let mut leaving=false;
    while !destroyed && !stop.load(Ordering::Acquire) {
        // The window beside the headset was closed.
        #[cfg(not(target_os = "android"))]
        if !leaving && mirror.as_ref().is_some_and(|m|m.closed()) {if !running {break;} leaving=true;session.request_exit()?;}
        while let Some(event)=instance.poll_event(&mut event)? {
            match event {
                xr::Event::SessionStateChanged(e)=> {
                    log::info!("OpenXR state {:?}",e.state());
                    focused=e.state()==xr::SessionState::FOCUSED;
                    game.focus(focused);
                    match e.state() {
                        xr::SessionState::READY=>{
                            session.begin(VIEW)?;running=true;last=Instant::now();
                            if let Some(ext)=instance.exts().ext_performance_settings.as_ref() {
                                for domain in [xr::PerfSettingsDomainEXT::CPU,xr::PerfSettingsDomainEXT::GPU] {
                                    let result=unsafe{(ext.perf_settings_set_performance_level)(session.as_raw(),domain,xr::PerfSettingsLevelEXT::SUSTAINED_HIGH)};
                                    log::info!("Sustained performance {domain:?}: {result:?}");
                                }
                            }
                            if let Some(hz)=desired_refresh {
                                if let Err(e)=session.request_display_refresh_rate(hz) {log::warn!("Display rate request failed: {e}");}
                            }
                            if extensions.fb_display_refresh_rate {log::info!("Current display rate: {} Hz",session.get_display_refresh_rate()?);}
                        },
                        xr::SessionState::STOPPING=>{session.end()?;running=false;},
                        xr::SessionState::EXITING|xr::SessionState::LOSS_PENDING=>destroyed=true,
                        _=>{}
                    }
                }
                xr::Event::DisplayRefreshRateChangedFB(e)=>log::info!("Display rate changed to {} Hz",e.to_display_refresh_rate()),
                xr::Event::InstanceLossPending(_)=>destroyed=true,
                xr::Event::ReferenceSpaceChangePending(_)=>recentered=true,
                _=>{}
            }
        }
        if destroyed {break;} if !running {std::thread::sleep(Duration::from_millis(20));continue;}
        let frame_start=Instant::now();
        let state=waiter.wait()?;
        // The CPU works at most one frame ahead of the GPU: the last frame may
        // still be drawing while this one is prepared, the one before it not.
        // (Waiting for the last one would put CPU and GPU time end to end.)
        let pace_start=Instant::now();
        while in_flight.len()>1 {if let Some(older)=in_flight.pop_front() {bridge.gpu.wait_for(older);}}
        let paced=pace_start.elapsed();
        {let _turn=bridge.gpu.queue_turn();stream.begin()?;}
        let now=Instant::now(); let dt=(now-last).as_secs_f32().min(0.1);longest=longest.max((now-last).as_secs_f64()*1000.0);last=now;
        if !state.should_render {let _turn=bridge.gpu.queue_turn();stream.end(state.predicted_display_time,xr::EnvironmentBlendMode::OPAQUE,&[])?;continue;}
        let (flags,views)=session.locate_views(VIEW,state.predicted_display_time,&stage)?;
        let h=head.locate(&stage,state.predicted_display_time)?;
        let valid=flags.contains(xr::ViewStateFlags::POSITION_VALID|xr::ViewStateFlags::ORIENTATION_VALID)
            && h.location_flags.contains(xr::SpaceLocationFlags::POSITION_VALID|xr::SpaceLocationFlags::ORIENTATION_VALID);
        if !valid||views.len()!=2 {let _turn=bridge.gpu.queue_turn();stream.end(state.predicted_display_time,xr::EnvironmentBlendMode::OPAQUE,&[])?;continue;}
        let (controls,turn,[left_aim,aim],hands,squeeze)=actions.sample(&session,&stage,state.predicted_display_time,focused)?;
        let tracking=Tracking {eyes:std::array::from_fn(|i|Eye {pose:pose(views[i].pose),fov:[views[i].fov.angle_left,views[i].fov.angle_right,views[i].fov.angle_up,views[i].fov.angle_down]}),
            head:pose(h.pose),aim,left_aim,hands,squeeze,controls,turn,focused,recentered:std::mem::take(&mut recentered)};
        if game.quit() { session.request_exit()?; let _turn=bridge.gpu.queue_turn(); stream.end(state.predicted_display_time,xr::EnvironmentBlendMode::OPAQUE,&[])?; continue; }
        if frames==0 {
            if extensions.khr_visibility_mask {game.lenses(hidden_area(&session,&views));} else {log::info!("Runtime reports no lens mask (XR_KHR_visibility_mask)");}
            log::info!("Drawing first native Warp stereo frame");
        }
        let acquire_start=Instant::now();
        // The runtime submits to the game's queue: nobody else may meanwhile.
        let (color_index,right_index,ui_index)={let _turn=bridge.gpu.queue_turn();
            (color.acquire_image()?,right.acquire_image()?,ui.acquire_image()?)};
        for chain in [&mut color,&mut right,&mut ui] {chain.wait_image(xr::Duration::INFINITE)?;}
        let draw_start=Instant::now();
        let eyes=[&color_targets.images[color_index as usize],&right_targets.images[right_index as usize]];
        let output=match present {
            Present::Direct=>game.frame(&bridge.gpu,&tracking,size,dt,Some(&eyes)).map_err(anyhow::Error::msg)?,
            Present::Copy{..}=>{
                // Both eyes side by side in the game's texture: copy each half.
                let output=game.frame(&bridge.gpu,&tracking,size,dt,None).map_err(anyhow::Error::msg)?;
                let mut enc=bridge.gpu.device.create_command_encoder(&Default::default());
                if let Some(color)=&output.color {
                    for (i,eye) in eyes.iter().enumerate() {
                        enc.copy_texture_to_texture(wgpu::TexelCopyTextureInfo{texture:color,mip_level:0,origin:wgpu::Origin3d{x:i as u32*size[0],y:0,z:0},aspect:wgpu::TextureAspect::All},
                            wgpu::TexelCopyTextureInfo{texture:eye,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
                            wgpu::Extent3d{width:size[0].min(color.width().saturating_sub(i as u32*size[0])),height:size[1].min(color.height()),depth_or_array_layers:1});
                    }
                }
                // OpenXR takes the images back as colour attachments: a pass
                // moves them out of the copy layout (and blacks them out while
                // the game has no picture yet, as when its scene is building).
                let load=if output.color.is_some() {wgpu::LoadOp::Load} else {wgpu::LoadOp::Clear(wgpu::Color::BLACK)};
                for eye in eyes.iter() {
                    let view=eye.create_view(&Default::default());
                    let _pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("eye back to attachment"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{
                        view:&view,depth_slice:None,resolve_target:None,ops:wgpu::Operations{load,store:wgpu::StoreOp::Store}})],..Default::default()});
                }
                bridge.gpu.submit([enc.finish()]);
                output
            }
        };
        // Touch is a nicety: a runtime that refuses it does not end the game.
        if let Err(e)=actions.vibrate(&session,game.vibration()) {log::warn!("vibration: {e}");}
        let hud_start=Instant::now();
        let (hud_parts,hud_stats)=crate::draw_hud_timed(&bridge.gpu,&mut hud,&output.hud,&ui_targets.images[ui_index as usize]).map_err(anyhow::Error::msg)?;
        let mut overlay_parts=[0.0f64;2];
        let mut tinted=[false;2];
        for (i,(chain,targets,tints)) in [(&mut vision_bg,&vision_bg_targets,&output.hud.vision_background_tints),(&mut vision,&vision_targets,&output.hud.vision_tints)].into_iter().enumerate() {
            if !tints.is_empty() {
                let start=Instant::now();let index={let _turn=bridge.gpu.queue_turn();chain.acquire_image()?};chain.wait_image(xr::Duration::INFINITE)?;
                overlay_parts[0]+=start.elapsed().as_secs_f64()*1000.;let start=Instant::now();
                crate::draw_vision(&bridge.gpu,tints,&targets.images[index as usize]);tinted[i]=true;overlay_parts[1]+=start.elapsed().as_secs_f64()*1000.;
            }
        }
        let parts=[hud_parts[0],hud_parts[1],hud_parts[2],overlay_parts[0],overlay_parts[1]];
        if profile {
            for i in 0..5 {detail[i]+=parts[i];detail_max[i]=detail_max[i].max(parts[i]);}
            if parts.iter().sum::<f64>()>4. {log::info!("XR detail hitch frame={} hud_prepare/encode/submit/overlay_acquire/submit_ms={:?} text={} vertices={} tints={:?} reshaped={} upload/shape/warm/outline/atlas_ms={:?}",frames,parts,output.hud.text.len(),output.hud.vertices.len(),tinted,hud_stats.reshaped,hud_stats.phase_ms);}
            if frames>0&&frames%120==0 {log::info!("XR detail 120 frames mean={:?} max={:?}",detail.map(|v|v/120.),detail_max);detail.fill(0.);detail_max.fill(0.);}
        }
        #[cfg(not(target_os = "android"))]
        if let Some(m)=&mut mirror {
            let quad=output.hud_at.unwrap_or_else(||crate::Quad::locked(tracking.head));
            if let Err(e)=m.show(&bridge.gpu,output.color.as_ref(),size,&tracking.eyes[0],&hud,&quad) {log::warn!("window beside the headset: {e}");mirror=None;}
        }
        let gpu_start=Instant::now();
        // On a PC the runtime orders its work after ours on the shared queue,
        // so the next frame can be prepared while the GPU draws this one.
        match present { Present::Copy{..}=>in_flight.push_back(bridge.gpu.submit([])), Present::Direct=>bridge.gpu.wait() }
        let end_start=Instant::now();
        let turn=bridge.gpu.queue_turn();
        color.release_image()?;right.release_image()?;ui.release_image()?;
        if tinted[0]{vision_bg.release_image()?;}if tinted[1]{vision.release_image()?;}
        let rect=xr::Rect2Di {offset:xr::Offset2Di{x:0,y:0},extent:xr::Extent2Di{width:size[0] as i32,height:size[1] as i32}};
        let projection_views:Vec<_>=views.iter().enumerate().map(|(i,v)|xr::CompositionLayerProjectionView::new().pose(v.pose).fov(v.fov)
            .sub_image(xr::SwapchainSubImage::new().swapchain(if i==0{&color}else{&right}).image_array_index(0).image_rect(rect))).collect();
        let projection=xr::CompositionLayerProjection::new().space(&stage).views(&projection_views);
        // Keep original menus/cards legible at a comfortable fixed distance.
        // HUD rendering is premultiplied by normal alpha blending onto clear.
        // A game can also stand the quad still in the room.
        let quad_at=output.hud_at.unwrap_or_else(||crate::Quad::locked(Pose::default()));
        let (p,q)=(quad_at.pose.position,quad_at.pose.orientation);
        let quad=xr::CompositionLayerQuad::new().space(if output.hud_at.is_some(){&stage}else{&head}).eye_visibility(xr::EyeVisibility::BOTH)
            .layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA)
            .pose(xr::Posef {orientation:xr::Quaternionf{x:q.x,y:q.y,z:q.z,w:q.w},position:xr::Vector3f{x:p.x,y:p.y,z:p.z}})
            .size(xr::Extent2Df{width:quad_at.metres[0],height:quad_at.metres[1]})
            .sub_image(xr::SwapchainSubImage::new().swapchain(&ui).image_array_index(0).image_rect(xr::Rect2Di{offset:xr::Offset2Di{x:0,y:0},extent:xr::Extent2Di{width:HUD[0] as i32,height:HUD[1] as i32}}));
        let tint_views:Vec<_>=views.iter().map(|v|xr::CompositionLayerProjectionView::new().pose(v.pose).fov(v.fov)
            .sub_image(xr::SwapchainSubImage::new().swapchain(&vision).image_array_index(0)
                .image_rect(xr::Rect2Di{offset:xr::Offset2Di{x:0,y:0},extent:xr::Extent2Di{width:1,height:1}}))).collect();
        let tint=xr::CompositionLayerProjection::new().space(&stage).layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA).views(&tint_views);
        let bg_views:Vec<_>=views.iter().map(|v|xr::CompositionLayerProjectionView::new().pose(v.pose).fov(v.fov)
            .sub_image(xr::SwapchainSubImage::new().swapchain(&vision_bg).image_array_index(0)
                .image_rect(xr::Rect2Di{offset:xr::Offset2Di{x:0,y:0},extent:xr::Extent2Di{width:1,height:1}}))).collect();
        let bg=xr::CompositionLayerProjection::new().space(&stage).layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA).views(&bg_views);
        match tinted {
            [false,false]=>stream.end(state.predicted_display_time,xr::EnvironmentBlendMode::OPAQUE,&[&projection,&quad])?,
            [true,false]=>stream.end(state.predicted_display_time,xr::EnvironmentBlendMode::OPAQUE,&[&projection,&bg,&quad])?,
            [false,true]=>stream.end(state.predicted_display_time,xr::EnvironmentBlendMode::OPAQUE,&[&projection,&quad,&tint])?,
            [true,true]=>stream.end(state.predicted_display_time,xr::EnvironmentBlendMode::OPAQUE,&[&projection,&bg,&quad,&tint])?,
        }
        drop(turn);
        for (total,span) in timings.iter_mut().zip([acquire_start-frame_start-paced,draw_start-acquire_start,hud_start-draw_start,gpu_start-hud_start,end_start-gpu_start+paced,end_start.elapsed()]) { *total+=span.as_secs_f64()*1000.0; }
        frames+=1;
        if frames==1 {log::info!("First native Warp stereo frame submitted");report=Instant::now();timings.fill(0.0);longest=0.0;}
        if frames>1 && (frames-1)%30==0 {log::info!("30 frames submitted in {:.2}s ({:.1} fps), focused={}, controller={}, longest frame {:.1} ms, mean ms wait/acquire/game/hud/gpu/end={:?}",report.elapsed().as_secs_f32(),30.0/report.elapsed().as_secs_f32(),focused,tracking.aim.is_some(),longest,timings.map(|t|(t/30.0*100.0).round()/100.0));report=Instant::now();timings.fill(0.0);}
    }
    bridge.gpu.wait();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_triangle_hides_its_share_of_the_picture() {
        let side=std::f32::consts::FRAC_PI_4;
        let fov=xr::Fovf{angle_left:-side,angle_right:side,angle_up:side,angle_down:-side};
        // Half of one quarter of the picture, in either winding.
        let corner=[[1.0,1.0],[0.0,1.0],[1.0,0.0]];
        assert!((covered(&fov,&corner,&[0,1,2])-0.125).abs()<1e-5);
        assert!((covered(&fov,&corner,&[0,2,1])-0.125).abs()<1e-5);
        assert_eq!(covered(&fov,&[],&[]),0.0);
        let clip=in_clip(&fov,&corner,&[0,1,2,0,1,9]);
        assert_eq!(clip.len(),3,"an index past the end takes its triangle out");
        assert!(clip.iter().zip(corner).all(|(a,b)|(a[0]-b[0]).abs()<1e-5&&(a[1]-b[1]).abs()<1e-5),"{clip:?}");
    }
}
