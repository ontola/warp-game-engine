//! Support for spectators and stage furniture on the same triangles as the tyres.
//! The browser moves trunks and rocks into flat arrays while building colliders.
use glam::Vec2;
use sideways::{
    builder::{Chunk, N, Spot, terrain_triangle_height},
    stage::CHUNK,
};
use std::collections::HashMap;

type Cell = (i32, i32);

pub(crate) struct Ground<'a> {
    chunks: HashMap<Cell, &'a Chunk>,
    obstacles: HashMap<Cell, Vec<(Vec2, f32)>>,
}

fn cell(p: Vec2, size: f32) -> Cell {
    ((p.x / size).floor() as i32, (p.y / size).floor() as i32)
}

impl<'a> Ground<'a> {
    pub(crate) fn new(chunks: &'a [Chunk], trees: &[Spot], rocks: &[Spot]) -> Self {
        let mut obstacles: HashMap<Cell, Vec<(Vec2, f32)>> = HashMap::new();
        let mut add = |spots: &[Spot], radius: f32| {
            for spot in spots {
                let p = Vec2::new(spot.pos.0, spot.pos.2);
                obstacles
                    .entry(cell(p, 8.))
                    .or_default()
                    .push((p, radius * spot.scale + 0.65));
            }
        };
        add(trees, 0.65);
        add(rocks, 1.7);
        for chunk in chunks {
            add(&chunk.trees, 0.65);
            add(&chunk.rocks, 1.7);
            add(&chunk.stumps, 0.7);
        }
        Self {
            chunks: chunks.iter().map(|c| (c.cell, c)).collect(),
            obstacles,
        }
    }

    pub(crate) fn clear(&self, p: Vec2) -> bool {
        let (x, z) = cell(p, 8.);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if self
                    .obstacles
                    .get(&(x + dx, z + dz))
                    .is_some_and(|items| items.iter().any(|(q, r)| p.distance_squared(*q) < r * r))
                {
                    return false;
                }
            }
        }
        true
    }

    pub(crate) fn height(&self, p: Vec2) -> Option<f32> {
        let (x, z) = cell(p, CHUNK as f32);
        let chunk = self.chunks.get(&(x, z))?;
        let n = N as i32 - 1;
        Some(terrain_triangle_height(p.x, p.y, &mut |i, j| {
            chunk.heights[(j - z * n) as usize * N + (i - x * n) as usize]
        }))
    }
}
