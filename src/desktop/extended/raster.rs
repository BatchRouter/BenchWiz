//! Native graphics and GPU data-path workloads. Device setup, shader compilation,
//! input generation and validation readbacks stay outside the measured interval.
use super::{Gpu, HEIGHT, Meter, WIDTH};
use std::sync::mpsc;
use std::time::Duration;
use wgpu::util::DeviceExt;
use wgpu::{Buffer, BufferUsages, StoreOp, TextureFormat};

const MIB: usize = 1 << 20;
const GRID: u32 = 144;
const VERTICES: u32 = 8 * (6 * 6 + 3);

/// One camera, workload and output size for both Direct3D 12 and Vulkan.
pub(super) fn scene(g: &Gpu, m: &Meter) -> Result<f64, String> {
    if !g
        .adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::MULTISAMPLED_SHADING)
    {
        return Err("Solar Arcade requires per-sample fragment shading.".into());
    }
    let code = g
        .device
        .create_shader_module(wgpu::include_wgsl!("raster/city.wgsl"));
    let surface = |format| {
        g.device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Solar Arcade 4× MSAA"),
                size: wgpu::Extent3d {
                    width: WIDTH,
                    height: HEIGHT,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 4,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
    };
    let color = surface(TextureFormat::Rgba8Unorm);
    let depth_view = surface(TextureFormat::Depth32Float);
    let clock = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Animation clock"),
        size: 16,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let pipeline = |vertex, fragment, blend| {
        let p = g
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Solar Arcade"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &code,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: 4,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &code,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: TextureFormat::Rgba8Unorm,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                cache: None,
                multiview_mask: None,
            });
        let group = bindings(g, &p.get_bind_group_layout(0), &[&clock]);
        (p, group)
    };
    let (sky, horizon) = pipeline("horizon", "heavens", None);
    let (city, facades) = pipeline("tower", "facade", None);
    let (traffic, lanes) = pipeline("shuttle", "vehicle", Some(wgpu::BlendState::ALPHA_BLENDING));
    g.bench(m, true, 1.0, |encoder, t| {
        g.queue
            .write_buffer(&clock, 0, bytemuck::bytes_of(&[t, 0., 0., 0.]));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Solar Arcade"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color,
                depth_slice: None,
                resolve_target: Some(&g.view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&sky);
        pass.set_bind_group(0, &horizon, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&city);
        pass.set_bind_group(0, &facades, &[]);
        pass.draw(0..VERTICES, 0..GRID * GRID);
        pass.set_pipeline(&traffic);
        pass.set_bind_group(0, &lanes, &[]);
        pass.draw(0..6, 0..80);
    })
}

fn bindings(g: &Gpu, layout: &wgpu::BindGroupLayout, buffers: &[&Buffer]) -> wgpu::BindGroup {
    let entries: Vec<_> = buffers
        .iter()
        .enumerate()
        .map(|(i, buffer)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: buffer.as_entire_binding(),
        })
        .collect();
    g.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Benchmark resources"),
        layout,
        entries: &entries,
    })
}

fn storage(g: &Gpu, size: usize) -> Buffer {
    g.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Device working set"),
        size: size as u64,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

// Check a result after the final submission. Copy only the words needed for
// verification and bound the wait even if a driver stops responding.
fn readback(g: &Gpu, buffer: &Buffer, offset: u64) -> Result<[u32; 4], String> {
    let stage = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Workload result check"),
        size: 16,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut commands = g.device.create_command_encoder(&Default::default());
    commands.copy_buffer_to_buffer(buffer, offset, &stage, 0, 16);
    let id = g.queue.submit([commands.finish()]);
    let (send, receive) = mpsc::channel();
    stage.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = send.send(r);
    });
    g.device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(id),
            timeout: Some(Duration::from_secs(10)),
        })
        .map_err(|e| format!("GPU verification timed out: {e}"))?;
    receive
        .recv_timeout(Duration::from_secs(1))
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let result = bytemuck::pod_read_unaligned(&stage.slice(..).get_mapped_range());
    stage.unmap();
    Ok(result)
}

struct Kernel {
    pipeline: wgpu::ComputePipeline,
    group: wgpu::BindGroup,
}

impl Kernel {
    fn new(
        g: &Gpu,
        source: wgpu::ShaderModuleDescriptor<'_>,
        input: &Buffer,
        output: &Buffer,
    ) -> Self {
        let module = g.device.create_shader_module(source);
        let pipeline = g
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Hardware measurement"),
                layout: None,
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                cache: None,
            });
        let group = bindings(g, &pipeline.get_bind_group_layout(0), &[input, output]);
        Self { pipeline, group }
    }

    fn record(&self, encoder: &mut wgpu::CommandEncoder, group: &wgpu::BindGroup, groups: u32) {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(groups, 1, 1);
    }
}

