use super::*;
use crate::desktop::extended::{self as ext, Archive, Job, Report, Test};
use std::time::Duration;

#[derive(Default, Clone, Copy, PartialEq)]
enum View {
    #[default]
    Tests,
    Report,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Filter {
    #[default]
    All,
    Standard,
    Advanced,
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Ranking {
    Standard,
    Advanced,
    Graphics,
    #[default]
    Combined,
}
impl Ranking {
    fn score(self, r: &Report) -> Option<u32> {
        match self {
            Self::Standard => None,
            Self::Advanced => r.score(false),
            Self::Graphics => r.score(true),
            Self::Combined => r.total(),
        }
    }
}
pub(super) struct Panel {
    pub standard: Option<Run>,
    pub job: Option<Job>,
    pub queued: bool,
    view: View,
    filter: Filter,
    return_page: Page,
    selected: [bool; ext::TESTS.len()],
    report: Option<Report>,
    history: Archive,
    texture: Option<(usize, egui::TextureHandle)>,
    ranking: Ranking,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            job: None,
            standard: None,
            queued: false,
            view: View::Tests,
            filter: Filter::All,
            return_page: Page::Advanced,
            selected: [true; ext::TESTS.len()],
            report: None,
            history: Archive::default(),
            texture: None,
            ranking: Ranking::default(),
        }
    }
}
impl Panel {
    pub(super) fn is_report(&self) -> bool {
        self.view == View::Report
    }
    fn marked(&self) -> Vec<Test> {
        ext::TESTS
            .iter()
            .copied()
            .zip(self.selected)
            .filter_map(|(test, on)| on.then_some(test))
            .collect()
    }
}
fn ink(ui: &Ui, group: usize) -> Color32 {
    tint(ui, [3, 0, 1, 2][group])
}

impl Lab {
    pub(super) fn begin_extended(&mut self, tests: Vec<Test>) {
        self.launch_extended(tests, None);
    }

    pub(super) fn launch_extended(&mut self, tests: Vec<Test>, reservation: Option<std::fs::File>) {
        if self.session.is_some() || self.advanced.job.is_some() {
            return;
        }
        let name = self.profile_name();
        let launch = reservation
            .map_or_else(|| self.board.reserve_hardware(), Ok)
            .and_then(|lock| Job::spawn(tests, self.passes(), name, self.system.cpu.clone(), lock));
        match launch {
            Ok(job) => {
                self.advanced.standard = None;
                self.advanced.return_page = Page::Advanced;
                self.page = Page::Advanced;
                self.advanced.texture = None;
                self.advanced.job = Some(job);
                self.advanced.view = View::Tests;
            }
            Err(e) => self.notice = Some((true, e)),
        }
    }

    pub(super) fn run_marked(&mut self) {
        if self.advanced.view == View::Tests {
            self.begin_extended(self.advanced.marked());
        }
    }
    pub(super) fn run_combined(&mut self) {
        if self.advanced.job.is_some() || self.session.is_some() {
            return;
        }
        self.advanced.queued = true;
        self.start([true; 10]);
        self.advanced.queued = self.session.is_some();
        if self.advanced.queued {
            self.page = Page::Home;
        }
    }
    fn finish_extended(&mut self, ctx: &egui::Context, result: Result<Report, String>) {
        self.advanced.job = None;
        self.advanced.texture = None;
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        match result {
            Ok(mut report) => {
                report.standard = self.advanced.standard.take();
                if report.count() > 0 {
                    match Archive::add(&report) {
                        Ok(archive) => self.advanced.history = archive,
                        Err(e) => {
                            self.notice = Some((
                                true,
                                format!("Save failed. Export this report to keep it. {e}"),
                            ))
                        }
                    }
                }
                self.advanced.report = Some(report);
                self.advanced.view = View::Report;
            }
            Err(e) => {
                let completed = self.advanced.standard.take().is_some();
                let message = if completed {
                    format!("{e} The standard report is still available.")
                } else {
                    e
                };
                if completed {
                    self.page = Page::Report;
                }
                self.notice = Some((true, message));
            }
        }
    }

