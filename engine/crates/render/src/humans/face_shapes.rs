//! MakeHuman's sculpted face targets, by name: how a head's bind-pose vertices
//! move at each end of a shape. Cooked by `engine/tools/cook-face-shapes.py`.
use glam::Vec3;

struct Shape {
    name: &'static str,
    /// At -1 and at 1: the source vertices that move, and how far.
    ends: [Vec<(u16, Vec3)>; 2],
}

fn shapes() -> &'static [Shape] {
    static SHAPES: std::sync::OnceLock<Vec<Shape>> = std::sync::OnceLock::new();
    SHAPES.get_or_init(|| {
        let mut rest: &'static [u8] = include_bytes!("../../../../assets/humans/face-shapes.bin");
        let mut take = |n: usize| {
            let (head, tail) = rest.split_at(n);
            rest = tail;
            head
        };
        assert_eq!(take(4), b"WF01");
        let count = u32::from_le_bytes(take(4).try_into().unwrap());
        let shapes = (0..count).map(|_| {
            let length = take(1)[0] as usize;
            let name = std::str::from_utf8(take(length)).unwrap();
            let ends = [0, 1].map(|_| {
                let reach = f32::from_le_bytes(take(4).try_into().unwrap()) / 127.;
                let moved = u16::from_le_bytes(take(2).try_into().unwrap()) as usize;
                take(moved * 5).chunks_exact(5).map(|e| {
                    let d = Vec3::new(e[2] as i8 as f32, e[3] as i8 as f32, e[4] as i8 as f32);
                    (u16::from_le_bytes([e[0], e[1]]), d * reach)
                }).collect()
            });
            Shape { name, ends }
        }).collect();
        assert!(rest.is_empty());
        shapes
    })
}

/// The names of all shapes. Those that begin with `uneven_` set one side of
/// the face against the other.
pub fn names() -> impl Iterator<Item = &'static str> {
    shapes().iter().map(|s| s.name)
}

/// A face's own shape, as displacements of the source body's vertices.
#[derive(Clone)]
pub struct FaceShape(std::collections::HashMap<u16, Vec3>);

impl FaceShape {
    /// The shapes added up, each from -1 to 1 as `amount` gives it. A shape
    /// with one sculpted end moves the other way for the other.
    pub fn new(amount: impl Fn(&'static str) -> f32) -> Self {
        let mut out = std::collections::HashMap::new();
        for shape in shapes() {
            let a = amount(shape.name);
            let end = usize::from(a > 0.);
            let (moved, a) = if shape.ends[end].is_empty() { (&shape.ends[1 - end], a) } else { (&shape.ends[end], a.abs()) };
            // (With one end sculpted, that is the end at 1.)
            if a != 0. {
                for &(i, d) in moved {
                    *out.entry(i).or_insert(Vec3::ZERO) += d * a;
                }
            }
        }
        Self(out)
    }

    pub(super) fn of(&self, vertex: usize) -> Vec3 {
        self.0.get(&(vertex as u16)).copied().unwrap_or(Vec3::ZERO)
    }
}
