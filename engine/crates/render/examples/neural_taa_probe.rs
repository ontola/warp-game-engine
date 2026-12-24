//! Neural TAA experiment probe (engine/docs/log/2026-12-24-neural-taa.md).
//!
//!   neural_taa_probe --weights W.bin --clip CLIP/in --out DIR
//!       run the WGSL network over a captured clip (terrain_fly
//!       --neural-capture), write each output as f16 RGBA (out/NNN.bin)
//!   neural_taa_probe --weights W.bin --bench 2560x1440 [--scale 0.6667] [--frames 200]
//!       time it on synthetic inputs next to the portable upscaler
use render::Gpu;
use render::neural_taa::{NeuralTaa, Weights};
use render::temporal_upscale::{Inputs, TemporalUpscaler};

fn arg(name: &str) -> Option<String> {
    let a: Vec<String> = std::env::args().collect();
    a.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn texture(gpu: &Gpu, label: &str, size: (u32, u32), format: wgpu::TextureFormat, data: Option<&[u8]>) -> wgpu::Texture {
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some(label),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
    if let Some(data) = data {
        let bpp = format.block_copy_size(None).unwrap();
        gpu.queue.write_texture(tex.as_image_copy(), data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * bpp), rows_per_image: Some(size.1) },
            wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 });
    }
    tex
}

fn read(gpu: &Gpu, tex: &wgpu::Texture) -> Result<Vec<u8>, String> {
    let (w, h) = (tex.width(), tex.height());
    let row = (w * 8).div_ceil(256) * 256;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * h), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(tex.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    gpu.wait();
    let m = buf.slice(..).get_mapped_range().map_err(|e| format!("{e:?}"))?;
    let mut out = Vec::with_capacity((w * h * 8) as usize);
    for y in 0..h as usize { out.extend_from_slice(&m[y * row as usize..][..(w * 8) as usize]); }
    Ok(out)
}

