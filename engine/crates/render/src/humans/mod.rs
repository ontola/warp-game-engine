//! Seeded crowd rendering probe. One immutable instance table serves every view.
//! The GPU buckets visible people by projected height and writes indirect draws.
mod wardrobe;
pub use wardrobe::{Fabric, Fit, Garment, Top};
mod dna;
pub use dna::Dna;
mod anatomy;
pub use anatomy::Anatomy;
pub mod face_shapes;
mod geometry;
mod standing;
pub use standing::StandingPose;
mod player_strands;

const FIBRE_VERTICES: u32 = 22; // Keep in sync with strands.wgsl.
pub use player_strands::Groom;
pub(crate) use player_strands::PlayerStrands;
pub use geometry::{BodyVertex, hand_frame};

pub const APPEARANCE_ATLAS: &[u8] = include_bytes!("../../../../assets/humans/appearance.png");

use crate::{Camera, Gpu};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Far {
    Cells,
    Mesh,
    Impostor,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    pos_yaw: [f32; 4],
    size_phase: [f32; 4],
    color: [f32; 4],
    identity: [f32; 4],
}

/// A standing pose frozen at contact and moved by eleven world-space
/// segment deltas. Order: pelvis, torso, head, upper/lower arm (+X then -X),
/// thigh/shin (+X then -X). The default restores normal seat animation.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct PhysicalPose {
    center_active: [f32; 4],
    origin_time: [f32; 4],
    mood: [f32; 4],
    padding: [f32; 4],
    deltas: [[f32; 16]; 11],
}

impl PhysicalPose {
    pub fn new(center: Vec3, origin: Vec3, time: f32, excitement: f32, deltas: [Mat4; 11]) -> Self {
        Self {
            center_active: center.extend(1.).into(),
            origin_time: origin.extend(time).into(),
            mood: [excitement, 0., 0., 0.],
            padding: [0.; 4],
            deltas: deltas.map(|m| m.to_cols_array()),
        }
    }
}

fn sample(seed: u64, channel: u64) -> f32 {
    let mut v = seed.wrapping_add(channel.wrapping_mul(0x9e3779b97f4a7c15));
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((v ^ (v >> 31)) >> 40) as f32 / 16777216.
}

// Six independent uniform draws have unit variance after this scaling. Disjoint
// channels make the body reproducible without perturbing appearance or animation.
fn body_deviate(seed: u64, first: u64) -> f32 {
    ((first..first + 6).map(|i| sample(seed, i)).sum::<f32>() - 3.) * std::f32::consts::SQRT_2
}

/// Adult stature sampled about the midpoint of an authored range (ends at 3σ).
pub fn seeded_height(seed: u64, [low, high]: [f32; 2]) -> f32 {
    low + (high - low) * (0.5 + body_deviate(seed, 32).clamp(-3., 3.) / 6.)
}

// Regional breadth offsets in the low twelve bits of each animation channel.
// The high twelve keep the original uniform phase and tempo. The GPU instance
// remains 64 bytes, and the fitted mesh reads the same quantized proportions.
fn shape_phase(phase: f32, bits: u32) -> f32 {
    (((phase * 4096.) as u32) * 4096 + (bits & 4095)) as f32 / 16777216.
}

// A float carries an exact 24-bit RGB value. The instance stays 64 bytes.
fn pack_color(rgb: [f32; 3]) -> f32 {
    let [r,g,b] = rgb.map(|c| (c.clamp(0.,1.)*255.).round() as u32);
    (r | (g<<8) | (b<<16)) as f32
}
fn unpack_color(word: f32) -> [f32; 3] {
    [0,8,16].map(|shift| ((word as u32 >> shift) & 255) as f32 / 255.)
}

// Stored above the nine wardrobe bits: 12-bit sRGB groom and a 3-bit natural
// brow shade. The final 24-bit integer is exactly representable as f32.
#[derive(Clone, Copy)]
struct HairPalette(u32);

impl HairPalette {
    fn select(entropy: u32, skin: Vec3) -> Self {
        let light = ((skin.dot(Vec3::new(0.299, 0.587, 0.114)) - 0.20) / 0.58).clamp(0., 1.);
        let roll = (entropy & 4095) as f32 / 4096.;
        // Art-directed cumulative odds, interpolated across the effective skin tone.
        // Near-black, espresso, chestnut, light brown, honey and pale blond.
        let thresholds = [(0.52, 0.14), (0.87, 0.42), (0.96, 0.66), (0.988, 0.80), (0.997, 0.94)];
        let shade = thresholds.iter().filter(|&&(dark, fair)| roll >= dark + light * (fair-dark)).count();
        let natural = [0x211, 0x321, 0x543, 0x754, 0xa86, 0xcb9];
        let dyed = [0x586, 0x867, 0x659, 0xa65];
        let groom = if (entropy >> 12) & 255 < 6 {
            dyed[((entropy >> 20) & 3) as usize]
        } else { natural[shade] };
        Self(groom | ((shade as u32) << 12))
    }

    fn groom(self) -> Vec3 {
        Vec3::from_array([8, 4, 0].map(|shift| ((self.0 >> shift) & 15u32) as f32 / 15.))
    }

    fn brows(self, skin: Vec3) -> Vec3 {
        let light = (self.0 >> 12) as f32 / 5.;
        Vec3::new(0.09, 0.065, 0.05).lerp(Vec3::new(0.47, 0.36, 0.26), light).lerp(skin, 0.20)
    }
}

#[derive(Default)]
pub struct Constraints {
    pub height_m: Option<f32>,
    pub shirt: Option<[f32; 3]>,
}
/// Optional silhouette override. The two low bits of identity.z leave
/// the face blend and the 64-byte instance layout intact.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum HairStyle {
    Afro = 1,
    #[serde(alias = "dreads")]
    Locs = 2,
    Straight = 3,
}

impl Instance {
    pub fn with_hair(mut self, style: HairStyle) -> Self {
        self.identity[2] = self.hair_mix() + style as u32 as f32 / 16777216.;
        self
    }

    fn hair_mix(&self) -> f32 { (self.identity[2] * 4194304.).floor() / 4194304. }
    pub fn hair_style(&self) -> u32 {
        match (self.identity[2] * 16777216.) as u32 & 3 {
            0 => (self.hair_mix() * 3.) as u32,
            code => 3 + code, // 3 is reserved for fitted strand buffers
        }
    }

