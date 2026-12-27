mod advanced;
mod dashboard;
mod scores;

use super::{
    EXPORT, PRODUCT, START,
    board::{BASE, Board, Preset, Run, UNITS},
    gpu::Gpu,
    heading,
    session::{self, GROUPS, ORDER, Session, System, TESTS},
};
use eframe::egui::{
    self, Align, Align2, Color32, Frame, Key, Layout, Modifiers, Rect, RichText, Stroke, Ui, pos2,
    vec2,
};
use wiz_ui::{Button, Dialog, Dropdown, Empty, Header, Icon, Notice, card, fonts};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    Home,
    Customize,
    History,
    Ranking,
    Report,
    Advanced,
}

#[derive(Default)]
pub(super) struct Lab {
    pub tools: bool,
    pub gpu: Gpu,
    page: Page,
    system: System,
    profile: String,
    preset: Preset,
    repeat_index: usize,
    frame_times: std::collections::VecDeque<f32>,
    last_frame: u64,
    selected: [bool; 10],
    session: Option<Session>,
    reservation: Option<std::fs::File>,
    board: Board,
    report: Option<Run>,
    compare: Option<Run>,
    from: Page,
    confirm_remove: bool,
    local_only: bool,
    notice: Option<(bool, String)>,
    failures: Vec<String>,
    closing: bool,
    advanced: advanced::Panel,
}

impl Lab {
    fn passes(&self) -> usize {
        [1, 3, 5][self.repeat_index]
    }

