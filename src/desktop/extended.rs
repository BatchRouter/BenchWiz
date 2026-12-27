//! Native offscreen tests run independently of egui's OpenGL context.
mod device;
mod host;
mod inference;
mod media;
#[cfg(all(windows, target_arch = "x86_64"))]
pub(super) use media::tensor_worker;
mod optics;
mod raster;
mod records;
use device::Gpu;
pub(super) use records::{Archive, Report, ResultRow};

use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

pub const WIDTH: u32 = 2560;
pub const HEIGHT: u32 = 1440;
pub const GROUPS: [&str; 4] = ["Rendering", "Compute & memory", "AI & video", "System"];

pub struct Spec {
    pub name: &'static str,
    pub detail: &'static str,
    pub unit: &'static str,
    pub reference: f64,
    pub group: usize,
}
macro_rules! catalog {
    ($($id:ident: ($name:literal,$desc:literal,$unit:literal,$rate:literal,$group:literal)),+ $(,)?)=>{
        #[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
        pub enum Test {$($id),+}
        pub const TESTS:&[Test]=&[$(Test::$id),+];
        impl Test {
            pub fn spec(self)->Spec{
                match self {$(Self::$id=>Spec{name:$name,detail:$desc,unit:$unit,reference:$rate,group:$group}),+}
            }
        }
    }
}
catalog! {
    DirectX: ("DirectX 12","Solar Arcade · 1440p city flythrough on Windows","FPS",60.,0),
    Vulkan: ("Vulkan","Solar Arcade · same 1440p scene and camera path","FPS",60.,0),
    Rays: ("Ray tracing","Prism Arcade · Vulkan ray queries, mirrors and shadows","FPS",60.,0),
    Mesh: ("Mesh shaders","Solar Dunes · terrain generated on the GPU with Vulkan","FPS",60.,0),
    Compute: ("GPU compute","Gravity well · tiled FP32 particle interactions","G pairs/s",100.,1),
    Bandwidth: ("VRAM stream","Read and write a 256 MiB working set","GB/s",300.,1),
    Latency: ("VRAM chase","Follow dependent pointers through 64 MiB of GPU memory","M reads/s",5.,1),
    Upload: ("Host upload","Stream 32 MiB blocks from system RAM to the GPU","GB/s",10.,1),
    Tensor: ("Tensor cores","FP16 matrix products with FP32 accumulation · NVIDIA","TFLOPS",30.,2),
    Inference: ("Image inference","Three FP32 convolutions · 128 × 128 · synthetic weights","images/s",4000.,2),
    Encode: ("H.264 encode","1080p hardware encoding · FFmpeg and NVIDIA NVENC","FPS",240.,2),
    Decode: ("H.264 decode","1080p hardware decoding · FFmpeg and NVIDIA NVDEC","FPS",480.,2),
    Compress: ("Compression","DEFLATE on a reproducible 1 MiB mixed data set","MB/s",40.,3),
    Audio: ("Audio processing","128-tap FIR filter on synthetic PCM data","MS/s",30.,3),
    Cache: ("CPU cache","Dependent reads in a shuffled 16 KiB working set","M reads/s",400.,3),
    RandomWrite: ("Random write","4 KiB synced writes at queue depth one · up to 48 MiB","IOPS",3000.,3),
    Loopback: ("TCP loopback","Local TCP round trips · network stack, no external traffic","trips/s",30000.,3),
}
#[derive(Default)]
pub struct Live {
    pub step: usize,
    pub fraction: f32,
    pub rate: f64,
    pub frame: Option<Vec<u8>>,
    pub trace: std::collections::VecDeque<f64>,
    pub finished: usize,
    pub skipped: usize,
}
#[derive(Clone, Default)]
pub struct Meter {
    stop: Arc<AtomicBool>,
    live: Arc<Mutex<Live>>,
}
impl Meter {
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    fn check(&self) -> Result<(), String> {
        if self.cancelled() {
            Err("Cancelled".into())
        } else {
            Ok(())
        }
    }
    fn update(&self, fraction: f32, rate: f64) {
        if !fraction.is_finite() || !rate.is_finite() || rate <= 0. {
            return;
        }
        let mut live = self.live.lock().unwrap();
        live.fraction = fraction.clamp(0., 1.);
        live.rate = rate;
        if live.trace.len() == 200 {
            live.trace.pop_front();
        }
        live.trace.push_back(rate);
    }
    fn frame(&self, image: Vec<u8>) {
        self.live.lock().unwrap().frame = Some(image);
    }
}
fn measure(test: Test, m: &Meter) -> Result<(f64, String), String> {
    m.check()?;
    match test {
        Test::Tensor => media::tensor(m),
        Test::Encode => media::encode(m),
        Test::Decode => media::decode(m),
        Test::Compress | Test::Audio | Test::Cache | Test::RandomWrite | Test::Loopback => {
            host::measure(test, m)
        }
        _ => {
            let g = Gpu::open(test)?;
            let label = g.description();
            let rate = match test {
                Test::DirectX | Test::Vulkan => raster::scene(&g, m),
                Test::Rays => optics::ray(&g, m),
                Test::Mesh => optics::mesh(&g, m),
                Test::Compute => raster::compute(&g, m),
                Test::Bandwidth => raster::bandwidth(&g, m),
                Test::Latency => raster::latency(&g, m),
                Test::Upload => raster::upload(&g, m),
                Test::Inference => inference::infer(&g, m),
                _ => unreachable!(),
            }?;
            Ok((rate, label))
        }
    }
}

