//! Diagnostic readback of the temporal reconstruction's inputs and output
//! (terrain_fly --temporal-capture, engine/tools/taa-reference). Armed per frame through
//! `Renderer::arm_temporal_capture`; the frame then copies the first view's
//! render-resolution HDR colour and, when a temporal mode runs, its motion
//! depth, vectors, bias and the reconstructed output into buffers that
//! `Renderer::take_temporal_capture` reads after the frame was submitted.
//! Never armed in normal play: no cost unless a tool asks for it.

use crate::Gpu;

/// One captured texture, rows tightly packed.
pub struct Image {
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub bytes_per_pixel: u32,
    pub data: Vec<u8>,
}

pub(crate) struct Pending {
    name: &'static str,
    buffer: wgpu::Buffer,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    bytes_per_pixel: u32,
    padded_row: u32,
}

/// Copies recorded into one frame's encoder.
#[derive(Default)]
pub struct Capture {
    pub(crate) pending: Vec<Pending>,
    /// The projection jitter of the captured frame (frame.rs `jx, jy`).
    pub jitter: [f32; 2],
    /// The exposure the temporal pass compresses colour with.
    pub exposure: f32,
}

impl Capture {
    pub fn copy(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, name: &'static str, texture: &wgpu::Texture) -> Result<(), String> {
        let format = texture.format();
        let bytes_per_pixel = format.block_copy_size(None).ok_or_else(|| format!("{name}: {format:?} cannot be copied"))?;
        let (width, height) = (texture.width(), texture.height());
        let padded_row = (width * bytes_per_pixel).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("temporal capture"),
            size: u64::from(padded_row) * u64::from(height), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded_row), rows_per_image: Some(height) } },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 });
        self.pending.push(Pending { name, buffer, width, height, format, bytes_per_pixel, padded_row });
        Ok(())
    }

    /// Map every copy; call after the frame that recorded them was submitted.
    pub fn read(self, gpu: &Gpu) -> Result<Vec<Image>, String> {
        for p in &self.pending { p.buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {}); }
        gpu.wait();
        self.pending.into_iter().map(|p| {
            let row = (p.width * p.bytes_per_pixel) as usize;
            let mapped = p.buffer.slice(..).get_mapped_range().map_err(|e| format!("{}: {e:?}", p.name))?;
            let mut data = Vec::with_capacity(row * p.height as usize);
            for y in 0..p.height as usize { data.extend_from_slice(&mapped[y * p.padded_row as usize..][..row]); }
            drop(mapped);
            p.buffer.unmap();
            Ok(Image { name: p.name, width: p.width, height: p.height, format: p.format, bytes_per_pixel: p.bytes_per_pixel, data })
        }).collect()
    }
}