    fn hair_mesh(&self) -> u32 {
        match self.hair_style() {
            4 => 2,
            5 | 6 => 0,
            style => style,
        }
    }
    pub fn face_tile(&self) -> usize { (self.face_mix() * 3.) as usize }
    pub fn shirt_color(&self) -> [f32; 3] { unpack_color(self.color[0]) }
    /// The same person in another shirt (sRGB).
    /// Somewhere else, the same person.
    pub(crate) fn move_to(&mut self, at: Vec3, yaw: f32) { self.pos_yaw = at.extend(yaw).into(); }
    pub fn with_shirt(mut self, rgb: [f32; 3]) -> Self { self.color[0] = pack_color(rgb); self }
    pub fn trouser_color(&self) -> [f32; 3] { unpack_color(self.color[1]) }
    pub fn outfit(&self) -> usize { (self.color[3] as usize).saturating_sub(1) & 3 }
    pub fn chest_print(&self) -> usize { ((self.color[3] as usize & 511).saturating_sub(1)) >> 2 }
    /// Stable timing channel for the fitted player's lids and gaze.
    pub fn face_phase(&self) -> f32 { self.identity[0] }

    pub fn hair_color(&self) -> Vec3 {
        HairPalette((self.color[3] as u32) >> 9).groom()
    }
    fn hair_palette(&self, skin: Vec3) -> HairPalette {
        // Low bits supply independent draws without tying blondness to a face tile.
        HairPalette::select((self.identity[0] * 16777216.) as u32, skin)
    }
    /// Groom and brow tints in sRGB, including a profile's explicit skin colour.
    pub fn hair_and_brows(&self, skin: Vec3) -> (Vec3, Vec3) {
        let palette = self.hair_palette(skin);
        (palette.groom(), palette.brows(skin))
    }
    pub fn skin_color(&self) -> Vec3 {
        // Albedo, not how skin looks in a photograph: the fairest sends back
        // about 40% of the light, and more than that turns to chalk in the sun.
        let cheeks = [Vec3::new(0.855, 0.659, 0.541), Vec3::new(0.835, 0.665, 0.565), Vec3::new(0.353, 0.224, 0.149)];
        let pigment = Vec3::new(0.28, 0.125, 0.076).lerp(Vec3::new(0.85, 0.55, 0.409), self.pigment());
        cheeks[self.face_tile()].lerp(pigment, 0.46)
    }
    /// Metre scale of the normalized human mesh in its local axes.
    pub fn body_scale(&self) -> Vec3 {
        Vec3::new(self.size_phase[0], self.size_phase[1], self.size_phase[0])
    }
    pub fn person(seed: u64, position: Vec3, yaw: f32, rules: &Constraints) -> Self {
        let heights = rules.height_m.map_or([1.53, 2.00], |h| [h, h]);
        Self::from_dna(seed, position, yaw, Dna::seeded(seed, heights), rules.shirt)
    }

    // Pigment retains ten bits. The remaining fourteen carry age and
    // muscularity, independent of the animation, hair and face tile.
    fn traits(&self) -> u32 { (self.identity[1] * 16777216.) as u32 & 16383 }
    pub fn age_years(&self) -> f32 { 18. + (self.traits() & 127) as f32 }
    pub fn muscle(&self) -> f32 { (self.traits() >> 7) as f32 / 127. }
    fn pigment(&self) -> f32 { (self.identity[1] * 1024.).floor() / 1024. }

    // The top 12 bits still blend the reference heads. Mask the lower
    // bits before tile selection so a slider never changes the skin texture.
    fn face_mix(&self) -> f32 { (self.identity[3] * 4096.).floor() / 4096. }
    /// How androgenic the face and build are, 0 to 1 (`Dna::androgen`).
    pub fn androgen(&self) -> f32 {
        0.5 + 0.5 * self.facial_traits().0
    }

    fn facial_traits(&self) -> (f32, f32) {
        let bits = (self.identity[3] * 16777216.) as u32;
        let unpack = |v: u32| (v & 63) as f32 / 31.5 - 1.;
        (unpack(bits), unpack(bits >> 6))
    }

    pub fn from_dna(seed: u64, position: Vec3, yaw: f32, dna: Dna, shirt: Option<[f32; 3]>) -> Self {
        let height = dna.height_m;
        let (breadth, regions) = dna.proportions();
        let mut packed = 0;
        for (i, offset) in regions.into_iter().enumerate() {
            let byte = (128. + offset.clamp(-0.15, 0.15) * (127. / 0.15)).round() as u32;
            packed |= byte << (i * 8);
        }
        let palette = [
            [0.65, 0.21, 0.16],
            [0.20, 0.36, 0.56],
            [0.19, 0.40, 0.32],
            [0.75, 0.63, 0.36],
            [0.49, 0.35, 0.48],
            [0.73, 0.72, 0.68],
            [0.21, 0.23, 0.26],
            [0.46, 0.52, 0.60],
        ];
        let shirt = shirt
            .unwrap_or(palette[(sample(seed, 2) * 8.) as usize]);
        let trousers = [[0.20,0.29,0.39],[0.42,0.55,0.64],[0.23,0.24,0.25],[0.53,0.49,0.36],
            [0.34,0.40,0.28],[0.38,0.27,0.21],[0.29,0.34,0.39],[0.64,0.61,0.53]];
        let shoes = [[0.17,0.17,0.19],[0.72,0.71,0.66],[0.41,0.29,0.20],[0.27,0.34,0.42],
            [0.47,0.22,0.19],[0.35,0.37,0.32]];
        let garment = Garment::seeded(seed);
        let print = if sample(seed, 13) < 0.58 {
            0
        } else if sample(seed, 15) < 0.5 {
            1 + (sample(seed, 14) * 100.) as u32
        } else {
            101 + (sample(seed, 14) * 6.) as u32
        };
        let shoe = pack_color(shoes[(sample(seed,12)*6.) as usize]) as u32;
        let mut person = Self {
            pos_yaw: position.extend(yaw).into(),
            size_phase: [
                height * breadth,
                height,
                shape_phase(sample(seed, 4), packed),
                shape_phase(sample(seed, 5), packed >> 12),
            ],
            color: [pack_color(shirt), pack_color(trousers[(sample(seed,11)*8.) as usize]),
                wardrobe::pack(shoe, garment.fit, garment.fabric), (1+garment.top as u32+4*print) as f32],
            identity: std::array::from_fn(|i| sample(seed, 6 + i as u64)),
        };
        let age = (dna.age_years.clamp(18., 100.) - 18.).round() as u32;
        let muscle = (dna.muscle.clamp(0., 1.) * 127.).round() as u32;
        person.identity[1] = person.pigment() + ((muscle << 7) | age) as f32 / 16777216.;
        let pack = |v: f32| (v.clamp(0., 1.) * 63.).round() as u32;
        let features = pack(dna.androgen) | (pack(dna.angularity) << 6);
        person.identity[3] = person.face_mix() + features as f32 / 16777216.;
        person.identity[2] = person.hair_mix();
        let palette = person.hair_palette(person.skin_color());
        person.color[3] = ((person.color[3] as u32) | (palette.0 << 9)) as f32;
        // Keep all three cuts available for every complexion.
        let roll = sample(seed, 77);
        let (afro, locs) = if person.face_tile() == 2 { (0.21, 0.35) } else { (0.025, 0.055) };
        match roll {
            r if r < afro => person.with_hair(HairStyle::Afro),
            r if r < locs => person.with_hair(HairStyle::Locs),
            r if r > 0.90 => person.with_hair(HairStyle::Straight),
            _ => person,
        }
    }
    /// Cycle the three authored tops and three groom meshes across shared
    /// street bodies. Keep the sampled face, stature, print and build.
    pub fn street_body(mut self, index: usize) -> Self {
        let bits = self.color[3] as u32;
        self.color[3] = (bits - self.outfit() as u32 + (index % 3) as u32) as f32;
        self.identity[2] = ((index / 3 % 3) as f32 + (self.hair_mix() * 3.).fract()) / 3.;
        self.identity[2] = self.hair_mix();
        self
    }

