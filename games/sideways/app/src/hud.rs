//! Sideways native pause menu and feedback layered on the shared race HUD.
#[path = "race_hud.rs"]
mod race_hud;
pub use race_hud::build;
#[path = "driving_controls.rs"]
mod controls;
use app::Device;
use render::hud::{FontFace, HudDrawList, TextAlign, TextRun};

const WHITE: [u8; 4] = [248, 249, 246, 255];
const AMBER: [u8; 4] = [255, 203, 114, 255];
const MUTED: [u8; 4] = [206, 214, 221, 230];

/// One compact, translucent pause menu; leave the world and sky visible
/// during live lighting adjustments, including split-screen play. The game's
/// title above settings and the driving controls underneath; `lobby` adds Back to lobby (under a host).
pub fn live_pause_menu(size:[u32;2],selected:usize,time:&str,atmosphere:&str,status:&str,lobby:bool,shared_keyboard:bool)->HudDrawList {
    let mut draw=HudDrawList::new(size);let [w,h]=size.map(|v|v as f32);
    let rows:Vec<String>=crate::procedural_sky::menu_rows(lobby).into_iter().map(|row|{use crate::procedural_sky::MenuRow;match row {
        MenuRow::Resume=>"Resume".to_owned(),MenuRow::NewStage=>"New stage".to_owned(),MenuRow::Lobby=>"Back to lobby".to_owned(),
        MenuRow::Time=>format!("Time of day   < {time} >"),MenuRow::Atmosphere=>format!("Atmosphere   < {atmosphere} >")}}).collect();
    let menu_height=72.0+rows.len() as f32*49.0+60.0;let height=menu_height+controls::table_height();
    let s=(h/1080.0).clamp(0.55,2.0).min(w/600.0).min(h/(height+32.0));let x=32.0*s;let y=(h-height*s)*0.5;
    let width=560.0*s;let clip=[0.0,0.0,w,h];
    draw.rect([x,y,width,menu_height*s],[0.025,0.032,0.045,0.80],clip);
    let text=|draw:&mut HudDrawList,id:u64,value:String,top:f32,size:f32,color|draw.text.push(TextRun {
        id:u64::MAX-100-id,text:value,position:[x+20.0*s,y+top*s],bounds:clip,font_size:size*s,color,
        font:FontFace::Body,align:TextAlign::Left,width:390.0*s});
    text(&mut draw,0,"SIDEWAYS".into(),18.0,32.0,WHITE);
    let n=rows.len();
    for (i,row) in rows.into_iter().enumerate() {
        let top=72.0+i as f32*49.0;
        if i==selected {draw.rect([x+12.0*s,y+(top-5.0)*s,width-24.0*s,42.0*s],[0.16,0.21,0.27,0.9],clip);}
        text(&mut draw,1+i as u64,row,top,25.0,if i==selected {AMBER}else{WHITE});
    }
    text(&mut draw,7,status.into(),72.0+n as f32*49.0+12.0,19.0,MUTED);
    native_controls(&mut draw,x,y+menu_height*s,s,shared_keyboard);
    draw
}

fn native_controls(draw: &mut HudDrawList, x: f32, y: f32, scale: f32, split: bool) {
    let guides = if split {
        let mut left = controls::guide(Device::KeyHalf(0), Some(0));
        let mut right = controls::guide(Device::KeyHalf(1), Some(1));
        left.shift = "Z / X";
        right.shift = "[ / ]";
        [left, right]
    } else {
        let mut keys = controls::guide(Device::Keyboard, None);
        keys.camera = "C";
        keys.menu = "Esc";
        [keys, controls::guide(Device::Pad(0), None)]
    };
    controls::table(draw, x, y, scale, &guides);
}

/// Global developer feedback, independent of the number of split viewports.
pub fn screenshot_toast(draw: &mut HudDrawList, message: &str) {
    let [w,h]=draw.size.map(|v|v as f32);
    let scale=(h/1080.0).clamp(0.65,2.0);
    let width=(1050.0*scale).min((w-24.0).max(1.0));
    let x=(w-width)*0.5;
    let y=(h-76.0*scale).max(0.0);
    let clip=[0.0,0.0,w,h];
    draw.rect([x,y,width,52.0*scale],[0.025,0.032,0.045,0.96],clip);
    draw.text.push(TextRun{id:u64::MAX-1,text:message.to_owned(),position:[x+12.0*scale,y+10.0*scale],bounds:clip,
        font_size:24.0*scale,color:WHITE,font:FontFace::Body,align:TextAlign::Center,width:(width-24.0*scale).max(1.0)});
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_pause_controls_are_one_compact_panel_with_visible_world_behind() {
        for size in [[1280,720],[3840,2160],[768,432]] {
            let draw=live_pause_menu(size,1,"Sunset","Mist","Updating sky...",true,false);
            assert_eq!(draw.text.iter().filter(|t|t.text=="SIDEWAYS").count(),1);
            assert!(draw.text.iter().any(|t|t.text.contains("Time of day")));
            assert!(draw.text.iter().any(|t|t.text=="Back to lobby"));
            for label in ["Controls", "Gamepad", "Keyboard", "C", "Esc", "RT / LT"] {
                assert!(draw.text.iter().any(|t|t.text==label),"{label}");
            }
            let shared=live_pause_menu(size,1,"Sunset","Mist","",false,true);
            for label in ["P1 · Left keys","P2 · Right keys","R Shift","Up / Down","Z / X","[ / ]"] {
                assert!(shared.text.iter().any(|t|t.text==label),"{label}");
            }
            assert!(draw.text.iter().any(|t|t.text=="Updating sky..."));
            assert!(draw.vertices.iter().all(|v|v.position[0]<size[0] as f32*0.7&&v.color[3]<1.0),"menu must leave world visible");
            assert!(draw.text.iter().all(|t|t.position[0]>=0.0&&t.position[1]>=0.0&&t.position[1]+t.font_size<size[1] as f32));
        }
    }

}