    fn settings(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.colored_label(p.muted, "GPU");
            for preset in Preset::ALL {
                let [w, h] = preset.resolution();
                let hint = if preset == Preset::Extreme {
                    "4K with extra rays, reflections and four times the pillars. Expect lower FPS and sustained GPU load. Ranked separately.".to_owned()
                } else {
                    format!("Render at {w} × {h}, regardless of window size")
                };
                wiz_ui::radio_value(ui, &mut self.preset, preset, preset.label())
                    .on_hover_text(format!("{hint}\n{} measured seconds per scene", preset.seconds()));
            }
            if ui.max_rect().width() < 610. {
                ui.end_row();
            } else {
                ui.add_space(10.);
                ui.separator();
                ui.add_space(10.);
            }
            self.pass_controls(ui);
            let width=ui.max_rect().width();
            if width<610. || width>840. {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.page == Page::Ranking {
                        ui.colored_label(p.muted, "Only matching runs are ranked");
                    } else {
                        let writes = if self.page == Page::Customize {
                            256 * usize::from(self.selected[5]) + 64 * usize::from(self.selected[6])
                        } else {
                            380
                        };
                        ui.colored_label(p.muted,format!("Up to {} MiB of test data",writes*self.passes()));
                    }
                });
            }
        });
    }

    fn pass_controls(&mut self, ui: &mut Ui) {
        ui.colored_label(wiz_ui::palette(ui.ctx()).muted, "Passes");
        for (index, count) in [1, 3, 5].into_iter().enumerate() {
            wiz_ui::radio_value(ui, &mut self.repeat_index, index, &count.to_string())
                .on_hover_text(if count == 1 {
                    "Measure once"
                } else {
                    "Repeat the selection and report medians and consistency"
                });
        }
    }

    pub fn open(gl: Option<&eframe::glow::Context>) -> Self {
        let mut lab = Self {
            system: System::detect(gl),
            selected: [true; 10],
            ..Default::default()
        };
        lab.reload();
        lab.reload_advanced();
        lab.profile = lab
            .board
            .runs
            .iter()
            .find(|r| !r.imported)
            .map_or_else(|| "My PC".to_owned(), |r| r.name.clone());
        lab
    }

    fn reload(&mut self) {
        match Board::load() {
            Ok(board) => {
                self.board = board;
                self.notice = None;
            }
            Err(error) => self.notice = Some((true, error)),
        }
    }

    fn profile_name(&self) -> String {
        match self.profile.trim() {
            "" => "My PC",
            value => value,
        }
        .to_owned()
    }

    fn start(&mut self, tests: [bool; 10]) {
        if self.session.is_some() || !tests.contains(&true) {
            return;
        }
        if !self.system.has_gl && !self.advanced.queued && tests[7..].contains(&true) {
            self.notice = Some((true,"GPU tests require OpenGL. Install your graphics driver or choose CPU, memory or storage.".into()));
            return;
        }
        self.notice = None;
        self.reservation = match self.board.reserve_hardware() {
            Ok(lock) => Some(lock),
            Err(error) => {
                self.notice = Some((true, error));
                return;
            }
        };
        self.failures.clear();
        self.gpu.reset();
        self.frame_times.clear();
        self.last_frame = 0;
        self.session = Some(Session::new(tests, self.preset, self.passes()));
    }

    fn show_run(&mut self, run: Run) {
        self.from = self.page;
        self.confirm_remove = false;
        self.compare = self
            .board
            .runs
            .iter()
            .find(|r| **r != run && r.at <= run.at && !r.imported && comparable(r, &run))
            .cloned();
        self.report = Some(run);
        self.page = Page::Report;
    }

    fn complete(&mut self, ctx: &egui::Context) {
        let mut job = self.session.take().unwrap();
        let run_all = std::mem::take(&mut self.advanced.queued);
        let reservation = self.reservation.take();
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if job.stopping() {
            self.notice = Some((false, "Run cancelled. No score was saved.".into()));
            return;
        }
        self.failures = std::mem::take(&mut job.errors);
        let run = job.result(&self.system, self.profile_name());
        if run.passes.iter().flatten().all(Option::is_none) {
            self.notice = Some((true, self.failures.join("  ")));
            return;
        }
        if let Err(e) = self.board.add(run.clone()) {
            self.notice = Some((
                true,
                format!("Run not saved. {e} Export a copy before leaving."),
            ));
        }
        if self.page == Page::Report {
            self.page = self.from;
        }
        self.show_run(run);
        if run_all {
            self.launch_extended(super::extended::TESTS.to_vec(), reservation);
            if self.advanced.job.is_some() {
                self.advanced.standard = self.report.clone();
            }
        }
    }

    pub fn draw(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        let p = wiz_ui::palette(&ctx);
        let busy = self.session.is_some() || self.advanced.job.is_some();
        if let Some(job) = &self.advanced.job {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                job.cancel();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                job.cancel();
            }
        } else if let Some(job) = &self.session {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                job.cancel();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                job.cancel();
            }
        } else if ctx.input_mut(|i| i.consume_shortcut(&START)) {
            match self.page {
                Page::Home => self.run_combined(),
                Page::Customize => self.start(self.selected),
                Page::Advanced => self.run_marked(),
                _ => {}
            }
        } else if self.page == Page::Report && ctx.input_mut(|i| i.consume_shortcut(&EXPORT)) {
            self.export();
        }
        let wide = root.available_width() >= 920.;
        Header::new(PRODUCT).window().show_inside(root, |bar| {
            bar.leading(|ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    let names = ui.available_width() >= 655.;
                    for (page, icon, label) in [
                        (Page::Home, Icon::Grid, "Benchmarks"),
                        (Page::Advanced, Icon::Scan, "Advanced"),
                        (Page::History, Icon::Recent, "History"),
                        (Page::Ranking, Icon::Table, "Leaderboard"),
                    ] {
                        let tab = Button::tab(
                            page == self.page
                                || (page == Page::Home && self.page == Page::Customize),
                            icon,
                            label,
                        );
                        if ui.add(if names { tab } else { tab.icon_only() }).clicked() {
                            self.notice = None;
                            match page {
                                Page::Advanced => self.open_picker(),
                                Page::History | Page::Ranking => {
                                    self.reload();
                                    self.reload_advanced();
                                    self.page = page;
                                }
                                _ => self.page = page,
                            }
                        }
                    }
                    let tools = Button::quiet(Icon::Code, "Tools");
                    if ui
                        .add(if names { tools } else { tools.icon_only() })
                        .on_hover_text("Time commands, compare programs and measure file I/O")
                        .clicked()
                    {
                        self.tools = true;
                    }
                });
            });
            if wide {
                bar.trailing(|ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        ui.add(
                            wiz_ui::text_edit(ui, &mut self.profile)
                                .desired_width(112.)
                                .hint_text("My PC")
                                .char_limit(48),
                        )
                        .on_hover_text("Profile name saved with new scores");
                    });
                    ui.label(RichText::new("Profile").color(p.muted));
                });
            }
        });
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .inner_margin(if wide { 24 } else { 14 }),
            )
            .show_inside(root, |ui| {
                if self.advanced.job.is_some() {
                    self.running_extended(ui);
                    return;
                }
                if self.session.is_some() {
                    self.running(ui);
                    return;
                }
                if let Some((error, msg)) = self.notice.clone() {
                    let notice = if error {
                        Notice::error(&msg)
                    } else {
                        Notice::info(&msg)
                    };
                    if notice.dismissible().show(ui).is_some() {
                        self.notice = None;
                    }
                    ui.add_space(6.);
                }
                egui::ScrollArea::vertical()
                    .id_salt((self.page, self.advanced.is_report()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if !wide
                            && matches!(self.page, Page::Home | Page::Customize | Page::Advanced)
                        {
                            ui.horizontal(|ui| {
                                ui.label("Profile");
                                ui.add(
                                    wiz_ui::text_edit(ui, &mut self.profile)
                                        .desired_width(150.)
                                        .hint_text("My PC")
                                        .char_limit(48),
                                );
                            });
                            ui.add_space(5.);
                        }
                        match self.page {
                            Page::Home => self.dashboard(ui),
                            Page::Customize => self.customize(ui),
                            Page::History | Page::Ranking => self.scores(ui),
                            Page::Report => self.report(ui),
                            Page::Advanced => self.extended_page(ui),
                        }
                    });
            });
    }

    fn running(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        let job = self.session.as_ref().unwrap();
        let i = job.current();
        let g = TESTS.iter().position(|t| t.contains(&i)).unwrap();
        let color = tint(ui, g);
        ui.horizontal(|ui| {
            heading(ui, session::name(i), 24.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !job.stopping(),
                        Button::secondary(
                            Icon::Stop,
                            if job.stopping() {
                                "Stopping…"
                            } else {
                                "Cancel"
                            },
                        ),
                    )
                    .on_hover_text("Escape")
                    .clicked()
                {
                    job.cancel();
                }
                if job.total_passes > 1 {
                    ui.colored_label(
                        p.accent,
                        format!("Pass {}/{}", job.pass(), job.total_passes),
                    );
                }
                let phase = if self.advanced.queued {
                    "Standard"
                } else {
                    "Test"
                };
                ui.colored_label(p.muted, format!("{phase} {}/{}", job.step + 1, job.len()));
            });
        });
        ui.colored_label(p.muted, session::description(i, job.preset));
        ui.add_space(9.);
        let available = ui.available_size();
        let size = vec2(available.x, (available.y - 96.).max(60.));
        let (panel, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(panel, 10, p.panel);
        let width = (panel.height() * 16. / 9.).min(panel.width());
        let screen = Rect::from_center_size(panel.center(), vec2(width, width * 9. / 16.));
        if i < 7 {
            let mut graph = panel.shrink2(vec2(25., 34.));
            graph.min.x += 58.;
            let peak = job.samples.iter().copied().fold(0., f64::max).max(0.001) * 1.12;
            let tick = fonts::font(ui.ctx(), 12., fonts::LABEL);
            let steps = if graph.height() > 270. { 6 } else { 3 };
            for k in 0..=steps {
                let fraction = k as f32 / steps as f32;
                let y = egui::lerp(graph.y_range(), fraction);
                painter.hline(graph.x_range(), y, Stroke::new(1.0_f32, p.line));
                if !job.samples.is_empty() {
                    let rate = peak * f64::from(1. - fraction);
                    let label = if peak >= 100. {
                        format!("{rate:.0}")
                    } else {
                        format!("{rate:.2}")
                    };
                    painter.text(
                        pos2(graph.left() - 12., y),
                        Align2::RIGHT_CENTER,
                        label,
                        tick.clone(),
                        p.muted,
                    );
                }
            }
            painter.text(
                pos2(graph.left() - 12., graph.top() - 19.),
                Align2::RIGHT_CENTER,
                UNITS[i],
                tick.clone(),
                color,
            );
            for k in 0..=4 {
                let x = egui::lerp(graph.x_range(), k as f32 / 4.);
                painter.text(
                    pos2(x, graph.bottom() + 18.),
                    Align2::CENTER_CENTER,
                    format!("{}%", k * 25),
                    tick.clone(),
                    p.muted,
                );
            }
            let mut last = None;
            for (j, sample) in job.samples.iter().enumerate() {
                let at = pos2(
                    graph.left() + graph.width() * job.positions[j],
                    graph.bottom() - graph.height() * (sample / peak) as f32,
                );
                if let Some(prev) = last {
                    painter.line_segment([prev, at], Stroke::new(2.5_f32, color));
                }
                last = Some(at);
            }
            if let Some(at) = last {
                painter.circle_filled(at, 5., color);
            } else {
                painter.text(
                    graph.center(),
                    Align2::CENTER_CENTER,
                    "Preparing workload…",
                    fonts::font(ui.ctx(), 18., fonts::LABEL),
                    p.muted,
                );
            }
        }
        ui.add_space(8.);
        let frames = self.gpu.frames();
        let ms = self.gpu.last_ms() as f32;
        if frames < self.last_frame || frames == 0 {
            self.frame_times.clear();
        }
        if frames > self.last_frame && ms > 0. && ms.is_finite() {
            if self.frame_times.len() == 100 {
                self.frame_times.pop_front();
            }
            self.frame_times.push_back(ms);
        }
        self.last_frame = frames;
        ui.horizontal(|ui| {
            let live = job.samples.last().map_or_else(
                || "Warming up…".to_owned(),
                |v| format!("{v:.2} {}", UNITS[i]),
            );
            ui.label(
                fonts::weight(ui.ctx(), live, fonts::BRAND)
                    .size(24.)
                    .color(color),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if i < 7 {
                    ui.colored_label(p.muted, GROUPS[g]);
                } else {
                    let [w, h] = job.preset.resolution();
                    if job.preset == Preset::Extreme {
                        ui.colored_label(p.warning, "4K Extreme");
                    } else {
                        ui.colored_label(p.muted, format!("{w} × {h}"));
                    }
                    if frames > 0 {
                        ui.separator();
                        ui.colored_label(p.text, format!("{frames} frames"));
                        ui.separator();
                        ui.colored_label(p.text, format!("{ms:.2} ms/frame"))
                            .on_hover_text(
                                "Average render time per frame in the latest completed batch",
                            );
                        if ui.available_width() > 170. {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(150., 25.), egui::Sense::hover());
                            let peak = self.frame_times.iter().copied().fold(0.01_f32, f32::max);
                            let points = self
                                .frame_times
                                .iter()
                                .rev()
                                .enumerate()
                                .map(|(n, v)| {
                                    pos2(
                                        r.right() - n as f32 * 1.5,
                                        r.bottom() - r.height() * v / peak,
                                    )
                                })
                                .collect();
                            ui.painter()
                                .add(egui::Shape::line(points, Stroke::new(1.5_f32, color)));
                            resp.on_hover_text("Recent batch times per frame. Lower is faster.");
                        }
                    }
                }
            });
        });
        ui.add_space(4.);
        ui.add(
            egui::ProgressBar::new(
                (job.step as f32 + job.fraction)
                    / if self.advanced.queued {
                        (27 * job.total_passes) as f32
                    } else {
                        job.len() as f32
                    },
            )
            .fill(color)
            .desired_height(8.),
        );
        if self
            .session
            .as_mut()
            .unwrap()
            .tick(ui, screen, &mut self.gpu, self.system.has_gl)
        {
            self.complete(ui.ctx());
            ui.ctx().request_repaint();
        }
    }
}

fn comparable(a: &Run, b: &Run) -> bool {
    a.preset == b.preset && a.passes.len() == b.passes.len() && a.selected == b.selected
}

fn tint(ui: &Ui, _group: usize) -> Color32 {
    wiz_ui::palette(ui.ctx()).accent
}

#[cfg(test)]
mod tests;