    /// Dye the same geometry, preserving the authored garment and hair cut.
    pub fn street_palette(mut self, dyes: &Self, shirt_dye: Option<usize>) -> Self {
        // Common cotton, denim and jacket dyes. Ordered to separate nearby
        // residents in both lightness and hue when assigning a city roster.
        const SHIRTS: [[u8; 3]; 24] = [
            [43,65,92], [181,139,61], [131,54,65], [220,218,203],
            [48,104,91], [160,100,73], [91,109,144], [113,81,118],
            [181,172,143], [51,59,67], [124,146,122], [168,81,61],
            [74,112,147], [188,142,152], [96,94,55], [210,185,124],
            [73,68,92], [126,147,155], [138,70,43], [73,85,74],
            [160,155,171], [63,105,113], [182,186,178], [91,55,65],
        ];
        self.color[..2].copy_from_slice(&dyes.color[..2]);
        self.dye_shoes(dyes.color[2].to_bits());
        if let Some(k) = shirt_dye {
            self.color[0] = pack_color(SHIRTS[k % SHIRTS.len()].map(|c| c as f32 / 255.));
        }
        self.identity[0] = dyes.identity[0];
        self.identity[1] = dyes.pigment() + self.traits() as f32 / 16777216.;
        let hair = dyes.hair_palette(self.skin_color());
        self.color[3] = ((self.color[3] as u32 & 511) | (hair.0 << 9)) as f32;
        self
    }

    pub fn spectator(seed: u64, seat_index: usize, seat: &crate::crowd::Seat) -> Self {
        Self::person(
            seed.wrapping_mul(0x9e3779b97f4a7c15) ^ seat_index as u64,
            seat.pos,
            seat.yaw,
            &Constraints {
                height_m: Some(seat.scale),
                shirt: None,
            },
        )
    }

    pub fn stand(pos: Vec3, yaw: f32, size: Vec3, color: [f32; 3]) -> Self {
        Self {
            pos_yaw: pos.extend(yaw).into(),
            size_phase: size.extend(0.).into(),
            color: [pack_color(color), 0., 0., 0.],
            identity: [0.; 4],
        }
    }
}
struct Geometry {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    count: u32,
}
impl Geometry {
    fn upload(gpu: &Gpu, m: geometry::Mesh) -> Self {
        let buf = |data, usage| {
            gpu.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("human geometry"),
                    contents: data,
                    usage,
                })
        };
        let vertices:Vec<_> = m.vertices.iter().map(geometry::Vertex::packed).collect();
        let indices:Vec<_> = m.indices.iter().map(|&i| u16::try_from(i).expect("crowd mesh exceeds 16-bit indices")).collect();
        Self {
            vertex: buf(
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            index: buf(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
            count: m.indices.len() as u32,
        }
    }
    fn bytes(&self) -> u64 {
        self.vertex.size() + self.index.size()
    }
}

// Allocate the shared appearance atlas on first close demand.
fn appearance(
    gpu: &Gpu,
    pipelines: [&wgpu::RenderPipeline; 2],
    image: &image::RgbaImage,
) -> [wgpu::BindGroup; 2] {
    let extent = wgpu::Extent3d {
        width: image.width(),
        height: image.height(),
        depth_or_array_layers: 1,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("human appearance"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        texture.as_image_copy(),
        image.as_raw(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(extent.width * 4),
            rows_per_image: None,
        },
        extent,
    );
    let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    pipelines.map(|render| gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("human appearance"),
        layout: &render.get_bind_group_layout(1),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &texture.create_view(&Default::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    }))
}

const VISIBLE_SEAT_BYTES: u64 = 48;
const DEFAULT_DETAIL_PX: f32 = 170.;
// The detail threshold follows the shadow matrix in Camera. WGSL rounds
// the uniform size up to a whole vec4.
const DETAIL_WORD: usize = 56;
const CAMERA_WORDS: usize = DETAIL_WORD + 4;
const CAMERA_BYTES: u64 = CAMERA_WORDS as u64 * 4;
/// The bin that each of `meshes` draws, smallest on screen first. Bin 3 lists
/// heads for the hair strips; 4 is the full body, 5, 6 and 2 its reductions (2
/// and 1 are drawn with simple figures until it is loaded, 1 always).
const BINS: [usize; 6] = [0, 1, 2, 5, 6, 4];
/// One list of visible seats for each bin.
const VISIBLE_LISTS: u64 = 7;
// Six indexed body draws and two hair strips. The extra strip command
// uses first_vertex to select the high-detail end of the shared head list.
const CLOSE_HAIR_WORD: usize = 35;
const DRAW_WORDS: usize = CLOSE_HAIR_WORD + 4;
const DRAW_BYTES: u64 = DRAW_WORDS as u64 * 4;
/// The review timer follows the draw commands in the readback, 8-byte aligned.
const TIMER_BYTE: u64 = DRAW_BYTES.next_multiple_of(8);
fn hair_commands(words: &mut [u32], enabled: bool) {
    if enabled {
        words[15] = 1536 * FIBRE_VERTICES;
        words[CLOSE_HAIR_WORD] = 6144 * FIBRE_VERTICES;
        words[CLOSE_HAIR_WORD + 2] = words[CLOSE_HAIR_WORD];
    }
}
const HUMAN_SHADER: &str = concat!(
    include_str!("../shaders/crowd_jump.wgsl"), "\n", include_str!("../shaders/crowd_walk.wgsl"), "\n", include_str!("../shaders/crowd_displacement.wgsl"), "\n",
    include_str!("../shaders/surface_fog.wgsl"), "\n",
    include_str!("../shaders/incident_lights.wgsl"), "\n",
    include_str!("strands.wgsl"), "\n",
    include_str!("humans.wgsl"),
);

