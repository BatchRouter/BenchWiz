use super::*;

fn frame(width: f32) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 780.))),
        ..Default::default()
    }
}

#[test]
fn hardware_navigation_and_actions_fit_compact_and_wide_windows() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    wiz_ui::configure_product_local(&ctx, PRODUCT);
    let mut lab = Lab {
        selected: [true; 10],
        preset: Preset::Extreme,
        ..Lab::default()
    };
    for width in [
        590., 620., 760., 880., 919., 920., 944., 1000., 1130., 1300.,
    ] {
        let _ = ctx.run_ui(frame(width), |ui| lab.draw(ui));
        let out = ctx.run_ui(frame(width), |ui| lab.draw(ui));
        let tree = out.platform_output.accesskit_update.expect("accessibility");
        let mut controls = vec![];
        for label in [
            "Benchmarks",
            "Advanced",
            "History",
            "Leaderboard",
            "Tools",
            "Customize",
            "Extreme",
            "4K",
            "Standard 10",
            "Run all 27",
            "Run CPU tests",
            "Run GPU tests",
            "Run Memory tests",
            "Run Storage tests",
        ] {
            let b = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(label))
                .and_then(|(_, n)| n.bounds())
                .unwrap_or_else(|| panic!("missing {label} at {width}"));
            assert!(
                b.x0 >= 0. && b.x1 <= f64::from(width),
                "{label} at {width}: {b:?}"
            );
            let r = Rect::from_min_max(
                pos2(b.x0 as f32, b.y0 as f32),
                pos2(b.x1 as f32, b.y1 as f32),
            );
            for prev in &controls {
                assert!(
                    !r.intersects(*prev),
                    "overlap at {width}: {r:?} with {prev:?}"
                );
            }
            controls.push(r);
        }
    }
}

#[test]
fn advanced_picker_fits_compact_and_wide_windows() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    wiz_ui::configure_product_local(&ctx, PRODUCT);
    let mut lab = Lab {
        page: Page::Advanced,
        ..Lab::default()
    };
    for width in [590., 945., 970., 1130., 1300.] {
        let _ = ctx.run_ui(frame(width), |ui| lab.draw(ui));
        let out = ctx.run_ui(frame(width), |ui| lab.draw(ui));
        let tree = out.platform_output.accesskit_update.unwrap();
        for label in [
            "Run selected (17)",
            "Run all 27",
            "Clear",
            "All",
            "Run DirectX 12",
            "Run Vulkan",
        ] {
            let bounds = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(label))
                .and_then(|(_, n)| n.bounds())
                .unwrap_or_else(|| panic!("missing {label} at {width}"));
            assert!(
                bounds.x0 >= 0. && bounds.x1 <= f64::from(width),
                "{label} at {width}: {bounds:?}"
            );
        }
    }
}

#[test]
fn narrow_pass_selectors_are_a_single_row_at_minimum_height() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    wiz_ui::configure_product_local(&ctx, PRODUCT);
    for page in [Page::Home, Page::Customize, Page::Advanced, Page::Ranking] {
        let mut lab = Lab {
            page,
            ..Lab::default()
        };
        for width in [590., 645., 690., 720., 780., 920., 1130.] {
            let mut input = frame(width);
            input.screen_rect.as_mut().unwrap().max.y = 460.;
            let _ = ctx.run_ui(input.clone(), |ui| lab.draw(ui));
            let out = ctx.run_ui(input, |ui| lab.draw(ui));
            let nodes = out.platform_output.accesskit_update.unwrap().nodes;
            let bounds = ["1", "3", "5"].map(|name| {
                nodes
                    .iter()
                    .find(|(_, n)| n.label() == Some(name))
                    .and_then(|(_, n)| n.bounds())
                    .unwrap_or_else(|| panic!("{page:?} missing {name} at {width}"))
            });
            for b in bounds {
                assert!(
                    b.y0 == bounds[0].y0 && b.y1 <= 460. && b.x1 <= f64::from(width),
                    "{page:?} at {width} {bounds:?}"
                );
            }
        }
    }
}

#[test]
fn no_gl_or_empty_requests_never_start_or_save_fake_scores() {
    let mut lab = Lab::default();
    lab.start([false; 10]);
    assert!(lab.session.is_none());
    lab.start([true; 10]);
    assert!(lab.session.is_none());
    assert!(matches!(lab.notice, Some((true, _))));
    assert!(lab.board.runs.is_empty());
}

#[test]
fn custom_controls_navigate_without_starting_hardware() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    wiz_ui::configure_product_local(&ctx, PRODUCT);
    let mut lab = Lab::default();
    let _ = ctx.run_ui(frame(1130.), |ui| lab.draw(ui));
    let out = ctx.run_ui(frame(1130.), |ui| lab.draw(ui));
    let rect = out
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes
        .into_iter()
        .find(|(_, n)| n.label() == Some("Customize"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    let pos = pos2(
        (rect.x0 + rect.x1) as f32 / 2.,
        (rect.y0 + rect.y1) as f32 / 2.,
    );
    for pressed in [true, false] {
        let mut input = frame(1130.);
        input.events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ];
        let _ = ctx.run_ui(input, |ui| lab.draw(ui));
    }
    assert_eq!(lab.page, Page::Customize);
    assert!(lab.session.is_none());
}

#[test]
fn individual_report_summary_shows_rates_and_excludes_mismatched_comparisons() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    wiz_ui::configure_product_local(&ctx, PRODUCT);
    let mut lab = Lab::default();
    let chosen = std::array::from_fn(|i| i == 8);
    let passes = [30., 35., 34.].map(|v| chosen.map(|on| on.then_some(v)));
    let run = Run::new(
        "Example".into(),
        "CPU".into(),
        "GPU".into(),
        32,
        Preset::Ultra,
        chosen,
        passes.to_vec(),
    );
    let mut other = run.clone();
    other.preset = Preset::Extreme;
    assert_eq!(other.preset.resolution(), run.preset.resolution());
    assert!(!comparable(&other, &run));
    other.preset = Preset::Hd;
    assert!(!comparable(&other, &run));
    other.preset = run.preset;
    other.passes.truncate(1);
    assert!(!comparable(&other, &run));
    lab.show_run(run);
    for w in [590., 1130.] {
        let _ = ctx.run_ui(frame(w), |ui| lab.draw(ui));
        let output = ctx.run_ui(frame(w), |ui| lab.draw(ui));
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        for label in [
            "Median",
            "Slowest",
            "Fastest",
            "Consistency",
            "34.00 FPS",
            "85.7%",
        ] {
            assert!(
                nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some(label) || n.value() == Some(label)),
                "missing {label}"
            );
        }
    }
}
