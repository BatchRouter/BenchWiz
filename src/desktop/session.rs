//! The UI owns the test queue. One worker or one GL scene may be active at a time.
use super::{
    board::{Preset, Run, valid_rate},
    engine,
    gpu::Gpu,
};
use eframe::egui;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};
use std::time::Duration;

pub const GROUPS: [&str; 4] = ["CPU", "Memory", "Storage", "GPU"];
pub const TESTS: [&[usize]; 4] = [&[0, 1, 2], &[3, 4], &[5, 6], &[7, 8, 9]];
pub const ORDER: [usize; 4] = [0, 3, 1, 2];

pub fn name(index: usize) -> &'static str {
    if index < 7 {
        engine::NAMES[index]
    } else {
        super::gpu::NAMES[index - 7]
    }
}

pub fn description(index: usize, preset: Preset) -> &'static str {
    if index < 7 {
        engine::DESCRIPTIONS[index]
    } else if preset == Preset::Extreme {
        super::gpu::EXTREME_DESCRIPTIONS[index - 7]
    } else {
        super::gpu::DESCRIPTIONS[index - 7]
    }
}

pub fn group_tests(group: usize) -> [bool; 10] {
    std::array::from_fn(|i| TESTS[group].contains(&i))
}

pub fn title(tests: [bool; 10]) -> &'static str {
    if tests.iter().all(|v| *v) {
        return "Full system";
    }
    for (g, label) in ["CPU suite", "Memory suite", "Storage suite", "GPU suite"]
        .into_iter()
        .enumerate()
    {
        if tests == group_tests(g) {
            return label;
        }
    }
    if tests.iter().filter(|v| **v).count() == 1 {
        return name(tests.iter().position(|v| *v).unwrap());
    }
    "Custom test"
}

#[derive(Default)]
pub struct System {
    pub cpu: String,
    pub ram: u32,
    pub gpu: String,
    pub threads: usize,
    pub has_gl: bool,
    monitor: Option<sysinfo::System>,
    last_sample: Option<std::time::Instant>,
    usage: Option<f32>,
}