/// Rows of neighbouring seats keep first-detail demand cheap to check.
fn seat_rows(actors: &[Instance]) -> Vec<(Vec3, Vec3)> {
    actors.chunks(32).map(|row| row.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), a| { let p = Vec3::from_slice(&a.pos_yaw); (lo.min(p), hi.max(p + Vec3::Y * a.size_phase[1])) },
    )).collect()
}

fn checked_count(gpu: &Gpu, actors: &[Instance]) -> Result<u32, String> {
    let count = u32::try_from(actors.len()).map_err(|_| "too many instances")?;
    // SeatLight uses the high byte of its index for facial response.
    if count == 0 || count > 1 << 24
        || u64::from(count) * VISIBLE_LISTS * VISIBLE_SEAT_BYTES > u64::from(gpu.limits.max_storage_buffer_binding_size)
    {
        return Err("invalid human instance count".into());
    }
    Ok(count)
}

// Keep the same WebGPU binding budget. For crowds that opt in, append one
// header and eleven matrices per seat to the existing 64-byte actor table.
fn actor_table(gpu: &Gpu, actors: &[Instance], physical: bool) -> Result<wgpu::Buffer, String> {
    let data = bytemuck::cast_slice(actors);
    if !physical {
        return Ok(gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("crowd identities"), contents: data, usage: wgpu::BufferUsages::STORAGE,
        }));
    }
    let size = (data.len() + actors.len() * std::mem::size_of::<PhysicalPose>()) as u64;
    if size > u64::from(gpu.limits.max_storage_buffer_binding_size) {
        return Err("physical crowd exceeds storage buffer size".into());
    }
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("crowd identities and physical poses"), size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, data);
    Ok(buffer)
}

pub struct ReviewRenderer {
    compute: wgpu::ComputePipeline,
    render: wgpu::RenderPipeline,
    selection: wgpu::BindGroup,
    light_groups: crate::frame::resource_cache::BindGroups<8>,
    fog_groups: crate::frame::resource_cache::BindGroups<8>,
    fog_layout: Option<wgpu::BindGroupLayout>,
    light_layout: Option<wgpu::BindGroupLayout>,
    drawing: wgpu::BindGroup,
    /// Shadows on the ground, once somebody walks ([`Self::walkers`]).
    ground: Option<Ground>,
    /// Nits of bare skin in a thermal view, 0 by day ([`Self::draw_match`]).
    pub(crate) warm: f32,
    appearance: [wgpu::BindGroup; 2],
    strands: wgpu::RenderPipeline,
    strand_group: wgpu::BindGroup,
    /// Hair guide surfaces, kept for [`Self::reseat`].
    guides: wgpu::Buffer,
    strand_fog_groups: crate::frame::resource_cache::BindGroups<8>,
    strand_fog_layout: Option<wgpu::BindGroupLayout>,
    camera: wgpu::Buffer,
    args: wgpu::Buffer,
    read: wgpu::Buffer,
    timer: Option<(wgpu::QuerySet, wgpu::Buffer)>,
    meshes: Vec<Geometry>,
    identities: wgpu::Buffer,
    visible: wgpu::Buffer,
    poses_active: bool,
    count: u32,
    far: Far,
    /// Overrides the sky lux the people take as ambient (`for_match`).
    pub(crate) ambient_lux: Option<f32>,
    first_pose: Option<u32>,
    seat_bounds: Vec<(Vec3, Vec3)>,
    pending: Option<std::sync::mpsc::Receiver<([geometry::Mesh; 4], image::RgbaImage)>>,
    pub appearance_bytes: u64,
    /// Hold a relaxed standing pose when comparing body proportions.
    pub neutral_pose: bool,
    /// Excitement and alarm for the animated review, both normalized.
    pub mood: [f32; 2],
    detail_px: f32,
    pub detail_ready: bool,
    pub resident_buffer_bytes: u64,
}
/// The pass that lays walkers' shadows on the ground (`ground_shadow` in
/// humans.wgsl).
struct Ground { pipeline: wgpu::RenderPipeline, sources: wgpu::BindGroup, fog_layout: wgpu::BindGroupLayout, fog_groups: crate::frame::resource_cache::BindGroups<8> }
pub struct ViewSample {
    pub counts: [u32; 3],
    pub gpu_ms: Option<f64>,
    /// Number of heads in the regular and close ribbon draws.
    pub hair_heads: [u32; 2],
}
impl ReviewRenderer {
    pub fn new(gpu: &Gpu, actors: &[Instance], far: Far) -> Result<Self, String> {
        Self::create(gpu, actors, far, None, false)
    }

    pub(crate) fn for_match(
        gpu: &Gpu,
        actors: &[Instance],
        poses: &wgpu::Buffer,
        first: u32,
        physical: bool,
    ) -> Result<Self, String> {
        Self::create(gpu, actors, Far::Impostor, Some((poses, first)), physical)
    }

    pub(crate) fn update_poses(&mut self, gpu: &Gpu, poses: &[(usize, PhysicalPose)]) -> Result<(), String> {
        if !self.identities.usage().contains(wgpu::BufferUsages::COPY_DST)
            || poses.iter().any(|(i, _)| *i >= self.count as usize) {
            return Err("no physical pose slot for spectator".into());
        }
        let start = u64::from(self.count) * std::mem::size_of::<Instance>() as u64;
        for &(i, ref pose) in poses {
            let offset = start + (i * std::mem::size_of::<PhysicalPose>()) as u64;
            gpu.queue.write_buffer(&self.identities, offset, bytemuck::bytes_of(pose));
        }
        self.poses_active = true;
        Ok(())
    }

