use super::*;
use crate::desktop::extended;

impl Lab {
    fn overview(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        let load = self.system.idle_usage(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            heading(ui, "System benchmark", 22.);
            ui.add_space(8.);
            ui.colored_label(
                p.muted,
                format!(
                    "27 tests   ·   7 graphics runs   ·   ~{} min",
                    (if self.preset == Preset::Extreme { 4 } else { 3 }) * self.passes()
                ),
            );
        });
        ui.add_space(8.);
        card(ui, None, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if ui.add(Button::primary(Icon::Play, "Run all 27"))
                    .on_hover_text("Run 10 standard and 17 advanced tests. Unsupported tests are skipped. Escape cancels.")
                    .clicked() {
                    self.run_combined();
                }
                if ui.add(Button::secondary(Icon::Test, "Standard 10"))
                    .on_hover_text("Run CPU, memory, storage and three OpenGL scenes.")
                    .clicked() {
                    self.start([true; 10]);
                }
                if ui.add(Button::secondary(Icon::Settings, "Customize"))
                    .on_hover_text("Choose individual standard tests")
                    .clicked() {
                    self.page = Page::Customize;
                }
                if ui.max_rect().width() > 660. {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(value) = load {
                            let color = if value >= 25. {p.warning} else {p.accent};
                            ui.colored_label(color, format!("CPU load   {value:.0}%"));
                            ui.add(egui::ProgressBar::new(value / 100.).fill(color).desired_width(115.).desired_height(7.));
                        } else {
                            ui.colored_label(p.muted, "Reading CPU load…");
                        }
                    });
                }
            });
            ui.add_space(8.);
            ui.separator();
            ui.add_space(6.);
            self.settings(ui);
            ui.add_space(4.);
            ui.colored_label(p.muted, "The preset controls the three OpenGL scenes. The four advanced graphics tests always render at 1440p.");
            if let Some(value) = load
                && value >= 25.
            {
                ui.colored_label(
                    p.warning,
                    format!(
                        "CPU load is {value:.0}%. Close busy apps for more consistent results."
                    ),
                );
            }
        });
    }

    pub(super) fn dashboard(&mut self, ui: &mut Ui) {
        self.overview(ui);
        ui.add_space(10.);
        heading(ui, "Standard tests", 19.);
        ui.add_space(8.);
        let columns = if ui.available_width() >= 890. { 4 } else { 2 };
        let p = wiz_ui::palette(ui.ctx());
        for row in ORDER.chunks(columns) {
            ui.columns(columns, |cols| {
                for (&g, ui) in row.iter().zip(cols) {
                    card(ui, None, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let icon = [Icon::Bolt, Icon::Grid, Icon::Drive, Icon::Display][g];
                            wiz_ui::icons::show(ui, icon, 20., p.accent);
                            heading(ui, GROUPS[g], 16.);
                        });
                        ui.add_space(3.);
                        let spec = match g {
                            0 => self
                                .system
                                .cpu
                                .replace("(R)", "")
                                .replace("(TM)", "")
                                .replace(" Processor", ""),
                            1 => format!("{} GiB installed", self.system.ram),
                            2 => "System temp folder".into(),
                            _ => self.system.gpu.replace("/PCIe/SSE2", ""),
                        };
                        let detail = match g {
                            0 => format!("{} threads   ·   3 tests", self.system.threads),
                            1 => "Bandwidth & random access".into(),
                            2 => "Synced write & cached read".into(),
                            _ => format!(
                                "{}   ·   3 × {} s",
                                self.preset.label(),
                                self.preset.seconds()
                            ),
                        };
                        ui.add(egui::Label::new(&spec).truncate())
                            .on_hover_text(&spec);
                        ui.add(
                            egui::Label::new(RichText::new(&detail).color(p.muted).size(12.5))
                                .truncate(),
                        )
                        .on_hover_text(&detail);
                        ui.add_space(4.);
                        let label = format!("Run {} tests", GROUPS[g]);
                        if ui
                            .add(Button::secondary(Icon::Play, &label))
                            .on_hover_text(
                                TESTS[g]
                                    .iter()
                                    .map(|&i| session::name(i))
                                    .collect::<Vec<_>>()
                                    .join("  ·  "),
                            )
                            .clicked()
                        {
                            self.start(session::group_tests(g));
                        }
                    });
                }
            });
            if columns == 2 {
                ui.add_space(4.);
            }
        }
        ui.add_space(9.);
        ui.horizontal(|ui| {
            heading(ui, "Advanced tests", 19.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(Button::quiet(Icon::ChevronRight, "Choose tests"))
                    .clicked()
                {
                    self.open_picker();
                }
            });
        });
        ui.add_space(6.);
        for row in [0, 1, 2, 3].chunks(columns) {
            ui.columns(columns, |cols| {
                for (&g, ui) in row.iter().zip(cols) {
                    card(ui, None, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let icon = [Icon::Image, Icon::Bolt, Icon::Video, Icon::Application][g];
                            wiz_ui::icons::show(ui, icon, 20., p.accent);
                            heading(ui, extended::GROUPS[g], 15.);
                        });
                        ui.add_space(3.);
                        for line in [
                            ["DirectX 12 & Vulkan", "Ray tracing & mesh shaders"],
                            ["GPU compute & VRAM", "Memory latency & upload"],
                            ["Tensor cores & inference", "H.264 encode & decode"],
                            ["Compression, audio & cache", "Random writes & local TCP"],
                        ][g]
                        {
                            ui.add(
                                egui::Label::new(RichText::new(line).size(13.).color(p.muted))
                                    .truncate(),
                            )
                            .on_hover_text(line);
                        }
                        ui.add_space(4.);
                        let tests: Vec<_> = extended::TESTS
                            .iter()
                            .copied()
                            .filter(|t| t.spec().group == g)
                            .collect();
                        let label = [
                            "Run rendering",
                            "Run compute",
                            "Run AI & video",
                            "Run system",
                        ][g];
                        if ui
                            .add(Button::secondary(Icon::Play, label))
                            .on_hover_text(
                                tests
                                    .iter()
                                    .map(|t| t.spec().name)
                                    .collect::<Vec<_>>()
                                    .join("  ·  "),
                            )
                            .clicked()
                        {
                            self.begin_extended(tests);
                        }
                    });
                }
            });
            if columns == 2 {
                ui.add_space(4.);
            }
        }
        ui.add_space(9.);
        ui.horizontal(|ui| {
            heading(ui, "Recent runs", 19.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(Button::quiet(Icon::Recent, "Advanced history"))
                    .clicked()
                {
                    self.open_history(true);
                }
                if ui
                    .add(Button::quiet(Icon::Recent, "Standard history"))
                    .clicked()
                {
                    self.open_history(false);
                }
            });
        });
        ui.add_space(6.);
        self.recent_runs(ui);
    }

    pub(super) fn customize(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        let count = self.selected.iter().filter(|v| **v).count();
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::icon(Icon::Back, "Back")).clicked() {
                self.page = Page::Home;
            }
            heading(ui, "Custom standard tests", 23.);
            if ui.add(Button::quiet(Icon::Check, "All")).clicked() {
                self.selected.fill(true);
            }
            if ui.add(Button::quiet(Icon::Close, "Clear")).clicked() {
                self.selected.fill(false);
            }
            if ui
                .add_enabled(
                    count > 0,
                    Button::primary(Icon::Play, &format!("Run selected ({count})")),
                )
                .clicked()
            {
                self.start(self.selected);
            }
        });
        ui.add_space(4.);
        self.settings(ui);
        ui.colored_label(p.muted,"Select all ten tests to earn a system score. Each complete component gets its own score.");
        ui.add_space(11.);
        for g in ORDER {
            card(ui, None, |ui| {
                ui.horizontal(|ui| {
                    let mut group = TESTS[g].iter().all(|i| self.selected[*i]);
                    if wiz_ui::checkbox(ui, &mut group, GROUPS[g]).changed() {
                        for i in TESTS[g] {
                            self.selected[*i] = group;
                        }
                    }
                    if g == 3 {
                        ui.colored_label(
                            tint(ui, g),
                            format!(
                                "{}   /   {} measured seconds per scene",
                                self.preset.label(),
                                self.preset.seconds()
                            ),
                        );
                    }
                });
                ui.separator();
                for &i in TESTS[g] {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.allocate_ui(vec2(196., 25.), |ui| {
                                ui.set_min_width(196.);
                                wiz_ui::checkbox(ui, &mut self.selected[i], session::name(i));
                            });
                            ui.colored_label(p.muted, session::description(i, self.preset));
                        });
                    });
                }
            });
        }
    }
}
