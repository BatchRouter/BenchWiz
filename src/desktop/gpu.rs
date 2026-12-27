//! The paint callback owns every GL call. Its short, synchronized offscreen
//! batches exclude egui drawing, presentation, swap waits and shader compilation.
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::{
    egui, egui_glow,
    glow::{self, HasContext},
};

mod renderer;
use super::board::Preset;
use renderer::Renderer;

pub const NAMES: [&str; 3] = ["Ember Strait", "Ion Orrery", "Verdant Array"];
pub const DESCRIPTIONS: [&str; 3] = [
    "Fly between volcanic cliffs over rippling water at sunset.",
    "Trace polished orbital rings, glowing moons and their reflections.",
    "Light 76,800 moving hexagonal pillars with a depth buffer.",
];
pub const EXTREME_DESCRIPTIONS: [&str; 3] = [
    "Trace two rays per pixel through eroded cliffs, shadows and sea foam.",
    "Trace four rays per pixel with deeper reflections and extra lighting.",
    "Illuminate 307,200 faceted crystals with 12 moving lights.",
];

#[derive(Default)]
pub struct Gpu {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    renderer: Option<Renderer>,
    sample: Option<Sample>,
    error: Option<String>,
    generation: u64,
}

struct Sample {
    scene: usize,
    resolution: [u32; 2],
    extreme: bool,
    duration: f64,
    elapsed: f64,
    frames: u64,
    warmup: f64,
    batch: u32,
    frame_interval: f64,
}

impl Sample {
    fn fps(&self) -> f64 {
        if self.elapsed == 0.0 {
            0.0
        } else {
            self.frames as f64 / self.elapsed
        }
    }

    fn render(&mut self, gl: &glow::Context, renderer: &Renderer) {
        // Drain queued window work before starting the timer. Bound each new
        // batch by the previous throughput so slow adapters start at one draw.
        unsafe { gl.finish() };
        let animation_time = self.warmup.min(0.5) + self.elapsed;
        let start = Instant::now();
        for i in 0..self.batch {
            let frame_time = animation_time + f64::from(i) * self.frame_interval;
            renderer.draw(gl, self.scene, frame_time as f32);
        }
        unsafe { gl.finish() };
        let elapsed = start.elapsed().as_secs_f64().max(1.0e-9);
        self.frame_interval = elapsed / f64::from(self.batch);
        if self.warmup < 0.5 {
            self.warmup += elapsed;
        } else {
            self.elapsed += elapsed;
            self.frames += u64::from(self.batch);
        }
        self.batch = (0.014 / self.frame_interval).round().clamp(1.0, 64.0) as u32;
    }
}

impl Gpu {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        scene: usize,
        preset: Preset,
    ) -> Result<Option<f64>, String> {
        if scene >= NAMES.len() {
            return Err("Invalid GPU scene.".into());
        }
        let resolution = preset.resolution();
        let extreme = preset == Preset::Extreme;
        let seconds = preset.seconds();
        let mut state = self.state.lock().unwrap();
        if let Some(error) = &state.error {
            return Err(error.clone());
        }
        let sample = state.sample.get_or_insert_with(|| Sample {
            scene,
            resolution,
            extreme,
            duration: f64::from(seconds),
            elapsed: 0.0,
            frames: 0,
            warmup: 0.0,
            batch: 1,
            frame_interval: 0.0,
        });
        if sample.scene != scene
            || sample.resolution != resolution
            || sample.extreme != extreme
            || sample.duration != f64::from(seconds)
        {
            return Err("The GPU test settings changed during a run.".into());
        }
        if sample.elapsed >= sample.duration {
            return Ok(Some(sample.fps()));
        }
        let generation = state.generation;
        drop(state);

        // A scrolled-away preview still needs a nonempty paint callback.
        // Skip the blit in that case, keeping the measurement identical.
        let visible = ui.is_rect_visible(rect) && rect.is_positive();
        let callback_rect = if visible {
            rect
        } else {
            ui.ctx().content_rect()
        };
        let shared = Arc::clone(&self.state);
        let callback = egui_glow::CallbackFn::new(move |_, painter| {
            let mut state = shared.lock().unwrap();
            if state.generation != generation || state.error.is_some() {
                return;
            }
            let State {
                renderer,
                sample,
                error,
                ..
            } = &mut *state;
            if let Some(sample) = sample
                && let Err(reason) = renderer::paint(painter.gl(), renderer, sample, visible)
            {
                *error = Some(reason);
            }
        });
        let painter = if visible {
            ui.painter().clone()
        } else {
            ui.ctx().layer_painter(ui.layer_id())
        };
        painter.add(egui::PaintCallback {
            rect: callback_rect,
            callback: Arc::new(callback),
        });
        ui.ctx().request_repaint();
        Ok(None)
    }

    pub fn stats(&self) -> (f32, f64) {
        let state = self.state.lock().unwrap();
        state.sample.as_ref().map_or((0.0, 0.0), |sample| {
            (
                (sample.elapsed / sample.duration).min(1.0) as f32,
                sample.fps(),
            )
        })
    }

    pub fn frames(&self) -> u64 {
        let state = self.state.lock().unwrap();
        state.sample.as_ref().map_or(0, |sample| sample.frames)
    }

    pub fn last_ms(&self) -> f64 {
        let state = self.state.lock().unwrap();
        state
            .sample
            .as_ref()
            .filter(|sample| sample.frames > 0)
            .map_or(0.0, |sample| sample.frame_interval * 1000.0)
    }

    pub fn reset(&mut self) {
        let mut state = self.state.lock().unwrap();
        state.generation = state.generation.wrapping_add(1);
        state.sample = None;
        state.error = None;
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        self.reset();
        if let Some(renderer) = self.state.lock().unwrap().renderer.take() {
            renderer.destroy(gl);
        }
    }
}
