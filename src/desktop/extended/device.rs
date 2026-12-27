//! Timed submissions target a fixed texture. Preview readback is never timed.
use super::{HEIGHT, Meter, Test, WIDTH};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use wgpu::{Backends, DeviceType, Features, TextureUsages};

pub(super) struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub view: wgpu::TextureView,
    pub adapter: wgpu::Adapter,
    texture: wgpu::Texture,
    error: Arc<Mutex<Option<String>>>,
}

impl Gpu {
    pub fn open(test: Test) -> Result<Self, String> {
        let backends = match test {
            Test::DirectX => Backends::DX12,
            Test::Vulkan | Test::Rays | Test::Mesh => Backends::VULKAN,
            _ if cfg!(target_os = "macos") => Backends::METAL,
            _ => Backends::VULKAN,
        };
        let features = match test {
            Test::Rays => Features::EXPERIMENTAL_RAY_QUERY,
            Test::Mesh => Features::EXPERIMENTAL_MESH_SHADER,
            _ => Features::empty(),
        };
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        let adapter = pollster::block_on(instance.enumerate_adapters(backends))
            .into_iter()
            .filter(|a| {
                let info = a.get_info();
                matches!(
                    info.device_type,
                    DeviceType::DiscreteGpu | DeviceType::IntegratedGpu
                ) && a.features().contains(features)
            })
            .min_by_key(|a| a.get_info().device_type != DeviceType::DiscreteGpu)
            .ok_or_else(|| {
                format!(
                    "No compatible hardware adapter for {}. Check the driver and API support.",
                    test.spec().name
                )
            })?;
        let mut device_desc = wgpu::DeviceDescriptor {
            label: Some("BenchWiz hardware tests"),
            required_features: features,
            required_limits: adapter.limits(),
            ..Default::default()
        };
        if !features.is_empty() {
            // Only our embedded shaders use these experimental native features.
            // Their input geometry, bind groups and workgroup counts are fixed.
            device_desc.experimental_features = unsafe { wgpu::ExperimentalFeatures::enabled() };
        }
        let (device, queue) =
            pollster::block_on(adapter.request_device(&device_desc)).map_err(|e| e.to_string())?;
        let error = Arc::new(Mutex::new(None));
        let errors = error.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            errors.lock().unwrap().get_or_insert_with(|| e.to_string());
        }));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Fixed 1440p scene"),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::STORAGE_BINDING
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let gpu = Self {
            device,
            queue,
            view,
            adapter,
            texture,
            error,
        };
        gpu.check()?;
        Ok(gpu)
    }

    pub fn description(&self) -> String {
        let info = self.adapter.get_info();
        let mut label = format!("{:?} · {}", info.backend, info.name);
        #[cfg(any(windows, target_os = "linux"))]
        if info.backend == wgpu::Backend::Vulkan {
            // SAFETY: query this adapter's own physical device through its live
            // instance. No Vulkan handles escape this read-only operation.
            unsafe {
                if let Some(raw) = self.adapter.as_hal::<wgpu::hal::api::Vulkan>() {
                    let props = raw
                        .shared_instance()
                        .raw_instance()
                        .get_physical_device_memory_properties(raw.raw_physical_device());
                    let local = props
                        .memory_heaps_as_slice()
                        .iter()
                        .filter(|h| h.flags.as_raw() & 1 != 0)
                        .map(|h| h.size)
                        .sum::<u64>();
                    if local > 0 {
                        label.push_str(&format!(
                            " · {:.1} GiB device-local heap",
                            local as f64 / 1073741824.
                        ));
                    }
                }
            }
        }
        if !info.driver_info.is_empty() {
            label.push_str(&format!(" · {}", info.driver_info));
        }
        label
    }

    fn check(&self) -> Result<(), String> {
        if let Some(error) = self.error.lock().unwrap().as_ref() {
            return Err(error.clone());
        }
        Ok(())
    }
    fn wait(&self) -> Result<(), String> {
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|e| format!("GPU completion failed: {e}"))?;
        self.check()
    }

    fn preview(&self, m: &Meter, buf: &wgpu::Buffer) -> Result<(), String> {
        let mut cmd = self.device.create_command_encoder(&Default::default());
        cmd.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(WIDTH * 4),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        self.queue.submit([cmd.finish()]);
        let (send, recv) = mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = send.send(r);
        });
        self.wait()?;
        recv.recv_timeout(Duration::from_secs(1))
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let frame = buf.slice(..).get_mapped_range();
        // Keep only the latest half-size preview, even if the UI is behind.
        let mut rgba = Vec::with_capacity((WIDTH * HEIGHT) as usize);
        const ROW: usize = WIDTH as usize * 4;
        for pair in frame.as_chunks::<{ ROW * 2 }>().0 {
            let (top, bottom) = pair.split_at(ROW);
            for (a, b) in top.as_chunks::<8>().0.iter().zip(bottom.as_chunks::<8>().0) {
                for k in 0..4 {
                    rgba.push(
                        ((a[k] as u16 + a[k + 4] as u16 + b[k] as u16 + b[k + 4] as u16 + 2) / 4)
                            as u8,
                    );
                }
            }
        }
        drop(frame);
        buf.unmap();
        if rgba
            .as_chunks::<4>()
            .0
            .iter()
            .step_by(103)
            .all(|p| p[..3] == rgba[..3])
        {
            return Err("The graphics pass returned a blank frame.".into());
        }
        m.frame(rgba);
        Ok(())
    }

    pub fn bench(
        &self,
        m: &Meter,
        preview: bool,
        units: f64,
        mut record: impl FnMut(&mut wgpu::CommandEncoder, f32),
    ) -> Result<f64, String> {
        self.wait()?;
        let readback = preview.then(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Preview readback"),
                size: (WIDTH * HEIGHT * 4) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let duration = if preview { 6. } else { 3. };
        let mut warmup = true;
        let mut elapsed = 0.0;
        let mut count = 0_u64;
        let mut last = 0.0;
        loop {
            m.check()?;
            let start = Instant::now();
            let mut cmd = self.device.create_command_encoder(&Default::default());
            record(&mut cmd, elapsed as f32);
            self.check()?;
            self.queue.submit([cmd.finish()]);
            self.wait()?;
            elapsed += start.elapsed().as_secs_f64();
            if warmup {
                if elapsed >= 0.35 {
                    warmup = false;
                    elapsed = 0.0;
                }
                continue;
            }
            count += 1;
            let rate = units * count as f64 / elapsed;
            if elapsed - last >= 0.075 || elapsed >= duration {
                if let Some(buf) = &readback {
                    self.preview(m, buf)?;
                }
                m.update((elapsed / duration).min(1.0) as f32, rate);
                last = elapsed;
            }
            if elapsed >= duration {
                return Ok(rate);
            }
        }
    }
}