fn next_random(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

pub(super) fn compute(g: &Gpu, m: &Meter) -> Result<f64, String> {
    const BODIES: u32 = 8192;
    let mut seed = 0x73435629;
    let bodies: Vec<[f32; 4]> = (0..BODIES)
        .map(|_| {
            let mut unit = || (next_random(&mut seed) >> 8) as f32 / 16_777_216.;
            [
                2. * unit() - 1.,
                2. * unit() - 1.,
                2. * unit() - 1.,
                0.1 + unit(),
            ]
        })
        .collect();
    let input = g
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Gravity well"),
            contents: bytemuck::cast_slice(&bodies),
            usage: BufferUsages::STORAGE,
        });
    let forces = storage(g, BODIES as usize * 16);
    let gravity = Kernel::new(
        g,
        wgpu::include_wgsl!("raster/particles.wgsl"),
        &input,
        &forces,
    );
    let rate = g.bench(m, false, f64::from(BODIES).powi(2) / 1e9, |encoder, _| {
        gravity.record(encoder, &gravity.group, BODIES / 128);
    })?;
    // Check an entire force vector against the CPU using the same softened law.
    let actual = readback(g, &forces, 0)?.map(f32::from_bits);
    let mut expected = [0.0; 3];
    for body in &bodies {
        let r: [f32; 3] = std::array::from_fn(|i| body[i] - bodies[0][i]);
        let inverse = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2] + 0.015625)
            .sqrt()
            .recip();
        for (sum, offset) in expected.iter_mut().zip(r) {
            *sum += offset * body[3] * inverse.powi(3);
        }
    }
    if actual[3] != 1.
        || expected
            .into_iter()
            .zip(actual)
            .any(|(cpu, gpu)| !gpu.is_finite() || (cpu - gpu).abs() > 0.002 * cpu.abs().max(1.0))
    {
        return Err("The GPU gravity calculation failed its reference check.".into());
    }
    Ok(rate)
}

pub(super) fn bandwidth(g: &Gpu, m: &Meter) -> Result<f64, String> {
    const SIZE: usize = 128 * MIB;
    if g.device.limits().max_storage_buffer_binding_size < SIZE as u64
        || g.device.limits().max_buffer_size < SIZE as u64
    {
        return Err("VRAM streaming needs two 128 MiB storage buffers.".into());
    }
    let a = storage(g, SIZE);
    let b = storage(g, SIZE);
    let mut seed = 0x3718bb93;
    // Fill outside the timed interval. Non-uniform data avoids a best-case
    // all-zero stream. Reuse 4 MiB of host storage while populating the GPU.
    let mut block = vec![0_u32; MIB];
    for index in 0..32_u64 {
        if m.cancelled() {
            return Err("Cancelled".into());
        }
        block
            .iter_mut()
            .for_each(|word| *word = next_random(&mut seed));
        g.queue
            .write_buffer(&a, index * 4 * MIB as u64, bytemuck::cast_slice(&block));
    }
    let mut sample = [
        block[MIB - 4],
        block[MIB - 3],
        block[MIB - 2],
        block[MIB - 1],
    ];
    let stream = Kernel::new(g, wgpu::include_wgsl!("raster/stream.wgsl"), &a, &b);
    let reverse = bindings(g, &stream.pipeline.get_bind_group_layout(0), &[&b, &a]);
    let mut from_a = true;
    let rate = g.bench(m, false, (SIZE * 2) as f64 / 1e9, |encoder, _| {
        let group = if from_a { &stream.group } else { &reverse };
        stream.record(encoder, group, (SIZE / 16 / 256) as u32);
        from_a = !from_a;
        sample = sample.map(|v| v.rotate_left(1) ^ 0x9e3779b9);
    })?;
    if readback(g, if from_a { &a } else { &b }, (SIZE - 16) as u64)? != sample {
        return Err("VRAM stream verification failed.".into());
    }
    Ok(rate)
}

pub(super) fn latency(g: &Gpu, m: &Meter) -> Result<f64, String> {
    const WORDS: usize = 16 * MIB;
    const HOPS: usize = 16384;
    let mut links: Vec<u32> = (0..WORDS as u32).collect();
    let mut seed = 0x64371b85;
    // Sattolo shuffle forms a single cycle spanning all 64 MiB.
    for i in (1..WORDS).rev() {
        if i % MIB == 0 && m.cancelled() {
            return Err("Cancelled".into());
        }
        let j = ((u64::from(next_random(&mut seed)) * i as u64) >> 32) as usize;
        links.swap(i, j);
    }
    let table = g
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Random pointer chain"),
            contents: bytemuck::cast_slice(&links),
            usage: BufferUsages::STORAGE,
        });
    let cursor = storage(g, 16);
    g.queue.write_buffer(&cursor, 0, &[0; 16]);
    let chase = Kernel::new(g, wgpu::include_wgsl!("raster/chase.wgsl"), &table, &cursor);
    let rate = g.bench(m, false, HOPS as f64 / 1e6, |encoder, _| {
        chase.record(encoder, &chase.group, 1);
    })?;
    let [last, first, ..] = readback(g, &cursor, 0)?;
    let mut check = first;
    for _ in 0..HOPS {
        check = *links
            .get(check as usize)
            .ok_or("Invalid GPU pointer index.")?;
    }
    if check != last {
        return Err("GPU pointer chain verification failed.".into());
    }
    Ok(rate)
}

pub(super) fn upload(g: &Gpu, m: &Meter) -> Result<f64, String> {
    let mut seed = 0xb93283d4;
    let data: Vec<u32> = (0..8 * MIB).map(|_| next_random(&mut seed)).collect();
    let target = storage(g, data.len() * 4);
    // write_buffer stages data on the host. The next queue submission flushes
    // the copy and the common timer waits for the transfer to complete.
    let rate = g.bench(m, false, (data.len() * 4) as f64 / 1e9, |_, _| {
        g.queue
            .write_buffer(&target, 0, bytemuck::cast_slice(&data));
    })?;
    if readback(g, &target, (data.len() * 4 - 16) as u64)? != data[data.len() - 4..] {
        return Err("Host upload verification failed.".into());
    }
    Ok(rate)
}
