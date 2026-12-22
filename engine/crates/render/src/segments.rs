//! A frame's command buffers, finished in parallel. wgpu 30 records passes
//! as commands and does the real work (validation, resource tracking, the
//! backend's own encoding) in `CommandEncoder::finish`. One encoder for a
//! whole four-view frame put all of that on one thread: 8 ms on the ManCave
//! with four players. The frame cuts its encoder per view instead, and the
//! parts finish on several threads. They still submit once, in order, so
//! the GPU sees the same command stream.

/// One part of the frame: still recording, or already finished.
enum Part {
    Open(wgpu::CommandEncoder),
    Done(wgpu::CommandBuffer),
}

#[derive(Default)]
pub(crate) struct Segments(Vec<Part>);

impl Segments {
    /// Close `enc` here and continue in a fresh encoder.
    pub(crate) fn cut(&mut self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder) {
        let open = std::mem::replace(enc, device.create_command_encoder(&Default::default()));
        self.0.push(Part::Open(open));
    }

    /// A part finished elsewhere (native commands), in queue order.
    pub(crate) fn push(&mut self, done: wgpu::CommandBuffer) { self.0.push(Part::Done(done)); }

    /// Add the last encoder and finish every open part, in parallel where
    /// there are threads. Returns the buffers in queue order.
    pub(crate) fn finish(mut self, last: wgpu::CommandEncoder) -> Vec<wgpu::CommandBuffer> {
        self.0.push(Part::Open(last));
        #[cfg(not(target_arch = "wasm32"))]
        if self.0.iter().filter(|p| matches!(p, Part::Open(_))).count() > 1 {
            return std::thread::scope(|s| {
                let handles: Vec<_> = self.0.into_iter().map(|part| match part {
                    Part::Open(enc) => Ok(s.spawn(move || enc.finish())),
                    Part::Done(buffer) => Err(buffer),
                }).collect();
                handles.into_iter().map(|h| match h {
                    Ok(h) => h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                    Err(buffer) => buffer,
                }).collect()
            });
        }
        self.0.into_iter().map(|part| match part { Part::Open(enc) => enc.finish(), Part::Done(buffer) => buffer }).collect()
    }
}
