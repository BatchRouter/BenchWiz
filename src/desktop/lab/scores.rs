use super::*;
use eframe::egui::{Sense, WidgetInfo, WidgetType};

pub(super) fn date(at: u64) -> String {
    let Ok(t) = time::OffsetDateTime::from_unix_timestamp(at as i64) else {
        return "Unknown date".into();
    };
    format!(
        "{} {:02}   ·   {:02}:{:02}:{:02} UTC",
        &t.month().to_string()[..3],
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

fn suite(run: &Run) -> &'static str {
    session::title(run.selected)
}

fn caption(run: &Run) -> String {
    let origin = if run.imported { "  ·  Imported" } else { "" };
    format!(
        "{}  ·  {}  ·  {}  ·  {}×  ·  {}{origin}",
        run.name,
        suite(run),
        run.preset.label(),
        run.passes.len(),
        date(run.at)
    )
}

impl Lab {
    pub(super) fn export(&mut self) {
        let Some(run) = &self.report else {
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export measurements and hardware details")
            .add_filter("BenchWiz result", &["json"])
            .set_file_name(format!("benchwiz-{}.json", run.at))
            .save_file()
        else {
            return;
        };
        self.notice = Some(match run.export(&path) {
            Ok(()) => (false, format!("Saved {}", path.display())),
            Err(e) => (true, e),
        });
    }

    pub(super) fn import(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import a BenchWiz result")
            .add_filter("BenchWiz result", &["json"])
            .pick_file()
        else {
            return;
        };
        self.notice = Some(match self.board.import(&path) {
            Ok(()) => {
                self.page = Page::History;
                self.local_only = false;
                (
                    false,
                    "Run imported. The score was recalculated from unverified measurements.".into(),
                )
            }
            Err(e) => (true, e),
        });
    }

    pub(super) fn run_row(&mut self, ui: &mut Ui, i: usize, rank: Option<usize>) {
        let p = wiz_ui::palette(ui.ctx());
        let run = &self.board.runs[i];
        let score = run.score().map_or_else(
            || {
                ORDER
                    .into_iter()
                    .find_map(|g| run.group(g).map(|v| format!("{}  {v}", GROUPS[g])))
                    .unwrap_or_else(|| "Details".into())
            },
            |s| format!("{s} pts"),
        );
        let title = format!("{}   ·   {}", run.name, suite(run));
        let origin = if run.imported {
            "Imported · unverified"
        } else {
            "Local"
        };
        let sub = format!(
            "{}  ·  {}×  ·  {origin}  ·  {}",
            run.preset.label(),
            run.passes.len(),
            date(run.at)
        );
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::click());
        resp.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Button, true, format!("{title}, {sub}, {score}"))
        });
        let painter = ui.painter();
        let hot = resp.hovered() || resp.has_focus();
        painter.rect_filled(r, 9, if hot { p.hover } else { p.panel });
        let mut x = r.left() + 16.;
        if let Some(rank) = rank {
            painter.text(
                pos2(x, r.center().y),
                Align2::LEFT_CENTER,
                format!("#{rank}"),
                fonts::font(ui.ctx(), 18., fonts::BRAND),
                match rank {
                    1 if !p.light => Color32::from_rgb(255, 209, 94),
                    2 if !p.light => Color32::from_rgb(202, 220, 241),
                    3 if !p.light => Color32::from_rgb(238, 162, 117),
                    _ => p.muted,
                },
            );
            x += 65.;
        }
        let wide = r.width() > 800.;
        let end = if wide { r.center().x } else { r.right() - 144. };
        let paint =
            painter.with_clip_rect(Rect::from_min_max(pos2(x, r.top()), pos2(end, r.bottom())));
        paint.text(
            pos2(x, r.top() + 21.),
            Align2::LEFT_CENTER,
            &title,
            fonts::font(ui.ctx(), 15., fonts::HEADING),
            p.text,
        );
        paint.text(
            pos2(x, r.top() + 43.),
            Align2::LEFT_CENTER,
            sub,
            fonts::font(ui.ctx(), 12.5, fonts::REGULAR),
            p.muted,
        );
        if wide {
            let paint = painter.with_clip_rect(Rect::from_min_max(
                pos2(end, r.top()),
                pos2(r.right() - 151., r.bottom()),
            ));
            for (y, model) in [(21., &run.cpu), (43., &run.gpu)] {
                paint.text(
                    pos2(end + 5., r.top() + y),
                    Align2::LEFT_CENTER,
                    model,
                    fonts::font(ui.ctx(), 13., fonts::REGULAR),
                    p.muted,
                );
            }
        }
        painter.text(
            r.right_center() - vec2(40., 0.),
            Align2::RIGHT_CENTER,
            score,
            fonts::font(ui.ctx(), 16., fonts::HEADING),
            p.accent,
        );
        wiz_ui::icons::paint(
            painter,
            Rect::from_center_size(r.right_center() - vec2(20., 0.), vec2(16., 16.)),
            Icon::ChevronRight,
            p.muted,
            p.muted,
        );
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(caption(run))
            .clicked()
        {
            self.failures.clear();
            self.show_run(run.clone());
        }
    }

    pub(super) fn scores(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        let ranked = self.page == Page::Ranking;
        ui.horizontal_wrapped(|ui| {
            heading(ui, if ranked { "Leaderboard" } else { "Run history" }, 26.);
            if ui.add(Button::quiet(Icon::Scan, "Advanced")).clicked() {
                self.open_extended_history(ranked);
                return;
            }
            ui.add_space(10.);
            wiz_ui::checkbox(ui, &mut self.local_only, "Local only");
            if ui
                .add(Button::icon(Icon::Refresh, "Reload history"))
                .clicked()
            {
                self.reload();
            }
            if ui
                .add(Button::secondary(Icon::Open, "Import run"))
                .clicked()
            {
                self.import();
            }
        });
        ui.add_space(4.);
        ui.colored_label(p.muted,if ranked {
            "Complete system runs, ranked by score. Import a friend’s JSON to compare offline. Imported measurements are unverified."
        } else {
            "Newest first. Open a run to see measurements, compare results or export a copy."
        });
        if ranked {
            ui.add_space(7.);
            self.settings(ui);
        }
        ui.add_space(12.);
        let mut rows: Vec<usize> = if ranked {
            self.board.ranking(self.preset, self.passes())
        } else {
            (0..self.board.runs.len()).collect()
        };
        if self.local_only {
            rows.retain(|i| !self.board.runs[*i].imported);
        }
        if rows.is_empty() {
            card(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add_space(32.);
                    wiz_ui::icons::show(
                        ui,
                        if ranked { Icon::Table } else { Icon::Recent },
                        42.,
                        p.accent,
                    );
                    heading(
                        ui,
                        if ranked {
                            "No full scores for these settings"
                        } else {
                            "No matching runs"
                        },
                        20.,
                    );
                    ui.add_space(8.);
                    if ui.add(Button::primary(Icon::Play, "Standard 10")).clicked() {
                        self.start([true; 10]);
                    }
                    ui.add_space(32.);
                });
            });
        }
        for (index, i) in rows.into_iter().enumerate() {
            self.run_row(ui, i, ranked.then_some(index + 1));
        }
    }

    pub(super) fn report(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        let run = self.report.as_ref().unwrap().clone();
        let saved = self.board.runs.iter().position(|r| *r == run);
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::icon(Icon::Back, "Back")).clicked() {
                self.page = self.from;
                self.notice = None;
            }
            heading(ui, suite(&run), 24.);
            ui.colored_label(
                p.accent,
                format!("{}  ·  {}×", run.preset.label(), run.passes.len()),
            );
            if ui
                .add(Button::primary(Icon::Refresh, "Run again"))
                .on_hover_text("Repeat these tests on this computer under the current profile")
                .clicked()
            {
                self.preset = run.preset;
                self.repeat_index = run.passes.len() / 2;
                self.start(run.selected);
            }
            if ui
                .add(Button::secondary(Icon::File, "Export JSON"))
                .on_hover_text(
                    "Includes profile, date, hardware names, memory capacity and measurements",
                )
                .clicked()
            {
                self.export();
            }
            if saved.is_some()
                && ui
                    .add(Button::icon(Icon::Trash, "Remove from history"))
                    .clicked()
            {
                self.confirm_remove = true;
            }
        });
        if self.confirm_remove
            && let Some(i) = saved
        {
            ui.horizontal_wrapped(|ui| {
                ui.label("Remove this run from history and ranking?");
                if ui.add(Button::secondary(Icon::Trash, "Remove")).clicked() {
                    match self.board.remove(i) {
                        Ok(()) => {
                            self.page = self.from;
                            self.notice = Some((false, "Run removed.".into()));
                        }
                        Err(e) => self.notice = Some((true, e)),
                    }
                    self.confirm_remove = false;
                }
                if ui.add(Button::quiet(Icon::Close, "Keep")).clicked() {
                    self.confirm_remove = false;
                }
            });
        }
        ui.add_space(6.);
        for error in &self.failures {
            ui.colored_label(p.danger, error);
        }
        if run.imported {
            ui.colored_label(p.warning, "Imported measurements are unverified.");
        }
        ui.colored_label(
            p.muted,
            format!(
                "{}   ·   {}   ·   {} GiB   ·   {}   ·   {}",
                run.name,
                run.cpu,
                run.ram_gib,
                run.gpu,
                date(run.at)
            ),
        );
        ui.add_space(10.);
        card(ui).show(ui, |ui| {
            let mut metrics = Vec::new();
            if let Some(score) = run.score() {
                metrics.push(("System", score.to_string(), p.accent));
            }
            for g in ORDER {
                if let Some(score) = run.group(g) {
                    metrics.push((GROUPS[g], score.to_string(), tint(ui, g)));
                }
            }
            if metrics.is_empty() {
                let complete = run.values.iter().flatten().count();
                let count = run.selected.iter().filter(|v| **v).count();
                if count == 1
                    && let Some(i) = run.selected.iter().position(|v| *v)
                    && let Some(median) = run.values[i]
                {
                    let format_rate = |v: f64| format!("{v:.2} {}", UNITS[i]);
                    metrics.push(("Measured rate", format_rate(median), p.accent));
                    if let Some(consistency) = run.consistency(i) {
                        let samples = run.passes.iter().filter_map(|pass| pass[i]);
                        metrics[0].0 = "Median";
                        metrics.push((
                            "Slowest",
                            format_rate(samples.clone().fold(f64::INFINITY, f64::min)),
                            p.text,
                        ));
                        metrics.push(("Fastest", format_rate(samples.fold(0., f64::max)), p.text));
                        metrics.push(("Consistency", format!("{consistency:.1}%"), p.accent));
                    } else {
                        metrics.push(("Reference", format_rate(BASE[i]), p.text));
                        metrics.push((
                            "Relative speed",
                            format!("{:.2}×", median / BASE[i]),
                            p.accent,
                        ));
                    }
                } else {
                    metrics.push(("Tests completed", format!("{complete} / {count}"), p.accent));
                    metrics.push(("Passes", run.passes.len().to_string(), p.text));
                    metrics.push(("GPU preset", run.preset.label().to_owned(), p.text));
                }
            }
            ui.columns(metrics.len(), |cols| {
                for (ui, (label, value, color)) in cols.iter_mut().zip(metrics) {
                    ui.colored_label(p.muted, label);
                    let size = (ui.available_width() / (value.chars().count() as f32 * 0.62))
                        .clamp(13., 30.);
                    ui.label(
                        fonts::weight(ui.ctx(), value, fonts::BRAND)
                            .size(size)
                            .color(color),
                    );
                }
            });
        });
        if run.score().is_none() {
            ui.colored_label(
                p.muted,
                "Complete all ten tests in every pass for a ranked system score.",
            );
        }
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            ui.label("Compare with");
            let selected = self
                .compare
                .as_ref()
                .map(caption)
                .unwrap_or_else(|| "No comparison".into());
            egui::ComboBox::from_id_salt("comparison")
                .selected_text(selected)
                .width((ui.available_width() - 5.).min(520.))
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.compare, None, "No comparison");
                    for other in self
                        .board
                        .runs
                        .iter()
                        .filter(|r| **r != run && comparable(r, &run))
                    {
                        if ui
                            .selectable_label(self.compare.as_ref() == Some(other), caption(other))
                            .clicked()
                        {
                            self.compare = Some(other.clone());
                        }
                    }
                })
                .response
                .on_hover_text("Same tests, GPU preset and pass count");
        });
        ui.add_space(6.);
        let wide = ui.available_width() > 720.;
        let repeated = run.passes.len() > 1;
        if repeated {
            let lowest = (0..10)
                .filter_map(|i| run.consistency(i).map(|v| (i, v)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, pct)) = lowest {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{}-pass medians", run.passes.len()));
                    ui.colored_label(
                        p.muted,
                        format!("Lowest consistency   ·   {}   {pct:.1}%", session::name(i)),
                    );
                });
            }
        }
        for g in ORDER {
            for &i in TESTS[g] {
                let Some(value) = run.values[i] else {
                    if run.selected[i] {
                        ui.colored_label(
                            p.warning,
                            format!("{}   ·   Incomplete", session::name(i)),
                        );
                    }
                    continue;
                };
                let old = self.compare.as_ref().and_then(|r| r.values[i]);
                let color = tint(ui, g);
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 29.), Sense::hover());
                let painter = ui.painter();
                painter.circle_filled(r.left_center() + vec2(5., 0.), 3.5, color);
                painter.text(
                    r.left_center() + vec2(18., 0.),
                    Align2::LEFT_CENTER,
                    session::name(i),
                    fonts::font(ui.ctx(), 14., fonts::LABEL),
                    p.text,
                );
                let edge = r.right() - if wide { 320. } else { 264. };
                let stability = run.consistency(i);
                let reserve = if stability.is_some() { 76. } else { 0. };
                if wide {
                    let bar = Rect::from_min_max(
                        pos2(r.left() + 197., r.center().y - 3.),
                        pos2(edge - 15. - reserve, r.center().y + 3.),
                    );
                    let ratio = (value / BASE[i]) as f32;
                    let fraction = ratio / (1. + ratio);
                    painter.rect_filled(bar, 3, p.surface);
                    painter.rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * fraction, bar.height())),
                        3,
                        color,
                    );
                    painter.vline(
                        bar.center().x,
                        bar.expand(2.).y_range(),
                        Stroke::new(1.0_f32, p.text),
                    );
                }
                if let Some(pct) = stability {
                    painter.text(
                        pos2(edge - 13., r.center().y),
                        Align2::RIGHT_CENTER,
                        format!("{pct:.1}%"),
                        fonts::font(ui.ctx(), 13., fonts::LABEL),
                        color,
                    );
                }
                painter.text(
                    pos2(edge, r.center().y),
                    Align2::LEFT_CENTER,
                    format!("{value:.2} {}", UNITS[i]),
                    fonts::font(ui.ctx(), 14., fonts::HEADING),
                    p.text,
                );
                if let Some(old) = old {
                    let percent = (value / old - 1.) * 100.;
                    painter.text(
                        r.right_center() - vec2(if wide { 108. } else { 79. }, 0.),
                        Align2::RIGHT_CENTER,
                        format!("{old:.2}"),
                        fonts::font(ui.ctx(), 13., fonts::REGULAR),
                        p.muted,
                    );
                    painter.text(
                        r.right_center(),
                        Align2::RIGHT_CENTER,
                        format!("{percent:+.1}%"),
                        fonts::font(ui.ctx(), 13., fonts::LABEL),
                        if percent >= 0. { p.accent } else { p.warning },
                    );
                }
                resp.on_hover_ui(|ui| {
                    ui.label(session::description(i, run.preset));
                    ui.label(format!("Reference  {} {}", BASE[i], UNITS[i]));
                    if repeated {
                        for (n, pass) in run.passes.iter().enumerate() {
                            if let Some(v) = pass[i] {
                                ui.label(format!("Pass {}   {v:.2} {}", n + 1, UNITS[i]));
                            }
                        }
                    }
                });
            }
        }
        ui.add_space(10.);
        if repeated {
            ui.colored_label(p.muted,"Consistency is the slowest rate divided by the fastest. Hover a row for each pass.");
            ui.collapsing("All passes", |ui| {
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    egui::Grid::new("pass-details")
                        .striped(true)
                        .show(ui, |ui| {
                            ui.label("Test");
                            for n in 1..=run.passes.len() {
                                ui.label(format!("Pass {n}"));
                            }
                            ui.label("Unit");
                            ui.end_row();
                            for (i, &unit) in UNITS.iter().enumerate() {
                                if !run.selected[i] {
                                    continue;
                                }
                                ui.label(session::name(i));
                                for pass in &run.passes {
                                    ui.label(pass[i].map_or_else(
                                        || "Failed".to_owned(),
                                        |v| format!("{v:.2}"),
                                    ));
                                }
                                ui.label(unit);
                                ui.end_row();
                            }
                        });
                });
            });
        }
        ui.colored_label(p.muted,"Higher is better. A system score needs all ten tests. Compare runs with the same GPU preset and pass count.");
        ui.collapsing("How scores work",|ui| {
            ui.label("BenchWiz divides each median rate by its reference, marked at the center of the bar. It takes the geometric mean within each component, then the geometric mean of those four ratios × 1,000. Each component has equal weight. The references define a fixed scale.");
            for (i,v) in BASE.iter().enumerate() { ui.label(format!("{}   ·   {v} {}",session::name(i),UNITS[i])); }
        });
    }
}
