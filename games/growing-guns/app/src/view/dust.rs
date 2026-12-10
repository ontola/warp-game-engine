//! Where blast dust may lie in the arena: on top of blocks, not over lava,
//! not through walls. The dust itself is the engine's (`render::blast`).
use glam::Vec3;
use growing_guns::{World,shape};
pub(super) struct Arena<'a>(pub &'a World);
impl render::blast::Site for Arena<'_> {
    fn ground(&self,at:Vec3,reach:f32)->Option<f32> {
        let (d,n,_)=shape::raycast(&self.0.arena.grid,at,Vec3::NEG_Y,reach)?;
        let y=at.y-d;
        (n.y>0.7 && y>self.0.arena.lava_surface()+0.15).then_some(y)
    }
    fn blocked(&self,from:Vec3,travel:Vec3)->bool {
        shape::raycast(&self.0.arena.grid,from,travel.normalize_or_zero(),travel.length()).is_some()
    }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn dust_spawns_on_ground_but_not_in_air() {
        let world=World::new(3,&[false]);
        let mut fx=render::fx::Effects::default();
        render::blast::ground_dust(&mut fx,0.0,Vec3::new(0.0,1.0,0.0),7.0,&Arena(&world));
        assert!(fx.len()>0,"ground explosion must raise dust");
        let count=fx.len();
        render::blast::ground_dust(&mut fx,0.0,Vec3::new(0.0,100.0,0.0),7.0,&Arena(&world));
        assert_eq!(fx.len(),count);
    }
}