fn main() -> Result<(), String> {
    let weights = Weights::from_bytes(&std::fs::read(arg("--weights").ok_or("--weights FILE")?).map_err(|e| e.to_string())?)?;
    let gpu = Gpu::new()?;
    let mut net = NeuralTaa::new(&gpu, &weights)?;
    if let Some(clip) = arg("--clip") {
        let out = std::path::PathBuf::from(arg("--out").ok_or("--out DIR")?);
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{clip}/meta.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        for f in meta["frames"].as_array().ok_or("meta frames")? {
            let i = f["frame"].as_u64().unwrap();
            let dir = format!("{clip}/{i:03}");
            let mut tex = std::collections::HashMap::new();
            let mut output = (0, 0);
            for im in f["images"].as_array().unwrap() {
                let name = im["name"].as_str().unwrap();
                let size = (im["width"].as_u64().unwrap() as u32, im["height"].as_u64().unwrap() as u32);
                if name == "resolved" { output = size; continue; }
                let format = match im["format"].as_str().unwrap() { "Rgba16Float" => wgpu::TextureFormat::Rgba16Float, "Rg16Float" => wgpu::TextureFormat::Rg16Float, _ => wgpu::TextureFormat::R32Float };
                let data = std::fs::read(format!("{dir}/{name}.bin")).map_err(|e| e.to_string())?;
                tex.insert(name.to_string(), (texture(&gpu, name, size, format, Some(&data)), size));
            }
            let j = f["jitter"].as_array().unwrap();
            let input = tex["color"].1;
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            let result = net.evaluate(&gpu, &mut enc, 0, input, output, Inputs { color: &tex["color"].0, depth: &tex["depth"].0, motion: &tex["motion"].0, bias: &tex["bias"].0,
                jitter: [j[0].as_f64().unwrap() as f32, -(j[1].as_f64().unwrap() as f32)], reset: false, exposure: f["exposure"].as_f64().unwrap() as f32,
                min_blend: 0.04, clip_gamma: 1.5, exposure_state: None }, None)?;
            gpu.queue.submit([enc.finish()]);
            std::fs::write(out.join(format!("{i:03}.bin")), read(&gpu, &result)?).map_err(|e| e.to_string())?;
        }
        println!("wrote {} frames to {}", meta["frames"].as_array().unwrap().len(), out.display());
        return Ok(());
    }
    let (ow, oh) = arg("--bench").and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))).ok_or("--clip DIR or --bench WxH")?;
    let scale: f32 = arg("--scale").and_then(|s| s.parse().ok()).unwrap_or(2.0 / 3.0);
    let frames: usize = arg("--frames").and_then(|s| s.parse().ok()).unwrap_or(200);
    let input = (((ow as f32) * scale).round() as u32, ((oh as f32) * scale).round() as u32);
    if !gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY) { return Err("adapter has no timestamp queries".into()); }
    // Synthetic but plausible inputs: noisy colour, depth ramp, small motion.
    let n = (input.0 * input.1) as usize;
    let mut rng = 1u32;
    let mut next = || { rng ^= rng << 13; rng ^= rng >> 17; rng ^= rng << 5; rng as f32 / u32::MAX as f32 };
    let f16 = |v: f32| -> u16 { let b = v.to_bits(); let e = ((b >> 23) & 0xff) as i32 - 127 + 15; if e <= 0 { 0 } else { (((b >> 16) & 0x8000) | ((e as u32) << 10) | ((b >> 13) & 0x3ff)) as u16 } };
    let color: Vec<u8> = (0..n * 4).flat_map(|i| f16(if i % 4 == 3 { 1.0 } else { 500.0 + 4000.0 * next() }).to_le_bytes()).collect();
    let depth: Vec<u8> = (0..n).flat_map(|i| (0.01 + 0.5 * (i as f32 / n as f32)).to_le_bytes()).collect();
    let motion: Vec<u8> = (0..n * 2).flat_map(|_| f16(0.3 + 0.2 * next()).to_le_bytes()).collect();
    let bias: Vec<u8> = (0..n).flat_map(|_| 0f32.to_le_bytes()).collect();
    let c = texture(&gpu, "color", input, wgpu::TextureFormat::Rgba16Float, Some(&color));
    let d = texture(&gpu, "depth", input, wgpu::TextureFormat::R32Float, Some(&depth));
    let m = texture(&gpu, "motion", input, wgpu::TextureFormat::Rg16Float, Some(&motion));
    let b = texture(&gpu, "bias", input, wgpu::TextureFormat::R32Float, Some(&bias));
    let mut taau = TemporalUpscaler::new(&gpu)?;
    let query = gpu.device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 10 });
    let resolve = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 80, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 80, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let period = gpu.queue.get_timestamp_period() as f64 / 1e6;
    let mut samples: Vec<[f64; 5]> = Vec::new();
    for k in 0..frames {
        let jitter = [((k * 7) % 16) as f32 / 16.0 - 0.47, ((k * 5) % 16) as f32 / 16.0 - 0.47];
        let inputs = || Inputs { color: &c, depth: &d, motion: &m, bias: &b, jitter, reset: false, exposure: 5e-5, min_blend: 0.04, clip_gamma: 1.5, exposure_state: None };
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        net.evaluate(&gpu, &mut enc, 0, input, (ow, oh), inputs(), Some((&query, [0, 2, 4, 6])))?;
        taau.evaluate(&gpu, &mut enc, 0, input, (ow, oh), inputs(), Some((&query, 8)))?;
        enc.resolve_query_set(&query, 0..10, &resolve, 0);
        enc.copy_buffer_to_buffer(&resolve, 0, &readback, 0, 80);
        gpu.queue.submit([enc.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        gpu.wait();
        {
            let v = readback.slice(..).get_mapped_range().map_err(|e| format!("{e:?}"))?;
            let t: &[u64] = bytemuck::cast_slice(&v);
            let ms = |a: usize| t[a + 1].wrapping_sub(t[a]) as f64 * period;
            if k >= frames / 5 { samples.push([ms(0), ms(2), ms(4), ms(6), ms(8)]); }
        }
        readback.unmap();
    }
    let median = |i: usize| { let mut v: Vec<f64> = samples.iter().map(|s| s[i]).collect(); v.sort_by(f64::total_cmp); v[v.len() / 2] };
    let names = ["features+conv1", "conv2", "blend", "kernel"];
    let total: f64 = (0..4).map(median).sum();
    println!("adapter {:?}", gpu.info.name);
    println!("output {ow}x{oh}, render {}x{} (scale {scale:.3}), {} timed frames", input.0, input.1, samples.len());
    for i in 0..4 { println!("  neural {:<15} {:.3} ms", names[i], median(i)); }
    println!("  neural total          {total:.3} ms");
    println!("  portable TAAU         {:.3} ms", median(4));
    Ok(())
}
