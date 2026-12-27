//! Dense FP32 convolution throughput on synthetic images with fixed synthetic
//! weights. Every submission starts from the same resident batch.
use super::{Gpu, Meter};
use std::sync::mpsc;
use std::time::Duration;
use wgpu::BufferUsages;
use wgpu::util::DeviceExt;

const BATCH: usize = 16;
const WIDTH: usize = 128;
const CHANNELS: [usize; 4] = [4, 16, 16, 4];
const LAYERS: usize = CHANNELS.len() - 1;
const OUTPUT: usize = WIDTH - 2 * LAYERS;

pub(super) fn infer(g: &Gpu, m: &Meter) -> Result<f64, String> {
    let mut state = 0x9fe323cd_u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
    };
    let images: Vec<f32> = (0..BATCH * WIDTH * WIDTH * CHANNELS[0])
        .map(|_| next())
        .collect();
    let weights: [Vec<f32>; LAYERS] = std::array::from_fn(|i| {
        let fan_in = 9 * CHANNELS[i];
        let scale = (6.0 / fan_in as f32).sqrt();
        (0..fan_in * CHANNELS[i + 1])
            .map(|_| next() * scale)
            .collect()
    });
    let device = &g.device;
    let module = device.create_shader_module(wgpu::include_wgsl!("inference/convolve.wgsl"));
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Dense image convolution"),
        layout: None,
        module: &module,
        entry_point: None,
        compilation_options: Default::default(),
        cache: None,
    });
    let upload = |bytes: &[u8], usage| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Inference input"),
            contents: bytes,
            usage,
        })
    };
    let mut source = upload(bytemuck::cast_slice(&images), BufferUsages::STORAGE);
    let mut layers = Vec::new();
    for (i, kernel) in weights.iter().enumerate() {
        let width = WIDTH - 2 * i;
        let side = width - 2;
        let outputs = CHANNELS[i + 1];
        let destination = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Feature maps"),
            size: (BATCH * side * side * outputs * size_of::<f32>()) as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let coefficients = upload(bytemuck::cast_slice(kernel), BufferUsages::STORAGE);
        let shape = [
            width as u32,
            CHANNELS[i] as u32 / 4,
            outputs as u32 / 4,
            u32::from(i + 1 < LAYERS),
        ];
        let params = upload(bytemuck::bytes_of(&shape), BufferUsages::UNIFORM);
        let entries = [&source, &coefficients, &destination, &params];
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Convolution layer"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &std::array::from_fn::<_, 4, _>(|binding| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource: entries[binding].as_entire_binding(),
            }),
        });
        layers.push((group, side.div_ceil(8) as u32, (BATCH * outputs / 4) as u32));
        source = destination;
    }
    let rate = g.bench(m, false, BATCH as f64, |encoder, _| {
        for (group, side, count) in &layers {
            // Distinct passes make each write visible to the following layer.
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(*side, *side, *count);
        }
    })?;
    validate(g, &source, &images, &weights)?;
    Ok(rate)
}

// A final pixel depends on a 7 × 7 crop. Shrink the CPU crop to 5 × 5,
// 3 × 3, then a single pixel to check all three layers independently.
fn reference(
    images: &[f32],
    weights: &[Vec<f32>; LAYERS],
    image: usize,
    x: usize,
    y: usize,
) -> Vec<f32> {
    let mut side = 1 + 2 * LAYERS;
    let mut values = Vec::new();
    for row in y..y + side {
        let start = ((image * WIDTH + row) * WIDTH + x) * CHANNELS[0];
        values.extend_from_slice(&images[start..start + side * CHANNELS[0]]);
    }
    for (i, kernel) in weights.iter().enumerate() {
        let inputs = CHANNELS[i];
        let outputs = CHANNELS[i + 1];
        let mut result = vec![0f32; (side - 2) * (side - 2) * outputs];
        for (index, dst) in result.chunks_exact_mut(outputs).enumerate() {
            let (col, row) = (index % (side - 2), index / (side - 2));
            for (k, weights) in kernel.chunks_exact(outputs).enumerate() {
                let tap = k / inputs;
                let sample = values[((row + tap / 3) * side + col + tap % 3) * inputs + k % inputs];
                for (value, weight) in dst.iter_mut().zip(weights) {
                    *value += sample * weight;
                }
            }
        }
        if i + 1 < LAYERS {
            result.iter_mut().for_each(|v| *v = v.max(0.0));
        }
        values = result;
        side -= 2;
    }
    values
}

fn validate(
    g: &Gpu,
    result: &wgpu::Buffer,
    images: &[f32],
    weights: &[Vec<f32>; LAYERS],
) -> Result<(), String> {
    let probes = [
        (0, 0, 0),
        (BATCH / 2, OUTPUT / 2, OUTPUT / 2),
        (BATCH - 1, OUTPUT - 1, OUTPUT - 1),
    ];
    let stage = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Inference validation"),
        size: 16 * probes.len() as u64,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut commands = g.device.create_command_encoder(&Default::default());
    for (i, (image, x, y)) in probes.into_iter().enumerate() {
        let offset = (image * OUTPUT + y) * OUTPUT + x;
        commands.copy_buffer_to_buffer(result, offset as u64 * 16, &stage, i as u64 * 16, 16);
    }
    let ticket = g.queue.submit([commands.finish()]);
    let (send, recv) = mpsc::channel();
    stage.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = send.send(r);
    });
    g.device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(ticket),
            timeout: Some(Duration::from_secs(10)),
        })
        .map_err(|e| e.to_string())?;
    recv.recv_timeout(Duration::from_secs(1))
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let data = stage.slice(..).get_mapped_range();
    let expected = probes
        .into_iter()
        .flat_map(|(image, x, y)| reference(images, weights, image, x, y));
    for (cpu, &gpu) in expected.zip(bytemuck::cast_slice::<u8, f32>(&data)) {
        if !gpu.is_finite() || (cpu - gpu).abs() > 0.0002 * cpu.abs().max(1.0) {
            return Err("GPU inference failed the CPU reference check.".into());
        }
    }
    drop(data);
    stage.unmap();
    Ok(())
}