impl System {
    pub fn detect(gl: Option<&eframe::glow::Context>) -> Self {
        use eframe::glow::{self, HasContext};
        let mut info = sysinfo::System::new();
        info.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
        info.refresh_memory();
        info.refresh_cpu_usage();
        let cpu = info
            .cpus()
            .first()
            .map(|c| c.brand().trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown CPU");
        // SAFETY: called by the eframe creator on the current rendering context.
        let gpu = gl
            .map(|gl| unsafe { gl.get_parameter_string(glow::RENDERER) })
            .unwrap_or_else(|| "OpenGL unavailable".into());
        Self {
            gpu,
            cpu: cpu.into(),
            has_gl: gl.is_some(),
            threads: std::thread::available_parallelism().map_or(1, usize::from),
            ram: (info.total_memory() as f64 / (1_u64 << 30) as f64).round() as u32,
            monitor: Some(info),
            last_sample: Some(std::time::Instant::now()),
            usage: None,
        }
    }

    // Only poll from the idle dashboard. Avoid competing with the measured work.
    pub fn idle_usage(&mut self, ctx: &egui::Context) -> Option<f32> {
        let monitor = self.monitor.as_mut()?;
        let elapsed = self.last_sample?.elapsed();
        let period = Duration::from_secs(2);
        if elapsed >= period {
            monitor.refresh_cpu_usage();
            self.last_sample = Some(std::time::Instant::now());
            self.usage = (elapsed < period * 3).then(|| monitor.global_cpu_usage());
            ctx.request_repaint_after(period);
        } else {
            ctx.request_repaint_after(period - elapsed);
        }
        self.usage
    }
}

enum Update {
    Sample(f32, f64),
    Done(Result<f64, String>),
}

pub struct Session {
    queue: Vec<usize>,
    pub preset: Preset,
    pub total_passes: usize,
    passes: Vec<[Option<f64>; 10]>,
    pub step: usize,
    // Latest successes for live progress. The report derives scores from all passes.
    pub values: [Option<f64>; 10],
    pub fraction: f32,
    pub samples: Vec<f64>,
    pub positions: Vec<f32>,
    pub errors: Vec<String>,
    cancel: Arc<AtomicBool>,
    worker: Option<Receiver<Update>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Session {
    pub fn new(selected: [bool; 10], preset: Preset, passes: usize) -> Self {
        let queue: Vec<_> = (0..10).filter(|i| selected[*i]).collect();
        assert!(!queue.is_empty());
        assert!(matches!(passes, 1 | 3 | 5));
        Self {
            queue,
            preset,
            total_passes: passes,
            passes: vec![[None; 10]; passes],
            step: 0,
            values: [None; 10],
            fraction: 0.,
            samples: Vec::new(),
            positions: Vec::new(),
            errors: Vec::new(),
            cancel: Arc::default(),
            worker: None,
        }
    }

    pub fn len(&self) -> usize {
        self.queue.len() * self.total_passes
    }
    pub fn current(&self) -> usize {
        self.queue[self.step % self.queue.len()]
    }

    pub fn pass(&self) -> usize {
        (self.step / self.queue.len() + 1).min(self.total_passes)
    }

    pub fn result(&self, system: &System, name: String) -> Run {
        Run::new(
            name,
            system.cpu.clone(),
            system.gpu.clone(),
            system.ram,
            self.preset,
            std::array::from_fn(|i| self.queue.contains(&i)),
            self.passes.clone(),
        )
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn stopping(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn sample(&mut self, fraction: f32, value: f64) {
        self.fraction = fraction.clamp(0., 1.);
        if value.is_finite() && value > 0. {
            if self.samples.len() >= 120 {
                self.samples.remove(0);
                self.positions.remove(0);
            }
            self.samples.push(value);
            self.positions.push(self.fraction);
        }
    }

    fn advance(&mut self, result: Result<f64, String>) {
        let i = self.current();
        let pass = self.pass();
        match result {
            Ok(x) if valid_rate(i, x) => {
                self.passes[pass - 1][i] = Some(x);
                self.values[i] = Some(x);
            }
            Ok(_) => self.errors.push(format!(
                "Pass {pass}, {} returned no valid samples.",
                name(i)
            )),
            Err(why) => self.errors.push(format!("Pass {pass}, {}: {why}", name(i))),
        }
        self.worker = None;
        self.fraction = 0.;
        self.samples.clear();
        self.positions.clear();
        self.step += 1;
    }

    fn cpu(&mut self, ctx: &egui::Context) -> Option<Result<f64, String>> {
        if self.worker.is_none() {
            if self.stopping() {
                return Some(Err("Cancelled".into()));
            }
            let index = self.current();
            let (send, receive) = mpsc::channel();
            let stop = self.cancel.clone();
            let wake = ctx.clone();
            let thread = std::thread::Builder::new()
                .name("hardware-test".into())
                .spawn(move || {
                    let value = engine::measure(index, 3., &stop, |f, v| {
                        let _ = send.send(Update::Sample(f, v));
                    });
                    let _ = send.send(Update::Done(value));
                    wake.request_repaint();
                });
            if let Err(e) = thread {
                return Some(Err(e.to_string()));
            }
            self.worker = Some(receive);
        }
        loop {
            match self.worker.as_ref().unwrap().try_recv() {
                Ok(Update::Sample(f, v)) => self.sample(f, v),
                Ok(Update::Done(result)) => return Some(result),
                Err(TryRecvError::Disconnected) => {
                    return Some(Err("Benchmark thread stopped unexpectedly.".into()));
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(60));
                    return None;
                }
            }
        }
    }

    /// Returns true only after a worker has released its temporary files and finished.
    pub fn tick(&mut self, ui: &mut egui::Ui, rect: egui::Rect, gpu: &mut Gpu, gl: bool) -> bool {
        let index = self.current();
        let result = if index < 7 {
            self.cpu(ui.ctx())
        } else if self.stopping() {
            Some(Err("Cancelled".into()))
        } else if !gl {
            Some(Err("Requires an OpenGL graphics driver.".into()))
        } else {
            ui.ctx().request_repaint();
            let result = gpu.show(ui, rect, index - 7, self.preset).transpose();
            let (f, v) = gpu.stats();
            self.sample(f, v);
            result
        };
        if let Some(result) = result {
            if index >= 7 {
                gpu.reset();
            }
            if self.stopping() {
                return true;
            }
            self.advance(result);
            ui.ctx().request_repaint();
        }
        self.step == self.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extreme_only_changes_graphics_workloads() {
        for i in 0..10 {
            let standard = description(i, Preset::Ultra);
            assert_eq!(standard, description(i, Preset::Hd));
            assert_eq!(standard, description(i, Preset::Qhd));
            assert_eq!(standard != description(i, Preset::Extreme), i >= 7);
        }
        assert_eq!(Preset::Extreme.seconds(), 20);
        for preset in [Preset::Hd, Preset::Qhd, Preset::Ultra] {
            assert_eq!(preset.seconds(), 8);
        }
    }
    #[test]
    fn failed_stage_cannot_rank_but_does_not_discard_successes() {
        let mut test = Session::new([true; 10], Preset::Qhd, 1);
        for i in 0..10 {
            assert_eq!(i, test.current());
            test.advance(if i == 8 {
                Err("no shader".into())
            } else {
                Ok(3.)
            });
        }
        assert_eq!(test.step, 10);
        assert_eq!(test.errors.len(), 1);
        assert_eq!(test.values[9], Some(3.));
        assert_eq!(test.values[8], None);
        assert!(
            test.result(&System::default(), "Test".into())
                .score()
                .is_none()
        );
    }

    #[test]
    fn passes_repeat_the_whole_selection_and_keep_failures() {
        let mut session = Session::new(group_tests(1), Preset::Ultra, 3);
        assert_eq!(session.len(), 6);
        for (step, rate) in [9., 7., 8., 0., 10., 6.].into_iter().enumerate() {
            assert_eq!(session.pass(), step / 2 + 1);
            assert_eq!(session.current(), 3 + step % 2);
            session.sample(0.5, 5.);
            session.advance(Ok(rate));
            assert!(session.samples.is_empty() && session.positions.is_empty());
        }
        assert_eq!(session.pass(), 3);
        assert_eq!(session.errors.len(), 1);
        assert!(session.errors[0].contains("Pass 2"));
        let run = session.result(&System::default(), "Home".into());
        assert_eq!(run.preset, Preset::Ultra);
        assert_eq!(run.selected, group_tests(1));
        assert_eq!(run.values[3], Some(9.));
        assert_eq!(run.consistency(3), Some(80.));
        assert_eq!(run.passes[1][4], None);
        assert_eq!(run.passes[2][4], Some(6.));
        assert_eq!(run.values[4], None);
        assert_eq!(run.consistency(4), None);
        assert_eq!(run.group(1), None);
    }
    #[test]
    fn invalid_rate_leaves_the_other_measurements_saveable() {
        let mut session = Session::new([true; 10], Preset::Qhd, 3);
        for pass in 0..3 {
            for (i, rate) in super::super::board::BASE.into_iter().enumerate() {
                let invalid = pass == 1 && i == 7;
                session.advance(Ok(if invalid { rate * 10_001. } else { rate }));
            }
        }
        let system = System {
            cpu: "CPU".into(),
            gpu: "GPU".into(),
            ..System::default()
        };
        let run = session.result(&system, "Test".into());
        run.validate().unwrap();
        assert_eq!(session.errors.len(), 1);
        assert!(session.errors[0].contains("Pass 2"));
        assert_eq!(run.passes[1][7], None);
        assert_eq!(run.score(), None);
        assert_eq!(run.group(3), None);
        assert_eq!(run.group(0), Some(1000));
    }

    #[test]
    fn groups_cover_the_suite_exactly_once() {
        for i in 0..10 {
            assert_eq!(TESTS.iter().filter(|g| g.contains(&i)).count(), 1);
        }
        assert_eq!(title(group_tests(3)), "GPU suite");
        assert_eq!(title(std::array::from_fn(|i| i == 1)), name(1));
    }
}
