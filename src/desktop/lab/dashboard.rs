use super::*;
use eframe::egui::{Image, Sense, StrokeKind, UiBuilder, Vec2, WidgetInfo, WidgetType};

impl Lab {
    fn banner(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let compact = w < 830.;
        let height = (w * 0.235).clamp(207., 284.);
        let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
        let texture = self.hero.get_or_insert_with(|| {
            let image = image::load_from_memory(include_bytes!("../../../assets/processor.png"))
                .expect("embedded benchmark art");
            let limit = ui.ctx().input(|input| input.max_texture_side) as u32;
            let image = if image.width().max(image.height()) > limit {
                image.thumbnail(limit, limit)
            } else {
                image
            }
            .into_rgba8();
            ui.ctx().load_texture(
                "processor",
                egui::ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                ),
                egui::TextureOptions::LINEAR,
            )
        });
        let aspect = w / height / texture.aspect_ratio();
        let uv =
            Rect::from_center_size(pos2(0.5, 0.5), vec2(aspect.min(1.), (1. / aspect).min(1.)));
        Image::new(&*texture)
            .uv(uv)
            .corner_radius(14)
            .paint_at(ui, rect);
        if compact {
            ui.painter()
                .rect_filled(rect, 14, Color32::from_black_alpha(95));
        }
        let offset = if compact { 20. } else { 32. };
        let origin = rect.left_center() + vec2(offset, 0.);
        let green = Color32::from_rgb(183, 246, 116);
        let painter = ui.painter();
        let text = |y, txt: &str, size, weight, color| {
            painter.text(
                origin + vec2(0., y),
                Align2::LEFT_CENTER,
                txt,
                fonts::font(ui.ctx(), size, weight),
                color,
            );
        };
        let extreme = self.preset == Preset::Extreme;
        text(
            -72.,
            if extreme {
                "BENCHWIZ   /   4K EXTREME"
            } else {
                "BENCHWIZ   /   HARDWARE SUITE"
            },
            11.5,
            fonts::BRAND,
            green,
        );
        text(
            -34.,
            "Full system benchmark",
            if compact { 28. } else { (w * 0.034).min(42.) },
            fonts::BRAND,
            Color32::WHITE,
        );
        text(
            5.,
            &format!(
                "27 tests    ·    7 graphics runs    ·    ~{} min",
                (if extreme { 4 } else { 3 }) * self.passes()
            ),
            if compact { 13. } else { 15. },
            fonts::REGULAR,
            Color32::from_rgb(210, 223, 215),
        );
        let at = origin + vec2(0., 36.);
        if action(
            ui,
            Rect::from_min_size(at, vec2(166., 43.)),
            Icon::Play,
            "Run all 27",
            green,
            Color32::from_rgb(18, 34, 20),
        )
        .on_hover_text(
            "Run 10 standard and 17 advanced tests. Advanced graphics use fixed 1440p. Missing features are skipped. Escape cancels.",
        )
        .clicked()
        {
            self.run_combined();
        }
        if action(
            ui,
            Rect::from_min_size(at + vec2(178., 0.), vec2(146., 43.)),
            Icon::Settings,
            "Customize",
            Color32::from_rgb(37, 49, 44),
            Color32::WHITE,
        )
        .clicked()
        {
            self.page = Page::Customize;
        }
        if action(
            ui,
            Rect::from_min_size(at + vec2(336., 0.), vec2(155., 43.)),
            Icon::Scan,
            "Standard 10",
            Color32::from_rgb(37, 49, 44),
            Color32::WHITE,
        )
        .on_hover_text("Run just the original CPU, memory, storage and OpenGL suite for a standard system score.")
        .clicked()
        {
            self.start([true; 10]);
        }
    }

    pub(super) fn dashboard(&mut self, ui: &mut Ui) {
        self.banner(ui);
        ui.add_space(9.);
        self.settings(ui);
        ui.add_space(9.);
        ui.horizontal(|ui| {
            heading(ui, "Component tests", 20.);
            if let Some(load) = self.system.idle_usage(ui.ctx()) {
                let p = wiz_ui::palette(ui.ctx());
                let (message, color) = if load >= 25. {
                    (
                        format!("CPU {load:.0}%   ·   Close busy apps before testing"),
                        p.warning,
                    )
                } else {
                    (format!("CPU {load:.0}%   ·   Ready to test"), p.muted)
                };
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(message).size(12.5).color(color));
                    wiz_ui::icons::show(ui, Icon::Scan, 15., color);
                });
            }
        });
        ui.add_space(6.);
        let columns = if ui.available_width() >= 890. { 4 } else { 2 };
        let gap = 14.;
        let width = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
        for row in ORDER.chunks(columns) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &g in row {
                    ui.push_id(g, |ui| {
                        let p = wiz_ui::palette(ui.ctx());
                        let color = tint(ui, g);
                        let (r, _) = ui.allocate_exact_size(vec2(width, 176.), Sense::hover());
                        let painter = ui.painter();
                        painter.rect(
                            r,
                            12,
                            p.panel,
                            Stroke::new(1.0_f32, p.line),
                            StrokeKind::Inside,
                        );
                        let at = r.min + vec2(17., 17.);
                        component(ui, Rect::from_min_size(at, Vec2::splat(30.)), g, color);
                        painter.text(
                            at + vec2(42., 15.),
                            Align2::LEFT_CENTER,
                            GROUPS[g],
                            fonts::font(ui.ctx(), 20., fonts::HEADING),
                            p.text,
                        );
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
                            _ if self.preset == Preset::Extreme => {
                                format!("4K Extreme   ·   3 × {} s", self.preset.seconds())
                            }
                            _ => {
                                let [w, h] = self.preset.resolution();
                                format!("3 scenes   ·   {w} × {h}")
                            }
                        };
                        let mut body = ui.new_child(
                            UiBuilder::new()
                                .max_rect(Rect::from_min_size(
                                    at + vec2(0., 43.),
                                    vec2(width - 34., 53.),
                                ))
                                .layout(Layout::top_down(Align::Min)),
                        );
                        body.add(
                            egui::Label::new(
                                fonts::weight(ui.ctx(), &spec, fonts::LABEL).size(14.),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&spec);
                        body.add(
                            egui::Label::new(RichText::new(detail).color(p.muted).size(13.))
                                .truncate(),
                        );
                        let rect = Rect::from_min_size(at + vec2(0., 107.), vec2(width - 34., 36.));
                        let label = format!("Run {} tests", GROUPS[g]);
                        if action(ui, rect, Icon::Play, &label, p.surface, color)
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
                ui.add_space(5.);
            }
        }
        ui.add_space(14.);
        ui.horizontal(|ui| {
            heading(ui, "Recent runs", 20.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(Button::quiet(Icon::ChevronRight, "View history"))
                    .clicked()
                {
                    self.page = Page::History;
                }
            });
        });
        if self.board.runs.is_empty() {
            let p = wiz_ui::palette(ui.ctx());
            card(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    wiz_ui::icons::show(ui, Icon::Recent, 22., p.muted);
                    ui.add_space(4.);
                    ui.colored_label(p.muted, "Your first result will appear here.");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(Button::quiet(Icon::Open, "Import run")).clicked() {
                            self.import();
                        }
                    });
                });
            });
        } else {
            for i in 0..self.board.runs.len().min(3) {
                self.run_row(ui, i, None);
            }
        }
    }

    pub(super) fn customize(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        let count = self.selected.iter().filter(|v| **v).count();
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::icon(Icon::Back, "Back")).clicked() {
                self.page = Page::Home;
            }
            heading(ui, "Custom benchmark", 23.);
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
            card(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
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

fn action(
    ui: &mut Ui,
    rect: Rect,
    icon: Icon,
    label: &str,
    bg: Color32,
    ink: Color32,
) -> egui::Response {
    let resp = ui
        .interact(rect, ui.id().with(label), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    let painter = ui.painter();
    let fill = if resp.is_pointer_button_down_on() {
        bg.gamma_multiply(0.8)
    } else if resp.hovered() {
        bg.lerp_to_gamma(ink, 0.12)
    } else {
        bg
    };
    painter.rect_filled(rect, 8, fill);
    if resp.has_focus() {
        painter.rect_stroke(
            rect.expand(2.),
            9,
            Stroke::new(1.5_f32, ink),
            StrokeKind::Outside,
        );
    }
    let text = painter.layout_no_wrap(
        label.to_string(),
        fonts::font(
            ui.ctx(),
            if rect.height() > 40. { 15. } else { 13.5 },
            fonts::HEADING,
        ),
        ink,
    );
    let at = rect.center() - vec2((text.size().x + 25.) / 2., 0.);
    wiz_ui::icons::paint(
        painter,
        Rect::from_center_size(at + vec2(8., 0.), Vec2::splat(17.)),
        icon,
        ink,
        ink,
    );
    painter.galley(at + vec2(25., -text.size().y / 2.), text, ink);
    resp
}

fn component(ui: &Ui, r: Rect, g: usize, color: Color32) {
    let p = ui.painter();
    let stroke = Stroke::new(1.8_f32, color);
    let point = |x, y| r.min + vec2(x, y);
    let frame = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_min_size(point(x, y), vec2(w, h)),
            2,
            stroke,
            StrokeKind::Middle,
        );
    };
    let line = |a, b| {
        p.line_segment([a, b], stroke);
    };
    match g {
        0 => {
            frame(5., 5., 20., 20.);
            frame(10., 10., 10., 10.);
            for t in [9., 15., 21.] {
                for s in [0., 25.] {
                    line(point(s, t), point(s + 5., t));
                    line(point(t, s), point(t, s + 5.));
                }
            }
        }
        1 => {
            frame(1., 7., 28., 14.);
            for x in [5., 11., 17., 23.] {
                line(point(x, 12.), point(x, 16.));
                line(point(x, 22.), point(x, 24.));
            }
        }
        2 => {
            frame(3., 3., 24., 24.);
            line(point(4., 18.), point(26., 18.));
            line(point(8., 22.5), point(10., 22.5));
            line(point(15., 22.5), point(22., 22.5));
        }
        _ => {
            frame(1., 6., 28., 17.);
            for x in [9., 21.] {
                p.circle_stroke(point(x, 14.5), 4.3, stroke);
            }
            line(point(5., 26.), point(17., 26.));
        }
    }
}
