use super::*;
use crate::desktop::extended::{self as ext, Archive, Job, Report, Test};
use std::time::Duration;

#[derive(Default, Clone, Copy, PartialEq)]
enum View {
    #[default]
    Tests,
    Report,
    History,
    Ranking,
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Ranking {
    #[default]
    Advanced,
    Graphics,
    Combined,
}
impl Ranking {
    fn score(self, r: &Report) -> Option<u32> {
        match self {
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
            selected: [true; ext::TESTS.len()],
            report: None,
            history: Archive::default(),
            texture: None,
            ranking: Ranking::default(),
        }
    }
}
impl Panel {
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
        if self.session.is_some() || self.advanced.job.is_some() {
            return;
        }
        let name = match self.profile.trim() {
            "" => "My PC",
            value => value,
        }
        .to_owned();
        let launch = self
            .board
            .reserve_hardware()
            .and_then(|lock| Job::spawn(tests, self.passes(), name, self.system.cpu.clone(), lock));
        match launch {
            Ok(job) => {
                self.advanced.standard = None;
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
    pub(super) fn open_extended_history(&mut self, rank: bool) {
        self.page = Page::Advanced;
        self.advanced.view = if rank { View::Ranking } else { View::History };
        match Archive::load() {
            Ok(a) => self.advanced.history = a,
            Err(e) => self.notice = Some((true, e)),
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
            Err(e) => self.notice = Some((true, e)),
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
        let total = job.tests.len() * job.passes;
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
                ui.colored_label(p.muted, format!("Test {}/{}", step + 1, total));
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
            let graph = r.shrink(27.);
            let peak = trace.iter().copied().fold(0., f64::max) as f32 * 1.12;
            for k in 0..=5 {
                painter.hline(
                    graph.x_range(),
                    graph.bottom() - graph.height() * k as f32 / 5.,
                    Stroke::new(1.0_f32, p.line),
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
            egui::ProgressBar::new((step as f32 + fraction) / total as f32)
                .fill(color)
                .desired_height(8.),
        );
        ui.ctx().request_repaint_after(Duration::from_millis(32));
    }
    pub(super) fn extended_page(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            heading(ui, "Advanced", 25.);
            ui.add_space(8.);
            for (v, name) in [
                (View::Tests, "Tests"),
                (View::Report, "Report"),
                (View::History, "History"),
                (View::Ranking, "Leaderboard"),
            ] {
                if v == View::Report && self.advanced.report.is_none() {
                    continue;
                }
                if ui.selectable_label(v == self.advanced.view, name).clicked() {
                    self.advanced.view = v;
                    if matches!(v, View::History | View::Ranking) {
                        self.open_extended_history(v == View::Ranking);
                    }
                }
            }
        });
        ui.add_space(10.);
        match self.advanced.view {
            View::Tests => self.extended_picker(ui),
            View::Report => self.extended_report(ui),
            View::History | View::Ranking => self.extended_list(ui),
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
            ui.add_space(6.);
            ui.colored_label(p.muted, "Passes");
            for (i, n) in [1, 3, 5].into_iter().enumerate() {
                ui.selectable_value(&mut self.repeat_index, i, format!(" {n} "));
            }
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
                metrics.push(("Combined", points(report.total())));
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
                            .color(p.accent),
                    );
                }
            });
        });
        ui.add_space(5.);
        ui.colored_label(
            p.muted,
            "Graphics requires all 8 rendering and compute tests. Advanced requires all 17. Hover a rate for pass details.",
        );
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
                ui.strong(spec.name);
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

    fn extended_list(&mut self, ui: &mut Ui) {
        let ranked = self.advanced.view == View::Ranking;
        let p = wiz_ui::palette(ui.ctx());
        if ranked {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.advanced.ranking, Ranking::Advanced, "Advanced");
                ui.selectable_value(&mut self.advanced.ranking, Ranking::Graphics, "Graphics");
                ui.selectable_value(&mut self.advanced.ranking, Ranking::Combined, "Combined");
                if self.advanced.ranking == Ranking::Combined {
                    for preset in Preset::ALL {
                        ui.selectable_value(&mut self.preset, preset, preset.label());
                    }
                }
                ui.add_space(10.);
                ui.label("Passes");
                for (i, n) in [1, 3, 5].into_iter().enumerate() {
                    ui.selectable_value(&mut self.repeat_index, i, n.to_string());
                }
            });
        }
        ui.colored_label(
            p.muted,
            "Local results from the last 100 advanced runs. Select a row to open the report.",
        );
        let ranking = if ranked {
            self.advanced.ranking
        } else {
            Ranking::Advanced
        };
        let mut items: Vec<_> = self
            .advanced
            .history
            .runs
            .iter()
            .filter(|r| {
                !ranked
                    || (r.passes == self.passes()
                        && ranking.score(r).is_some()
                        && (ranking != Ranking::Combined
                            || r.standard.as_ref().is_some_and(|s| s.preset == self.preset)))
            })
            .collect();
        if ranked {
            items.sort_by_key(|r| std::cmp::Reverse(ranking.score(r)));
        }
        ui.add_space(12.);
        if items.is_empty() {
            ui.label("No matching runs yet.");
        }
        for (i, report) in items.into_iter().enumerate() {
            let prefix = if ranked {
                format!("#{}    ", i + 1)
            } else {
                String::new()
            };
            let value = if !ranked && report.standard.is_some() {
                report.total()
            } else {
                ranking.score(report)
            }
            .map(|p| format!("{p} pts"))
            .unwrap_or_else(|| format!("{} tests", report.count()));
            let suffix = if ranked {
                String::new()
            } else if let Some(run) = &report.standard {
                format!(" · Combined {}", run.preset.label())
            } else if report.rows.len() == 1 {
                format!(" · {}", report.rows[0].test.spec().name)
            } else {
                " · Advanced".into()
            };
            let text = format!(
                "{prefix}{}{suffix}    ·    {}×    ·    {}    ·    {value}",
                report.name,
                report.passes,
                scores::date(report.at)
            );
            if ui
                .add_sized([ui.available_width(), 42.], egui::Button::new(text))
                .on_hover_text(&report.cpu)
                .clicked()
            {
                self.advanced.report = Some(report.clone());
                self.advanced.view = View::Report;
            }
            ui.add_space(4.);
        }
    }
}
fn points(score: Option<u32>) -> String {
    score
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Incomplete".into())
}
