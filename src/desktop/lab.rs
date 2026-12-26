mod dashboard;
mod scores;

use super::{
    EXPORT, PRODUCT, START,
    board::{BASE, Board, Run, UNITS},
    card,
    gpu::Gpu,
    heading,
    session::{self, GROUPS, ORDER, Session, System, TESTS},
};
use eframe::egui::{
    self, Align, Align2, Color32, Frame, Key, Layout, Modifiers, Rect, RichText, Stroke, Ui, pos2,
    vec2,
};
use wiz_ui::{Button, Header, Icon, fonts};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    Home,
    Customize,
    History,
    Ranking,
    Report,
}

#[derive(Default)]
pub(super) struct Lab {
    pub tools: bool,
    pub gpu: Gpu,
    page: Page,
    system: System,
    hero: Option<egui::TextureHandle>,
    profile: String,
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
}

impl Lab {
    pub fn open(gl: Option<&eframe::glow::Context>) -> Self {
        let mut lab = Self {
            system: System::detect(gl),
            selected: [true; 10],
            ..Default::default()
        };
        lab.reload();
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

    fn start(&mut self, tests: [bool; 10]) {
        if self.session.is_some() || !tests.contains(&true) {
            return;
        }
        if !self.system.has_gl && tests[7..].contains(&true) {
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
        self.session = Some(Session::new(tests));
    }

    fn show_run(&mut self, run: Run) {
        self.from = self.page;
        self.confirm_remove = false;
        self.compare = self
            .board
            .runs
            .iter()
            .find(|r| {
                **r != run
                    && r.at <= run.at
                    && !r.imported
                    && r.values.map(|v| v.is_some()) == run.values.map(|v| v.is_some())
            })
            .cloned();
        self.report = Some(run);
        self.page = Page::Report;
    }

    fn complete(&mut self, ctx: &egui::Context) {
        let mut job = self.session.take().unwrap();
        self.reservation = None;
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if job.stopping() {
            self.notice = Some((false, "Run cancelled. No score was saved.".into()));
            return;
        }
        self.failures = std::mem::take(&mut job.errors);
        if job.values.iter().all(Option::is_none) {
            self.notice = Some((true, self.failures.join("  ")));
            return;
        }
        let run = self.system.run(self.profile.clone(), job.values);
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
    }

    pub fn draw(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        let p = wiz_ui::palette(&ctx);
        if let Some(job) = &self.session {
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
                Page::Home => self.start([true; 10]),
                Page::Customize => self.start(self.selected),
                _ => {}
            }
        } else if self.page == Page::Report && ctx.input_mut(|i| i.consume_shortcut(&EXPORT)) {
            self.export();
        }
        let wide = root.available_width() >= 920.;
        Header::new(PRODUCT).window().show_inside(root, |bar| {
            bar.leading(|ui| {
                ui.add_enabled_ui(self.session.is_none(), |ui| {
                    let names = ui.available_width() >= 540.;
                    for (page, icon, label) in [
                        (Page::Home, Icon::Grid, "Benchmarks"),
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
                            self.page = page;
                            self.notice = None;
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
                    ui.add_enabled_ui(self.session.is_none(), |ui| {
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
                if self.session.is_some() {
                    self.running(ui);
                    return;
                }
                if let Some((error, msg)) = self.notice.clone() {
                    ui.horizontal(|ui| {
                        if ui.add(Button::icon(Icon::Close, "Dismiss")).clicked() {
                            self.notice = None;
                        }
                        ui.colored_label(if error { p.danger } else { p.muted }, msg);
                    });
                    ui.add_space(6.);
                }
                egui::ScrollArea::vertical()
                    .id_salt(self.page)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if !wide && matches!(self.page, Page::Home | Page::Customize) {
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
                ui.colored_label(p.muted, format!("Test {} of {}", job.step + 1, job.len()));
            });
        });
        ui.colored_label(p.muted, session::description(i));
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
                ui.colored_label(
                    p.muted,
                    if i >= 7 {
                        "GPU   /   1280 × 720"
                    } else {
                        GROUPS[g]
                    },
                );
            });
        });
        ui.add_space(4.);
        ui.add(
            egui::ProgressBar::new((job.step as f32 + job.fraction) / job.len() as f32)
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

fn tint(ui: &Ui, g: usize) -> Color32 {
    let colors = if wiz_ui::palette(ui.ctx()).light {
        [[17, 105, 159], [113, 70, 173], [155, 85, 11], [15, 114, 81]]
    } else {
        [
            [117, 201, 255],
            [197, 158, 255],
            [255, 186, 100],
            [123, 234, 167],
        ]
    };
    let [r, g, b] = colors[g];
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests;
