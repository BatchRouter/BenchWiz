use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::report::{Benchmark, Report, display_time};
use wiz_ui::Icon;

use super::{card, heading};

pub fn show(ui: &mut Ui, report: Option<&Report>, running: bool) {
    heading(ui, "Results", 24.0);
    let palette = wiz_ui::palette(ui.ctx());
    let Some(report) = report else {
        ui.add_space(12.0);
        card(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                wiz_ui::icons::paint(ui.painter(), rect, Icon::Table, palette.muted, palette.accent);
                ui.label(if running { "Waiting for samples" } else { "No results yet" });
            });
            ui.label(egui::RichText::new("Completed benchmarks show timing distributions, summary statistics and raw sample export.").color(palette.muted));
        });
        return;
    };

    let context = if running {
        "Last completed run · "
    } else {
        ""
    };
    ui.label(
        egui::RichText::new(format!(
            "{context}{} trials per benchmark · {} warmup rounds",
            report.repeat, report.warmup
        ))
        .color(palette.muted),
    );
    ui.add_space(8.0);
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        heading(ui, "Elapsed time distribution", 17.0);
        ui.label(
            egui::RichText::new(
                "Dots show trials. Vertical marks show medians. Shorter is faster.",
            )
            .color(palette.muted),
        );
        let maximum = report
            .benchmarks
            .iter()
            .map(|bench| bench.statistics.max_ns)
            .max()
            .unwrap_or(1)
            .max(1) as f64;
        for (index, bench) in report.benchmarks.iter().enumerate() {
            distribution(ui, index, bench, maximum);
        }
        chart_axis(ui, maximum);
    });

    for (index, bench) in report.benchmarks.iter().enumerate() {
        ui.add_space(4.0);
        card(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let stats = &bench.statistics;
            ui.label(
                egui::RichText::new(format!("{}  {}", index + 1, bench.label))
                    .monospace()
                    .color(palette.text),
            );
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                metric(ui, "Median", display_time(stats.median_ns));
                metric(ui, "MAD", display_time(stats.mad_ns));
                metric(ui, "p95", display_time(stats.p95_ns as f64));
                metric(
                    ui,
                    "Range",
                    format!(
                        "{} – {}",
                        display_time(stats.min_ns as f64),
                        display_time(stats.max_ns as f64)
                    ),
                );
            });
            if let Some(ratio) = bench.relative_to_first {
                ui.label(
                    egui::RichText::new(format!("{ratio:.3}× baseline median"))
                        .color(palette.accent),
                );
            }
            if let Some(rate) = bench.median_mib_per_second() {
                ui.label(
                    egui::RichText::new(format!("{rate:.2} MiB/s at the median"))
                        .color(palette.accent),
                );
            }
        });
    }
}

fn metric(ui: &mut Ui, title: &'static str, value: String) {
    ui.vertical(|ui| {
        ui.set_min_width(90.0);
        ui.label(
            egui::RichText::new(title)
                .small()
                .color(wiz_ui::palette(ui.ctx()).muted),
        );
        ui.label(wiz_ui::fonts::weight(ui.ctx(), value, wiz_ui::fonts::LABEL));
    });
}

fn distribution(ui: &mut Ui, index: usize, bench: &Benchmark, maximum: f64) {
    let palette = wiz_ui::palette(ui.ctx());
    let (outer, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    if !ui.is_rect_visible(outer) {
        return;
    }
    let plot = plot_rect(outer);
    let painter = ui.painter();
    painter.text(
        outer.left_center(),
        Align2::LEFT_CENTER,
        format!("{}", index + 1),
        FontId::monospace(12.0),
        palette.text,
    );
    painter.rect_filled(plot, 4, palette.bg);
    for step in 0..=4 {
        let x = egui::lerp(plot.x_range(), step as f32 / 4.0);
        painter.vline(x, plot.y_range(), Stroke::new(1.0_f32, palette.line));
    }
    let position = |sample: f64, index: usize| {
        pos2(
            egui::lerp(plot.x_range(), (sample / maximum) as f32),
            plot.center().y + (index % 7) as f32 * 2.4 - 7.2,
        )
    };

    let nearest = response.hover_pos().and_then(|pointer| {
        bench
            .samples_ns
            .iter()
            .enumerate()
            .map(|(index, &sample)| (index, position(sample as f64, index).distance_sq(pointer)))
            .min_by(|left, right| left.1.total_cmp(&right.1))
            .filter(|&(_, distance)| distance < 100.0)
            .map(|(index, _)| index)
    });
    let point_color = palette.accent.gamma_multiply(0.65);
    for (trial, &sample) in bench.samples_ns.iter().enumerate() {
        let center = position(sample as f64, trial);
        if nearest == Some(trial) {
            painter.circle_filled(center, 3.8, palette.text);
        } else {
            painter.circle_filled(center, 2.2, point_color);
        }
    }
    let median = position(bench.statistics.median_ns, 0).x;
    painter.vline(
        median,
        plot.y_range().shrink(3.0),
        Stroke::new(1.6_f32, palette.text),
    );
    if let Some(trial) = nearest {
        response.on_hover_text(format!(
            "{} · Trial {} · {}",
            bench.label,
            trial + 1,
            display_time(bench.samples_ns[trial] as f64)
        ));
    } else {
        response.on_hover_text(bench.label.as_str());
    }
}

fn chart_axis(ui: &mut Ui, maximum: f64) {
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let plot = plot_rect(outer);
    let color = wiz_ui::palette(ui.ctx()).muted;
    for (fraction, alignment) in [
        (0.0, Align2::LEFT_CENTER),
        (0.5, Align2::CENTER_CENTER),
        (1.0, Align2::RIGHT_CENTER),
    ] {
        let x = egui::lerp(plot.x_range(), fraction);
        ui.painter().text(
            pos2(x, outer.center().y),
            alignment,
            display_time(maximum * fraction as f64),
            FontId::monospace(11.0),
            color,
        );
    }
}

fn plot_rect(outer: Rect) -> Rect {
    Rect::from_min_max(
        outer.left_top() + vec2(25.0, 0.0),
        Pos2::new(outer.right() - 3.0, outer.bottom()),
    )
}