    /// New seats for a match renderer that exists: only the identities,
    /// the visible-seat list and their bind groups are made anew. Shader,
    /// pipelines, meshes and the loaded detail stay, so a new round costs no
    /// shader compile or mesh build on the draw thread.
    pub(crate) fn reseat(&mut self, gpu: &Gpu, actors: &[Instance], poses: &wgpu::Buffer, first: u32, physical: bool) -> Result<(), String> {
        if self.first_pose != Some(first) { return Err("reseat only moves the seats of the same crowd".into()); }
        let count = checked_count(gpu, actors)?;
        use wgpu::BufferUsages as U;
        let old = self.resident_buffer_bytes;
        let ids = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("human review"), size: u64::from(count) * VISIBLE_LISTS * VISIBLE_SEAT_BYTES, usage: U::STORAGE, mapped_at_creation: false,
        });
        let identities = actor_table(gpu, actors, physical)?;
        fn entry(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> { wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() } }
        self.selection = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None, layout: &self.compute.get_bind_group_layout(0),
            entries: &[entry(0, &self.camera), entry(1, &identities), entry(2, &ids), entry(3, &self.args), entry(5, poses)],
        });
        self.drawing = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None, layout: &self.render.get_bind_group_layout(0),
            entries: &[entry(0, &self.camera), entry(1, &identities), entry(4, &ids), entry(5, poses)],
        });
        self.strand_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("crowd strand sources"), layout: &self.strands.get_bind_group_layout(0),
            entries: &[entry(0, &self.camera), entry(1, &identities), entry(4, &ids), entry(5, poses), entry(8, &self.guides)],
        });
        let before = u64::from(self.count) * VISIBLE_LISTS * VISIBLE_SEAT_BYTES + self.identities.size();
        self.resident_buffer_bytes = old - before + ids.size() + identities.size();
        self.visible = ids;
        self.identities = identities;
        if let Some(g) = self.ground.take() { self.ground = Some(Ground { sources: self.shadow_sources(gpu, &g.pipeline, poses), ..g }); }
        self.poses_active = false;
        self.count = count;
        self.seat_bounds = seat_rows(actors);
        Ok(())
    }

    fn create(
        gpu: &Gpu,
        actors: &[Instance],
        far: Far,
        game: Option<(&wgpu::Buffer, u32)>,
        physical: bool,
    ) -> Result<Self, String> {
        let seat_bounds = if game.is_some() { seat_rows(actors) } else { Vec::new() };
        let count = checked_count(gpu, actors)?;
        use wgpu::BufferUsages as U;
        let buffer = |size, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("human review"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let camera = buffer(CAMERA_BYTES, U::UNIFORM | U::COPY_DST);
        let actors = actor_table(gpu, actors, physical)?;
        let dummy = game.is_none().then(|| buffer(80, U::STORAGE));
        let poses = game.map(|(b, _)| b).or(dummy.as_ref()).unwrap();
        let ids = buffer(u64::from(count) * VISIBLE_LISTS * VISIBLE_SEAT_BYTES, U::STORAGE);
        let args = buffer(DRAW_BYTES, U::STORAGE | U::COPY_DST | U::COPY_SRC | U::INDIRECT);
        let read = buffer(TIMER_BYTE + 16, U::MAP_READ | U::COPY_DST);
        let timer = gpu
            .features
            .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
            .then(|| {
                (
                    gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                        label: None,
                        ty: wgpu::QueryType::Timestamp,
                        count: 2,
                    }),
                    buffer(16, U::QUERY_RESOLVE | U::COPY_SRC),
                )
            });
        let shader = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor {
                label: Some("warp humans"),
                source: wgpu::ShaderSource::Wgsl(HUMAN_SHADER.into()),
            });
        let compute = gpu
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &shader,
                entry_point: Some(if game.is_some() { "select_match" } else { "select_lod" }),
                compilation_options: Default::default(),
                cache: None,
            });
        let attrs = wgpu::vertex_attr_array![0=>Snorm16x4,1=>Snorm8x4,2=>Snorm16x4,3=>Uint8x4,4=>Unorm8x4,5=>Snorm8x4,6=>Snorm8x4,7=>Snorm8x4,8=>Snorm8x4];
        let pipeline = |entry, buffers: &[Option<wgpu::VertexBufferLayout>]| gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("warp humans"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: if entry == "crowd_strand" {
                        wgpu::PrimitiveTopology::TriangleStrip
                    } else {
                        wgpu::PrimitiveTopology::TriangleList
                    },
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(entry != "crowd_strand"),
                    depth_compare: Some(if game.is_some() {
                        wgpu::CompareFunction::Greater
                    } else {
                        wgpu::CompareFunction::Less
                    }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if game.is_some() { "fs_match" } else { "fs_review" }),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: if game.is_some() {
                            wgpu::TextureFormat::Rgba16Float
                        } else {
                            wgpu::TextureFormat::Rgba8Unorm
                        },
                        blend: (entry == "crowd_strand").then_some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });
        let render = pipeline("vs",&[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<geometry::PackedVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &attrs,
                    })]);
        let strands = pipeline("crowd_strand",&[]);
        fn entry(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            }
        }
        let selection = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &compute.get_bind_group_layout(0),
            entries: &[
                entry(0, &camera),
                entry(1, &actors),
                entry(2, &ids),
                entry(3, &args),
                entry(5, poses),
            ],
        });
        let drawing = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &render.get_bind_group_layout(0),
            entries: &[
                entry(0, &camera),
                entry(1, &actors),
                entry(4, &ids),
                entry(5, poses),
            ],
        });
        let guides = player_strands::guide_buffer(gpu);
        let strand_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("crowd strand sources"),
            layout: &strands.get_bind_group_layout(0),
            entries: &[entry(0,&camera),entry(1,&actors),entry(4,&ids),entry(5,poses),entry(8,&guides)],
        });
        let meshes: Vec<_> = [
            geometry::stand(),
            geometry::person(1, far),
            geometry::person(2, far),
            geometry::person(5, far),
            geometry::person(6, far),
            geometry::person(4, far),
        ]
        .into_iter()
        .map(|m| Geometry::upload(gpu, m))
        .collect();
        let resident_buffer_bytes = meshes.iter().map(Geometry::bytes).sum::<u64>()
            + guides.size()
            + actors.size()
            + ids.size()
            + args.size()
            + camera.size()
            + read.size()
            + timer.as_ref().map_or(0, |t| t.1.size());
        let appearance = appearance(
            gpu,
            [&render,&strands],
            &image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])),
        );
        Ok(Self {
            strand_fog_layout: game.map(|_| strands.get_bind_group_layout(2)),
            strand_fog_groups:Default::default(),
            strands, strand_group, appearance, guides,
            light_layout: game.map(|_| compute.get_bind_group_layout(1)),
            light_groups: Default::default(),
            fog_layout: game.map(|_| render.get_bind_group_layout(2)),
            fog_groups: Default::default(),
            compute,
            render,
            selection,
            drawing,
            camera,
            args,
            read,
            timer,
            meshes,
            identities: actors,
            visible: ids,
            ground: None,
            warm: 0.0,
            poses_active: false,
            count,
            far,
            ambient_lux: None,
            first_pose: game.map(|(_, first)| first),
            seat_bounds,
            pending: None,
            appearance_bytes: 4,
            neutral_pose: false,
            mood: [0.45, 0.],
            detail_px: DEFAULT_DETAIL_PX,
            detail_ready: false,
            resident_buffer_bytes,
        })
    }

    fn shadow_sources(&self, gpu: &Gpu, pipeline: &wgpu::RenderPipeline, poses: &wgpu::Buffer) -> wgpu::BindGroup {
        let entries = [(0, &self.camera), (1, &self.identities), (4, &self.visible), (5, poses)].map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() });
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("walkers' shadows"), layout: &pipeline.get_bind_group_layout(0), entries: &entries })
    }

    /// Somebody in this crowd walks: make what draws their shadows.
    pub(crate) fn walkers(&mut self, gpu: &Gpu, poses: &wgpu::Buffer) {
        if self.ground.is_some() { return; }
        let shader = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some("walkers' shadows"), source: wgpu::ShaderSource::Wgsl(HUMAN_SHADER.into()) });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("walkers' shadows"), layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("ground_shadow"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Greater), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_shadow"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None, cache: gpu.pipeline_cache(),
        });
        let sources = self.shadow_sources(gpu, &pipeline, poses);
        self.ground = Some(Ground { fog_layout: pipeline.get_bind_group_layout(2), pipeline, sources, fog_groups: Default::default() });
    }

    fn decode_detail() -> ([geometry::Mesh; 4], image::RgbaImage) {
        let mesh = geometry::Mesh::anatomical_levels();
        let image = image::load_from_memory(APPEARANCE_ATLAS)
            .expect("cooked human atlas")
            .into_rgba8();
        (mesh, image)
    }

    /// Load the anatomical mesh and atlas before the first view. Use during
    /// scene preparation for small crowds that start close to the camera.
    /// The cutoff is projected body height in render pixels, above the far
    /// impostor range. Hair keeps its own projected head-size thresholds.
    pub fn preload_detail(&mut self, gpu: &Gpu, above_px: u16) {
        self.detail_px = f32::from(above_px.max(32));
        if !self.detail_ready {
            let (mesh, image) = match self.pending.take() {
                Some(rx) => rx.recv().expect("human detail worker"),
                None => Self::decode_detail(),
            };
            self.install_detail(gpu, mesh, image);
        }
    }

    /// Decode the shared CPU page while intermediate detail is visible.
    pub fn prepare_detail(&mut self) {
        if self.detail_ready || self.pending.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        let prepare = move || {
            let _ = tx.send(Self::decode_detail());
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(prepare);
        #[cfg(target_arch = "wasm32")]
        prepare();
    }

    /// Keep the fallback until both geometry and surface data are ready.
    pub fn load_detail(&mut self, gpu: &Gpu) {
        if self.detail_ready {
            return;
        }
        self.prepare_detail();
        let Ok((mesh, image)) = self.pending.as_ref().unwrap().try_recv() else {
            return;
        };
        self.pending = None;
        self.install_detail(gpu, mesh, image);
    }

    fn install_detail(&mut self, gpu: &Gpu, [full, middle, near, far]: [geometry::Mesh; 4], image: image::RgbaImage) {
        for (slot, mesh) in [(2, far), (3, middle), (4, near), (5, full)] {
            let mesh = Geometry::upload(gpu, mesh);
            self.resident_buffer_bytes = self.resident_buffer_bytes - self.meshes[slot].bytes() + mesh.bytes();
            self.meshes[slot] = mesh;
        }
        self.appearance_bytes = image.as_raw().len() as u64;
        self.appearance = appearance(gpu, [&self.render,&self.strands], &image);
        self.detail_ready = true;
    }
    // Queue writes to one uniform would make every split-screen draw use the last camera.
    // Encoder copies keep the uniform and indirect counters ordered with each view.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_match(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        cam: &Camera,
        vp: Mat4,
        view: Mat4,
        focal: f32,
        light: &crate::Lighting,
        shadow_vp: &[[f32; 4]; 4],
        lights: &[(u32, wgpu::BindingResource)],
        atmosphere: &[(u32, wgpu::BindingResource)],
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        broadcast: Option<&std::ops::Range<u32>>,
    ) {
        if !self.detail_ready {
            let nearest = self
                .seat_bounds
                .iter()
                .map(|(lo, hi)| cam.pos.distance_squared(cam.pos.clamp(*lo, *hi)))
                .fold(f32::INFINITY, f32::min);
            if nearest < (2.2 * focal / 32. + 8.).powi(2) {
                self.prepare_detail();
            }
            if nearest < (2.2 * focal / self.detail_px + 8.).powi(2) {
                self.load_detail(gpu);
            }
        }
        let mut words = [0u32; CAMERA_WORDS + DRAW_WORDS];
        let u: &mut [f32] = bytemuck::cast_slice_mut(&mut words[..CAMERA_WORDS]);
        u[..16].copy_from_slice(&vp.to_cols_array());
        let axes = view.transpose();
        u[16..20].copy_from_slice(&axes.x_axis.to_array());
        u[20..24].copy_from_slice(&axes.y_axis.to_array());
        u[24..28].copy_from_slice(&[
            1.,
            self.first_pose.unwrap() as f32,
            self.ambient_lux.unwrap_or(light.sky_lux),
            light.sun_lux,
        ]);
        u[28..31].copy_from_slice(&light.sun_dir.to_array());
        u[31] = light.shadow_strength.clamp(0., 1.);
        let seats = broadcast.cloned().unwrap_or(0..self.count);
        if broadcast.is_some() {
            // The TV has its own short lens-to-subject distance and SDR exposure.
            u[24] = 2.;
            u[19] = crate::auto_exposure::exposure(light.ev100);
            u[23] = seats.end as f32;
            u[35] = seats.start as f32;
        }
        u[40..DETAIL_WORD].copy_from_slice(bytemuck::cast_slice(shadow_vp));
        u[DETAIL_WORD] = self.detail_px;
        u[DETAIL_WORD+1] = f32::from(self.poses_active);
        u[DETAIL_WORD+2] = f32::from(self.ground.is_some());
        u[DETAIL_WORD+3] = self.warm;
        u[32..35].copy_from_slice(&light.sun_color.to_array());
        u[36..40].copy_from_slice(&[light.time, focal, self.far as u32 as f32, self.count as f32]);
        for (mesh, bin) in self.meshes.iter().zip(BINS) {
            words[CAMERA_WORDS + 5 * bin] = mesh.count;
        }
        // List 0 is a strip of four corners for each shadow.
        if self.ground.is_some() { words[CAMERA_WORDS] = 4; }
        hair_commands(&mut words[CAMERA_WORDS..], self.detail_ready && broadcast.is_none());
        let upload = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("human camera and indirect reset"),
                contents: bytemuck::cast_slice(&words),
                usage: wgpu::BufferUsages::COPY_SRC,
            });
        enc.copy_buffer_to_buffer(&upload, 0, &self.camera, 0, CAMERA_BYTES);
        enc.copy_buffer_to_buffer(&upload, CAMERA_BYTES, &self.args, 0, DRAW_BYTES);
        let lamps = self.light_groups.get(gpu, self.light_layout.as_ref().unwrap(), "human scene lights", lights);
        let fog = self.fog_groups.get(gpu, self.fog_layout.as_ref().unwrap(), "human scene fog", atmosphere);
        let hair_fog=self.strand_fog_groups.get(gpu,self.strand_fog_layout.as_ref().unwrap(),"crowd strand atmosphere",atmosphere);
        let shadow_fog = self.ground.as_mut().map(|g| g.fog_groups.get(gpu, &g.fog_layout, "walkers' shadows fog", atmosphere));
        self.encode_passes(enc, color, depth, seats.len() as u32, Some((&lamps, &fog, &hair_fog)), shadow_fog.as_ref());
    }

    fn encode_passes(
        &self,
        enc: &mut wgpu::CommandEncoder,
        cv: &wgpu::TextureView,
        dv: &wgpu::TextureView,
        seat_count: u32,
        match_groups: Option<(&wgpu::BindGroup, &wgpu::BindGroup, &wgpu::BindGroup)>,
        shadow_fog: Option<&wgpu::BindGroup>,
    ) {
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Warp Humans detail selection"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.compute);
            pass.set_bind_group(0, &self.selection, &[]);
            if let Some((lights, _, _)) = match_groups {
                pass.set_bind_group(1, lights, &[]);
            }
            pass.dispatch_workgroups(seat_count.div_ceil(64), 1, 1);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Warp Humans"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: cv,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if self.first_pose.is_some() {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.66,
                                g: 0.77,
                                b: 0.86,
                                a: 1.,
                            })
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: dv,
                    depth_ops: Some(wgpu::Operations {
                        load: if self.first_pose.is_some() {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(1.)
                        },
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            // The people draw over the shadows, their own included.
            if let (Some(g), Some(fog)) = (&self.ground, shadow_fog) {
                pass.set_pipeline(&g.pipeline);
                pass.set_bind_group(0, &g.sources, &[]);
                pass.set_bind_group(2, fog, &[]);
                pass.draw_indirect(&self.args, 0);
            }
            pass.set_pipeline(&self.render);
            pass.set_bind_group(0, &self.drawing, &[]);
            pass.set_bind_group(1, &self.appearance[0], &[]);
            if let Some((_, fog, _)) = match_groups {
                pass.set_bind_group(2, fog, &[]);
            }
            // Largest on screen first: in a full stand the people in front
            // hide most of those behind them.
            for (mesh, bin) in self.meshes.iter().zip(BINS).rev() {
                if bin == 0 && self.ground.is_some() { continue; }
                pass.set_vertex_buffer(0, mesh.vertex.slice(..));
                pass.set_index_buffer(mesh.index.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed_indirect(&self.args, bin as u64 * 20);
            }
            if self.detail_ready {
                pass.set_pipeline(&self.strands);
                pass.set_bind_group(0,&self.strand_group,&[]);
                pass.set_bind_group(1,&self.appearance[1],&[]);
                if let Some((_,_,fog))=match_groups {pass.set_bind_group(2,fog,&[]);}
                pass.draw_indirect(&self.args, 15 * 4);
                pass.draw_indirect(&self.args, CLOSE_HAIR_WORD as u64 * 4);
            }
        }
    }
    pub fn draw(
        &self,
        gpu: &Gpu,
        cam: &Camera,
        time: f32,
        color: &wgpu::Texture,
        depth: &wgpu::Texture,
    ) -> Result<ViewSample, String> {
        let (w, h) = (color.width(), color.height());
        let look = (cam.target - cam.pos).normalize();
        let right = look.cross(Vec3::Y).normalize();
        let up = right.cross(look);
        let vp = Mat4::perspective_rh(cam.fov_y, w as f32 / h as f32, cam.near, 2000.)
            * Mat4::look_at_rh(cam.pos, cam.target, Vec3::Y);
        let mut u = [0f32; CAMERA_WORDS];
        u[..16].copy_from_slice(&vp.to_cols_array());
        u[16..19].copy_from_slice(&right.to_array());
        u[20..23].copy_from_slice(&up.to_array());
        u[25] = f32::from(self.neutral_pose);
        u[26..28].copy_from_slice(&self.mood.map(|v| v.clamp(0., 1.)));
        u[DETAIL_WORD] = self.detail_px;
        u[36..40].copy_from_slice(&[
            time,
            h as f32 / (2. * (cam.fov_y * 0.5).tan()),
            self.far as u32 as f32,
            self.count as f32,
        ]);
        gpu.queue
            .write_buffer(&self.camera, 0, bytemuck::cast_slice(&u));
        let mut commands = [0u32; DRAW_WORDS];
        for (mesh, bin) in self.meshes.iter().zip(BINS) {
            commands[bin * 5] = mesh.count;
        }
        hair_commands(&mut commands, self.detail_ready);
        gpu.queue
            .write_buffer(&self.args, 0, bytemuck::cast_slice(&commands));
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        if let Some((q, _)) = &self.timer {
            enc.write_timestamp(q, 0);
        }
        self.encode_passes(
            &mut enc,
            &color.create_view(&Default::default()),
            &depth.create_view(&Default::default()),
            self.count,
            None,
            None,
        );
        if let Some((q, b)) = &self.timer {
            enc.write_timestamp(q, 1);
            enc.resolve_query_set(q, 0..2, b, 0);
            enc.copy_buffer_to_buffer(b, 0, &self.read, TIMER_BYTE, 16);
        }
        enc.copy_buffer_to_buffer(&self.args, 0, &self.read, 0, DRAW_BYTES);
        gpu.submit([enc.finish()]);
        self.read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        gpu.wait();
        let data = self
            .read
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let drawn = |bin: usize| {
            let i = bin * 20 + 4;
            u32::from_le_bytes(data[i..i + 4].try_into().unwrap())
        };
        let counts = [drawn(1), drawn(2), drawn(4) + drawn(5) + drawn(6)];
        let gpu_ms = self.timer.as_ref().map(|_| {
            let ts = |i| u64::from_le_bytes(data[i..i + 8].try_into().unwrap());
            ts(TIMER_BYTE as usize + 8).wrapping_sub(ts(TIMER_BYTE as usize)) as f64 * f64::from(gpu.queue.get_timestamp_period()) / 1e6
        });
        let hair_heads = [15, CLOSE_HAIR_WORD].map(|word| {
            let i = word * 4;
            if data[i..i+4] == [0; 4] { 0 } else { u32::from_le_bytes(data[i+4..i+8].try_into().unwrap()) }
        });
        drop(data);
        self.read.unmap();
        Ok(ViewSample { counts, gpu_ms, hair_heads })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_pose_matches_the_actor_table_stride_and_column_order() {
        let pose = PhysicalPose::new(Vec3::Y, Vec3::Z, 12., 0.6,
            std::array::from_fn(|i| Mat4::from_translation(Vec3::X * i as f32)));
        let rows: &[Instance] = bytemuck::cast_slice(std::slice::from_ref(&pose));
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[0].pos_yaw, [0., 1., 0., 1.]);
        assert_eq!(rows[0].size_phase, [0., 0., 1., 12.]);
        assert_eq!(rows[0].color[0], 0.6);
        assert_eq!(rows[11].identity, [10., 0., 0., 1.]);
        assert_eq!(PhysicalPose::default().center_active[3], 0.);
    }

    #[test]
    fn match_fragments_receive_scene_fog_on_every_detail_level() {
        let module = naga::front::wgsl::parse_str(HUMAN_SHADER)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(HUMAN_SHADER)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all(),
        ).validate(&module).unwrap();
        let vertices = module.constants.iter().find(|(_, c)| c.name.as_deref() == Some("FIBRE_VERTICES")).unwrap().1;
        assert!(matches!(module.global_expressions[vertices.init],
            naga::Expression::Literal(naga::Literal::U32(n)) if n == FIBRE_VERTICES));
        let seat = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("SeatLight")).unwrap().1;
        let naga::TypeInner::Struct { span, .. } = seat.inner else { panic!("expected visible spectator record"); };
        assert_eq!(u64::from(span), VISIBLE_SEAT_BYTES);
        let camera = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("Camera")).unwrap().1;
        let naga::TypeInner::Struct { members, span } = &camera.inner else { panic!("expected human camera"); };
        assert_eq!(u64::from(*span), CAMERA_BYTES);
        let detail = members.iter().find(|m| m.name.as_deref() == Some("detail_px")).unwrap();
        assert_eq!(detail.offset as usize, DETAIL_WORD * 4);
        let physical = members.iter().find(|m| m.name.as_deref() == Some("physical_poses")).unwrap();
        assert_eq!(physical.offset as usize, (DETAIL_WORD + 1) * 4);
        for (name, expected) in [("fs_match", true), ("fs_review", false)] {
            let i = module.entry_points.iter().position(|e| e.name == name).unwrap();
            let stage = info.get_entry_point(i);
            for (handle, var) in module.global_variables.iter() {
                if var.binding.as_ref().is_some_and(|b| b.group == 2) {
                    assert_eq!(!stage[handle].is_empty(), expected, "{name} {:?}", var.name);
                }
            }
        }
    }

    #[test]
    fn hairstyle_is_independent_of_face_and_build() {
        for seed in 0..256 {
            let base = Instance::person(seed, Vec3::ZERO, 0., &Constraints::default());
            for (cut, style, shell) in [(HairStyle::Afro, 4, 2), (HairStyle::Locs, 5, 0), (HairStyle::Straight, 6, 0)] {
                let person = base.with_hair(HairStyle::Straight).with_hair(cut);
                assert_eq!((person.hair_style(), person.hair_mesh()), (style, shell));
                assert_eq!(person.head_weights(), base.head_weights());
                assert_eq!(person.skin_color(), base.skin_color());
                assert_eq!(person.body_scale(), base.body_scale());
            }
        }
    }

    #[test]
    fn fair_hair_odds_and_dye_are_seeded_independently() {
        let mut blond = [0; 2];
        let mut dyed = 0;
        for seed in 0..8192 {
            let p = Instance::person(seed, Vec3::ZERO, 0., &Constraints::default());
            let packed = HairPalette((p.color[3] as u32) >> 9);
            assert_eq!(packed.0, p.hair_palette(p.skin_color()).0);
            assert_eq!(std::mem::size_of::<Instance>(), 64);
            assert!(p.outfit() < 3 && p.chest_print() <= 106);
            let pair = [Vec3::new(0.28, 0.15, 0.09), Vec3::new(0.95, 0.80, 0.70)]
                .map(|skin| p.hair_palette(skin));
            // The natural shade can only get lighter for a fixed roll.
            assert!(pair[0].0 >> 12 <= pair[1].0 >> 12);
            let is_dye = |h: HairPalette| matches!(h.0 & 0xfff, 0x586 | 0x867 | 0x659 | 0xa65);
            assert_eq!(is_dye(pair[0]), is_dye(pair[1]));
            if is_dye(pair[0]) {
                assert_eq!(pair[0].groom(), pair[1].groom());
                dyed += 1;
            } else {
                for (n, h) in blond.iter_mut().zip(pair) {
                    *n += usize::from(h.0 >> 12 >= 4);
                }
            }
        }
        assert!(blond[0] > 0 && blond[1] > blond[0] * 8);
        assert!((100..300).contains(&dyed));
        println!("8192 seeds: light hair {blond:?}; dyed {dyed}");
    }

    #[test]
    fn overrides_preserve_other_identity_channels() {
        let seed = 52;
        let raw = Instance::person(seed, Vec3::ZERO, 0.0, &Constraints::default());
        let same = Instance::person(seed, Vec3::ZERO, 0.0, &Constraints::default());
        assert_eq!(bytemuck::bytes_of(&raw), bytemuck::bytes_of(&same));
        let red = Instance::person(
            seed,
            Vec3::ZERO,
            0.0,
            &Constraints {
                height_m: Some(1.76),
                shirt: Some([0.8, 0.1, 0.2]),
            },
        );
        assert_eq!(raw.identity, red.identity);
        assert_eq!(raw.size_phase[2..], red.size_phase[2..]);
        assert_eq!(red.size_phase[1], 1.76);
        assert!((Vec3::from(red.shirt_color())-Vec3::new(0.8,0.1,0.2)).abs().max_element() <= 0.5/255.);
        assert_ne!(
            raw.identity,
            Instance::person(seed + 1, Vec3::ZERO, 0.0, &Constraints::default()).identity
        );
    }
}