    pub(super) fn running_extended(&mut self, ui: &mut Ui) {
        let job = self.advanced.job.as_mut().unwrap();
        if let Some(result) = job.poll() {
            self.finish_extended(ui.ctx(), result);
            ui.ctx().request_repaint();
            return;
        }
        let p = wiz_ui::palette(ui.ctx());
        let (step, fraction, rate, frame, trace, finished, skipped) = {
            let mut s = job.observe();
            (
                s.step,
                s.fraction,
                s.rate,
                s.frame.take(),
                s.trace.clone(),
                s.finished,
                s.skipped,
            )
        };
        let spec = job.tests[step % job.tests.len()].spec();
        let offset = if self.advanced.standard.is_some() {
            10 * job.passes
        } else {
            0
        };
        let total = job.tests.len() * job.passes + offset;
        let color = ink(ui, spec.group);
        if let Some(rgba) = frame {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [ext::WIDTH as usize / 2, ext::HEIGHT as usize / 2],
                &rgba,
            );
            if let Some((n, texture)) = &mut self.advanced.texture {
                *n = step;
                texture.set(image, egui::TextureOptions::LINEAR);
            } else {
                self.advanced.texture = Some((
                    step,
                    ui.ctx()
                        .load_texture("Live graphics", image, egui::TextureOptions::LINEAR),
                ));
            }
        }
        ui.horizontal(|ui| {
            heading(ui, spec.name, 24.);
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
                ui.colored_label(p.muted, format!("Test {}/{}", offset + step + 1, total));
            });
        });
        ui.colored_label(p.muted, spec.detail);
        ui.add_space(12.);
        let available = ui.available_size();
        let (r, _) = ui.allocate_exact_size(
            vec2(available.x, (available.y - 116.).max(60.)),
            egui::Sense::hover(),
        );
        let painter = ui.painter();
        painter.rect_filled(r, 10, p.panel);
        if let Some((n, tex)) = &self.advanced.texture
            && *n == step
        {
            let w = r.width().min(r.height() * 16. / 9.);
            let rect = Rect::from_center_size(r.center(), vec2(w, w * 9. / 16.));
            egui::Image::new(tex).paint_at(ui, rect);
        } else if trace.len() > 1 {
            let mut graph = r.shrink2(vec2(24., 38.));
            graph.min.x += 70.;
            let tick = fonts::font(ui.ctx(), 12., fonts::LABEL);
            painter.text(
                pos2(graph.left(), r.top() + 16.),
                Align2::LEFT_CENTER,
                format!("Throughput  ·  {}", spec.unit),
                tick.clone(),
                p.muted,
            );
            painter.text(
                pos2(graph.right(), r.bottom() - 16.),
                Align2::RIGHT_CENTER,
                format!("Last {} samples", trace.len()),
                tick.clone(),
                p.muted,
            );
            let peak = trace.iter().copied().fold(0., f64::max) as f32 * 1.12;
            let ticks = if graph.height() > 180. { 5 } else { 2 };
            for k in 0..=ticks {
                let t = k as f32 / ticks as f32;
                let y = graph.bottom() - graph.height() * t;
                painter.hline(graph.x_range(), y, Stroke::new(1.0_f32, p.line));
                painter.text(
                    pos2(graph.left() - 10., y),
                    Align2::RIGHT_CENTER,
                    format!("{:.1}", peak * t),
                    tick.clone(),
                    p.muted,
                );
            }
            let points = trace
                .iter()
                .enumerate()
                .map(|(i, x)| {
                    pos2(
                        graph.left() + i as f32 * graph.width() / (trace.len() - 1) as f32,
                        graph.bottom() - graph.height() * (*x as f32) / peak,
                    )
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(2.5_f32, color)));
        } else {
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                if job.stopping() {
                    "Stopping…"
                } else {
                    "Preparing workload…"
                },
                fonts::font(ui.ctx(), 19., fonts::HEADING),
                p.muted,
            );
        }
        ui.add_space(10.);
        ui.horizontal(|ui| {
            let text = if rate > 0. {
                format!("{rate:.2} {}", spec.unit)
            } else {
                "Warming up…".to_owned()
            };
            ui.label(
                fonts::weight(ui.ctx(), text, fonts::BRAND)
                    .color(color)
                    .size(23.),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.colored_label(
                    p.muted,
                    format!("{finished} complete   ·   {skipped} skipped"),
                );
                if spec.group == 0 && rate > 0. && ui.available_width() > 200. {
                    ui.separator();
                    ui.colored_label(
                        color,
                        format!("2560 × 1440  ·  {:.2} ms/frame", 1000. / rate),
                    );
                }
            });
        });
        ui.add_space(5.);
        ui.add(
            egui::ProgressBar::new(((offset + step) as f32 + fraction) / total as f32)
                .fill(color)
                .desired_height(8.),
        );
        ui.ctx().request_repaint_after(Duration::from_millis(32));
    }
    pub(super) fn extended_page(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if self.advanced.is_report() {
                if ui.add(Button::icon(Icon::Back, "Back")).clicked() {
                    self.page = self.advanced.return_page;
                    self.advanced.view = View::Tests;
                }
                heading(
                    ui,
                    if self
                        .advanced
                        .report
                        .as_ref()
                        .is_some_and(|r| r.standard.is_some())
                    {
                        "Combined report"
                    } else {
                        "Advanced report"
                    },
                    22.,
                );
            } else {
                heading(ui, "Advanced tests", 22.);
                if self.advanced.report.is_some()
                    && ui
                        .add(Button::quiet(Icon::Document, "Last report"))
                        .clicked()
                {
                    self.advanced.return_page = Page::Advanced;
                    self.advanced.view = View::Report;
                }
            }
        });
        ui.add_space(10.);
        match self.advanced.view {
            View::Tests => self.extended_picker(ui),
            View::Report => self.extended_report(ui),
        }
    }
    fn extended_picker(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        let count = self.advanced.marked().len();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    count > 0,
                    Button::primary(Icon::Play, &format!("Run selected ({count})")),
                )
                .clicked()
            {
                self.run_marked();
            }
            if ui
                .add(Button::secondary(Icon::Grid, "Run all 27"))
                .on_hover_text(
                    "Run the 10 standard tests and all 17 advanced tests for a combined score.",
                )
                .clicked()
            {
                self.run_combined();
            }
            if ui.add(Button::quiet(Icon::Check, "All")).clicked() {
                self.advanced.selected.fill(true);
            }
            if ui.add(Button::quiet(Icon::Close, "Clear")).clicked() {
                self.advanced.selected.fill(false);
            }
            if ui.max_rect().width() < 700. {
                ui.end_row();
            } else {
                ui.add_space(6.);
            }
            self.pass_controls(ui);
        });
        ui.add_space(6.);
        ui.colored_label(
            p.muted,
            format!(
                "Advanced scenes render at 1440p. Run all 27 includes the standard {} suite. Unsupported tests are skipped.",
                self.preset.label()
            ),
        );
        ui.add_space(10.);
        let cols = if ui.available_width() >= 910. { 2 } else { 1 };
        for groups in [0, 1, 2, 3].chunks(cols) {
            ui.columns(cols, |columns| {
                for (&g, ui) in groups.iter().zip(columns) {
                    let color = ink(ui, g);
                    card(ui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let group: Vec<_> = ext::TESTS
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| t.spec().group == g)
                            .collect();
                        ui.horizontal(|ui| {
                            let mut checked = group.iter().all(|(i, _)| self.advanced.selected[*i]);
                            if wiz_ui::checkbox(ui, &mut checked, ext::GROUPS[g]).changed() {
                                for (i, _) in &group {
                                    self.advanced.selected[*i] = checked;
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add(Button::quiet(Icon::Play, "Run group")).clicked() {
                                    self.begin_extended(group.iter().map(|(_, t)| **t).collect());
                                }
                            });
                        });
                        ui.add_space(3.);
                        for (i, test) in group {
                            let s = test.spec();
                            ui.separator();
                            ui.push_id(i, |ui| {
                                ui.horizontal(|ui| {
                                    wiz_ui::checkbox(ui, &mut self.advanced.selected[i], s.name);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(Button::icon(
                                                Icon::Play,
                                                &format!("Run {}", s.name),
                                            ))
                                            .clicked()
                                        {
                                            self.begin_extended(vec![*test]);
                                        }
                                        ui.colored_label(color, s.unit);
                                    });
                                });
                                ui.label(RichText::new(s.detail).size(12.5).color(p.muted));
                            });
                        }
                    });
                }
            });
            ui.add_space(9.);
        }
        ui.colored_label(
            p.muted,
            "Random writes use up to 48 MiB per pass. Video decoding creates a short temporary clip. TCP stays on this computer.",
        );
    }

    fn extended_report(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        let Some(report) = self.advanced.report.as_ref() else {
            return;
        };
        let mut repeat = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(Button::primary(Icon::Refresh, "Run again"))
                .clicked()
            {
                repeat = Some((report.passes, report.rows.iter().map(|r| r.test).collect()));
            }
            if ui
                .add(Button::secondary(Icon::File, "Export JSON"))
                .on_hover_text("Export measurements and hardware names")
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("Export advanced report")
                    .set_file_name(format!("benchwiz-advanced-{}.json", report.at))
                    .add_filter("JSON", &["json"])
                    .save_file()
            {
                self.notice = Some(match report.export(&path) {
                    Ok(()) => (false, format!("Saved {}", path.display())),
                    Err(e) => (true, e),
                });
            }
            ui.colored_label(
                p.muted,
                format!(
                    "{}  ·  {}×  ·  {}",
                    report.name,
                    report.passes,
                    scores::date(report.at)
                ),
            );
        });
        ui.add_space(8.);
        let standard = report.standard.as_ref();
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut metrics = vec![
                (
                    "Tests complete",
                    format!(
                        "{} / {}",
                        report.count() + standard.map_or(0, |r| r.values.iter().flatten().count()),
                        report.rows.len() + if standard.is_some() { 10 } else { 0 }
                    ),
                ),
                ("Graphics", points(report.score(true))),
                ("Advanced", points(report.score(false))),
            ];
            if let Some(run) = standard {
                metrics.push(("Standard", points(run.score())));
                metrics.insert(0, ("Combined", points(report.total())));
            }
            if report.rows.len() == 1
                && let Some(rate) = report.rows[0].rate()
            {
                metrics.truncate(1);
                metrics.push((
                    "Measured",
                    format!("{rate:.2} {}", report.rows[0].test.spec().unit),
                ));
                metrics.push(("Points", points(report.rows[0].points())));
            } else if standard.is_none() && report.rows.len() < ext::TESTS.len() {
                metrics.truncate(1);
                if let Some(score) = report.score(true) {
                    metrics.push(("Graphics", score.to_string()));
                }
                if let Some((score, name)) = report
                    .rows
                    .iter()
                    .filter_map(|row| Some((row.points()?, row.test.spec().name)))
                    .max_by_key(|pair| pair.0)
                {
                    metrics.push(("Highest score", name.to_owned()));
                    metrics.push(("Points", score.to_string()));
                }
            }
            ui.columns(metrics.len(), |cols| {
                for (col, (key, value)) in cols.iter_mut().zip(metrics) {
                    col.colored_label(p.muted, key);
                    col.label(
                        fonts::weight(col.ctx(), value, fonts::BRAND)
                            .size(if col.available_width() < 135. {
                                15.
                            } else {
                                22.
                            })
                            .color(
                                if key == "Combined"
                                    || (standard.is_none() && key != "Tests complete")
                                {
                                    p.accent
                                } else {
                                    p.text
                                },
                            ),
                    );
                }
            });
        });
        ui.add_space(5.);
        if report.rows.len() >= 8 {
            ui.colored_label(
                p.muted,
                "Graphics requires all 8 rendering and compute tests. Advanced requires all 17.",
            );
        }
        if different_adapters(report) {
            ui.colored_label(p.warning,"DirectX and Vulkan report different GPUs. Compare their frame rates only when both use the same device.");
        }
        if report.passes > 1 {
            ui.collapsing("All passes", |ui| {
                if let Some(run) = standard {
                    for (i, unit) in UNITS.iter().enumerate() {
                        let rates = run
                            .passes
                            .iter()
                            .map(|pass| {
                                pass[i].map_or_else(|| "Skipped".to_owned(), |v| format!("{v:.2}"))
                            })
                            .collect::<Vec<_>>()
                            .join("   /   ");
                        ui.label(format!("{}    {rates} {unit}", session::name(i)));
                    }
                }
                for row in &report.rows {
                    let rates = (0..report.passes)
                        .map(|i| {
                            row.samples
                                .get(i)
                                .map_or_else(|| "Skipped".to_owned(), |v| format!("{v:.2}"))
                        })
                        .collect::<Vec<_>>()
                        .join("   /   ");
                    ui.label(format!(
                        "{}    {rates} {}",
                        row.test.spec().name,
                        row.test.spec().unit
                    ));
                }
            });
        }
        if let Some(run) = standard {
            ui.collapsing(
                format!("Standard suite · {} · 10 tests", run.preset.label()),
                |ui| {
                    for (i, value) in run.values.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(session::name(i));
                            ui.label(value.map_or_else(
                                || "Incomplete".into(),
                                |v| format!("{v:.2} {}", UNITS[i]),
                            ));
                        });
                    }
                },
            );
        }
        if report.count() == 0 {
            ui.colored_label(
                p.warning,
                "No completed tests. This report was not added to history.",
            );
        }
        let mut group = None;
        for row in &report.rows {
            let spec = row.test.spec();
            let color = ink(ui, spec.group);
            if group != Some(spec.group) {
                group = Some(spec.group);
                ui.add_space(11.);
                ui.colored_label(color, ext::GROUPS[spec.group]);
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(fonts::weight(ui.ctx(), spec.name, fonts::LABEL));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(rate) = row.rate() {
                        ui.colored_label(color, format!("{} pts", row.points().unwrap()));
                        ui.add_space(12.);
                        ui.label(format!("{rate:.2} {}", spec.unit))
                            .on_hover_text(format!(
                                "Measured {}\nReference {:.2} {}",
                                row.samples
                                    .iter()
                                    .map(|x| format!("{x:.2}"))
                                    .collect::<Vec<_>>()
                                    .join(" / "),
                                spec.reference,
                                spec.unit
                            ));
                    } else {
                        ui.colored_label(p.warning, "Skipped");
                    }
                });
            });
            ui.label(
                RichText::new(row.error.as_deref().unwrap_or(&row.detail))
                    .color(p.muted)
                    .size(12.5),
            );
        }
        ui.collapsing("How scores work", |ui| {
            ui.label("Each test earns 1,000 points at its reference rate. Repeated tests use the median.");
            ui.label("Graphics and Advanced use the geometric mean of their test ratios. Combined gives equal weight to the Standard and Advanced scores. All required tests must finish.");
        });
        if let Some((passes, tests)) = repeat {
            self.repeat_index = passes / 2;
            if let Some(run) = standard {
                self.preset = run.preset;
                self.run_combined();
            } else {
                self.begin_extended(tests);
            }
        }
    }

    pub(super) fn reset_filter(&mut self) {
        self.advanced.filter = Filter::All;
    }
    pub(super) fn reload_advanced(&mut self) {
        match Archive::load() {
            Ok(archive) => self.advanced.history = archive,
            Err(e) => {
                self.advanced.history = Archive::default();
                self.notice = Some((true, format!("Could not load advanced history. {e}")));
            }
        }
    }

    pub(super) fn open_picker(&mut self) {
        self.page = Page::Advanced;
        self.advanced.view = View::Tests;
    }

    pub(super) fn open_history(&mut self, advanced: bool) {
        self.reload();
        self.reload_advanced();
        self.page = Page::History;
        self.advanced.filter = if advanced {
            Filter::Advanced
        } else {
            Filter::Standard
        };
    }

    fn mixed_rows(&self, local_only: bool) -> Vec<(u64, bool, usize)> {
        let recent = &self.advanced.history.runs;
        let mut rows: Vec<_> = recent
            .iter()
            .enumerate()
            .map(|(i, r)| (r.at, true, i))
            .collect();
        for (i, run) in self.board.runs.iter().enumerate() {
            if local_only && run.imported {
                continue;
            }
            if recent.iter().any(|r| r.standard.as_ref() == Some(run)) {
                continue;
            }
            rows.push((run.at, false, i));
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.0));
        rows
    }

    pub(super) fn recent_runs(&mut self, ui: &mut Ui) {
        let limit = if self.page == Page::Home {
            3
        } else {
            usize::MAX
        };
        let rows = self.mixed_rows(self.page != Page::Home && self.local_only);
        if rows.is_empty() {
            let p = wiz_ui::palette(ui.ctx());
            ui.colored_label(
                p.muted,
                "No runs yet. Run a test or import a standard report from History.",
            );
        }
        for (_, advanced, i) in rows.into_iter().take(limit) {
            if advanced {
                self.advanced_row(ui, i, None);
            } else {
                self.run_row(ui, i, None);
            }
        }
    }

    pub(super) fn suite_filter(&mut self, ui: &mut Ui, ranked: bool) -> bool {
        if ranked {
            ui.horizontal_wrapped(|ui| {
                for (value, label, icon) in [
                    (Ranking::Combined, "Combined", Icon::Grid),
                    (Ranking::Standard, "Standard", Icon::Test),
                    (Ranking::Advanced, "Advanced", Icon::Scan),
                    (Ranking::Graphics, "Graphics", Icon::Display),
                ] {
                    if ui
                        .add(Button::tab(self.advanced.ranking == value, icon, label))
                        .clicked()
                    {
                        self.advanced.ranking = value;
                    }
                }
            });
            ui.add_space(8.);
            if self.advanced.ranking == Ranking::Standard {
                return false;
            }
            if self.advanced.ranking == Ranking::Combined {
                self.settings(ui);
            } else {
                ui.horizontal(|ui| {
                    ui.label("Passes");
                    for (i, n) in [1, 3, 5].into_iter().enumerate() {
                        wiz_ui::radio_value(ui, &mut self.repeat_index, i, &n.to_string());
                    }
                });
            }
            self.extended_list(ui, true);
        } else {
            ui.horizontal_wrapped(|ui| {
                for (value, label, icon) in [
                    (Filter::All, "All runs", Icon::Recent),
                    (Filter::Standard, "Standard", Icon::Test),
                    (Filter::Advanced, "Advanced & combined", Icon::Scan),
                ] {
                    if ui
                        .add(Button::tab(self.advanced.filter == value, icon, label))
                        .clicked()
                    {
                        self.advanced.filter = value;
                    }
                }
            });
            ui.add_space(8.);
            match self.advanced.filter {
                Filter::Standard => return false,
                Filter::Advanced => self.extended_list(ui, false),
                Filter::All => self.recent_runs(ui),
            }
        }
        true
    }

    fn extended_list(&mut self, ui: &mut Ui, ranked: bool) {
        let p = wiz_ui::palette(ui.ctx());
        let ranking = self.advanced.ranking;
        let mut items: Vec<_> = self
            .advanced
            .history
            .runs
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                !ranked
                    || (r.passes == self.passes()
                        && ranking.score(r).is_some()
                        && (ranking != Ranking::Combined
                            || r.standard.as_ref().is_some_and(|s| s.preset == self.preset)))
            })
            .map(|(index, r)| (index, ranking.score(r)))
            .collect();
        if ranked {
            items.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
        }
        ui.colored_label(
            p.muted,
            "Local results from the last 100 advanced runs. Select a row to open the report.",
        );
        ui.add_space(8.);
        if items.is_empty() {
            let help = match (ranked, ranking) {
                (true, Ranking::Graphics) => {
                    "Complete all eight rendering and compute tests to rank here."
                }
                (true, Ranking::Combined) => {
                    "Complete all 27 tests at this preset and pass count to rank here."
                }
                (true, _) => "Complete all 17 advanced tests at this pass count to rank here.",
                _ => "No advanced results yet.",
            };
            ui.label(help);
        }
        for (i, (index, _)) in items.into_iter().enumerate() {
            self.advanced_row(ui, index, ranked.then_some(i + 1));
        }
    }

    fn advanced_row(&mut self, ui: &mut Ui, index: usize, rank: Option<usize>) {
        let report = &self.advanced.history.runs[index];
        let p = wiz_ui::palette(ui.ctx());
        let suite = if rank.is_some() && self.advanced.ranking == Ranking::Graphics {
            "Graphics".to_owned()
        } else if rank.is_some() && self.advanced.ranking == Ranking::Advanced {
            "Advanced".to_owned()
        } else if let Some(run) = &report.standard {
            format!("Combined · {}", run.preset.label())
        } else if report.rows.len() == 1 {
            report.rows[0].test.spec().name.to_owned()
        } else {
            "Advanced".to_owned()
        };
        let title = format!(
            "{}{}   ·   {suite}",
            rank.map_or(String::new(), |n| format!("#{n}     ")),
            report.name
        );
        let score = if rank.is_some() {
            self.advanced.ranking.score(report)
        } else if report.standard.is_some() {
            report.total()
        } else if report.rows.len() == 1 {
            report.rows[0].points()
        } else {
            report.score(false).or_else(|| report.score(true))
        };
        let value = score.map_or_else(
            || {
                let standard = report.standard.as_ref();
                let completed =
                    report.count() + standard.map_or(0, |run| run.values.iter().flatten().count());
                let total = report.rows.len() + standard.map_or(0, |_| 10);
                format!("{completed} of {total} tests")
            },
            |v| format!("{v} pts"),
        );
        let detail = format!(
            "{}×   ·   {}   ·   {}",
            report.passes,
            scores::date(report.at),
            report.cpu
        );
        if wiz_ui::Row::new(&title)
            .line(&detail)
            .clickable()
            .show_with(ui, |ui| {
                wiz_ui::icons::show(ui, Icon::ChevronRight, 16., p.muted);
                ui.label(
                    fonts::weight(ui.ctx(), value, fonts::HEADING)
                        .size(16.)
                        .color(p.accent),
                );
            })
            .response
            .on_hover_text(&detail)
            .clicked()
        {
            self.advanced.return_page = self.page;
            self.advanced.report = Some(report.clone());
            self.advanced.view = View::Report;
            self.page = Page::Advanced;
        }
    }
}
fn different_adapters(report: &Report) -> bool {
    let name = |test| {
        report
            .rows
            .iter()
            .find(|row| row.test == test && row.error.is_none())
            .and_then(|row| row.detail.split(" · ").nth(1))
    };
    matches!((name(Test::DirectX),name(Test::Vulkan)),(Some(a),Some(b)) if !a.eq_ignore_ascii_case(b))
}