pub struct Job {
    pub tests: Vec<Test>,
    pub passes: usize,
    meter: Meter,
    handle: Option<JoinHandle<Result<Report, String>>>,
}
impl Job {
    pub fn spawn(
        tests: Vec<Test>,
        passes: usize,
        name: String,
        cpu: String,
        lock: std::fs::File,
    ) -> Result<Self, String> {
        if tests.is_empty() || !matches!(passes, 1 | 3 | 5) {
            return Err("Select tests and a valid pass count.".into());
        }
        let mut job = Self {
            tests: tests.clone(),
            passes,
            meter: Meter::default(),
            handle: None,
        };
        let m = job.meter.clone();
        let handle = std::thread::Builder::new()
            .name("advanced-benchmarks".into())
            .spawn(move || {
                let _reservation = lock;
                let mut rows: Vec<_> = tests.iter().map(|&test| ResultRow::new(test)).collect();
                for pass in 0..passes {
                    for (i, &test) in tests.iter().enumerate() {
                        m.check()?;
                        {
                            let mut live = m.live.lock().unwrap();
                            let (finished, skipped) = (live.finished, live.skipped);
                            *live = Live {
                                step: pass * tests.len() + i,
                                finished,
                                skipped,
                                ..Default::default()
                            };
                        }
                        if rows[i].error.is_some() {
                            continue;
                        }
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            measure(test, &m)
                        }))
                        .unwrap_or_else(|_| {
                            Err("The driver or workload failed. Try updating your driver.".into())
                        });
                        m.check()?;
                        match result {
                            Ok((rate, detail)) if rate.is_finite() && rate > 0. => {
                                rows[i].samples.push(rate);
                                rows[i].detail = detail;
                                if pass + 1 == passes {
                                    m.live.lock().unwrap().finished += 1;
                                }
                            }
                            other => {
                                let msg =
                                    other.err().unwrap_or_else(|| "Invalid measurement".into());
                                rows[i].error = Some(msg.chars().take(640).collect());
                                m.live.lock().unwrap().skipped += 1;
                            }
                        }
                    }
                }
                m.check()?;
                Ok(Report {
                    standard: None,
                    at: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                    name,
                    cpu,
                    passes,
                    rows,
                })
            })
            .map_err(|e| e.to_string())?;
        job.handle = Some(handle);
        Ok(job)
    }
    pub fn cancel(&self) {
        self.meter.stop.store(true, Ordering::Relaxed);
    }
    pub fn stopping(&self) -> bool {
        self.meter.cancelled()
    }
    pub fn observe(&self) -> std::sync::MutexGuard<'_, Live> {
        self.meter.live.lock().unwrap()
    }
    pub fn poll(&mut self) -> Option<Result<Report, String>> {
        if !self.handle.as_ref()?.is_finished() {
            return None;
        }
        let result = self
            .handle
            .take()?
            .join()
            .unwrap_or_else(|_| Err("Advanced benchmark stopped unexpectedly.".into()));
        Some(if self.stopping() {
            Err("Cancelled. No advanced results saved.".into())
        } else {
            result
        })
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected_tests(filter: &str) -> Result<Vec<Test>, String> {
        if filter.is_empty() {
            return Ok(TESTS.to_vec());
        }
        let mut selected = Vec::new();
        for name in filter.split(',').map(str::trim) {
            let test = TESTS
                .iter()
                .copied()
                .find(|test| format!("{test:?}") == name)
                .ok_or_else(|| {
                    format!("Unknown BENCHWIZ_CHECK workload: {name:?}. Choose from {TESTS:?}.")
                })?;
            if !selected.contains(&test) {
                selected.push(test);
            }
        }
        Ok(selected)
    }

    #[test]
    fn hardware_filter_requires_known_workloads() {
        assert_eq!(selected_tests("").unwrap(), TESTS);
        assert_eq!(
            selected_tests("DirectX, Vulkan,DirectX").unwrap(),
            [Test::DirectX, Test::Vulkan]
        );
        for invalid in ["DX12", "vulkan", "DirectX,typo", "Vulkan,", " "] {
            assert!(selected_tests(invalid).is_err(), "{invalid:?}");
        }
    }

    #[test]
    #[ignore = "explicit real hardware run"]
    fn native_workloads() {
        #[cfg(all(windows, target_arch = "x86_64"))]
        if let Some(result) = tensor_worker() {
            result.unwrap();
            return;
        }
        let filter = std::env::var_os("BENCHWIZ_CHECK").unwrap_or_default();
        let selected =
            selected_tests(filter.to_str().expect("Invalid BENCHWIZ_CHECK text")).unwrap();
        let mut executed = 0;
        let mut failures = Vec::new();
        for &test in TESTS {
            if !selected.contains(&test) {
                continue;
            }
            let m = Meter::default();
            let result = measure(test, &m);
            executed += 1;
            println!("{test:?}: {result:?}");
            if result.is_err() {
                failures.push(test);
            }
            if let Some(frame) = m.live.lock().unwrap().frame.take() {
                image::save_buffer(
                    format!("target/{test:?}.png"),
                    &frame,
                    WIDTH / 2,
                    HEIGHT / 2,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
        assert!(executed > 0);
        assert_eq!(executed, selected.len());
        assert!(failures.is_empty(), "{failures:?}");
    }
    #[test]
    fn cancelled_before_start() {
        for &test in TESTS {
            let m = Meter::default();
            m.stop.store(true, Ordering::Relaxed);
            assert_eq!(measure(test, &m).unwrap_err(), "Cancelled");
        }
    }
}