fn points(score: Option<u32>) -> String {
    score
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Incomplete".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_history_shows_one_row_and_preserves_the_standard_entry() {
        let mut lab = Lab::default();
        let standard = Run::new(
            "My PC".into(),
            "CPU".into(),
            "GPU".into(),
            32,
            Preset::Qhd,
            [true; 10],
            vec![BASE.map(Some)],
        );
        let mut imported = standard.clone();
        imported.imported = true;
        lab.board.runs = vec![standard.clone(), imported];
        let report = Report {
            at: standard.at + 1,
            standard: Some(standard),
            name: "My PC".into(),
            cpu: "CPU".into(),
            passes: 1,
            rows: ext::TESTS
                .iter()
                .map(|&test| ext::ResultRow {
                    test,
                    samples: vec![test.spec().reference],
                    error: None,
                    detail: String::new(),
                })
                .collect(),
        };
        let at = report.at;
        lab.advanced.history.runs.push(report);
        assert_eq!(
            lab.mixed_rows(false),
            vec![(at, true, 0), (at - 1, false, 1)]
        );
        assert_eq!(lab.mixed_rows(true), vec![(at, true, 0)]);
        assert_eq!(lab.board.runs.len(), 2);
        assert_eq!(
            lab.advanced.ranking.score(&lab.advanced.history.runs[0]),
            Some(1000)
        );
    }

    #[test]
    fn adapter_check_ignores_backend_and_driver_versions() {
        let mut report = Report {
            at: 1,
            standard: None,
            name: "PC".into(),
            cpu: "CPU".into(),
            passes: 1,
            rows: [Test::DirectX, Test::Vulkan]
                .map(ext::ResultRow::new)
                .to_vec(),
        };
        report.rows[0].detail = "Dx12 · Example GPU".into();
        report.rows[1].detail = "Vulkan · Example GPU · 8.0 GiB · driver".into();
        assert!(!different_adapters(&report));
        report.rows[1].detail = "Vulkan · Other GPU".into();
        assert!(different_adapters(&report));
        report.rows[1].error = Some("Skipped".into());
        assert!(!different_adapters(&report));
    }
}
