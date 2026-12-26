mod board;
mod engine;
mod gpu;
mod lab;
mod results;
mod session;

use std::ffi::OsString;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use eframe::egui::{self, Frame, Id, Key, Margin, Modifiers, Ui};
use wiz_ui::{Button, Header, Icon, Product, fonts};

use crate::progress::Progress;
use crate::{AppResult, Mode, Report, Sampling, command, file_io};

const PRODUCT: Product = Product::BenchWiz;
const STACKED_WIDTH: f32 = 880.0;
const START: egui::KeyboardShortcut = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
const EXPORT: egui::KeyboardShortcut = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::E);

pub fn run() -> Result<(), String> {
    let pixels: &[u8; 64 * 64 * 4] = include_bytes!("../../assets/benchwiz.rgba");
    wiz_ui::start::run(
        "BenchWiz",
        eframe::NativeOptions {
            viewport: wiz_ui::frameless(egui::ViewportBuilder::default())
                .with_icon(egui::IconData {
                    rgba: pixels.to_vec(),
                    width: 64,
                    height: 64,
                })
                .with_app_id("com.batchrouter.BenchWiz")
                .with_inner_size([1130.0, 780.0])
                .with_min_inner_size([590.0, 460.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            wiz_ui::configure_product(&creation.egui_ctx, PRODUCT);
            let mut desktop = Desktop::new();
            desktop.lab = lab::Lab::open(creation.gl.as_deref());
            Ok(Box::new(desktop))
        }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Command,
    Compare,
    Io,
}

impl View {
    fn tab(self) -> (&'static str, Icon) {
        match self {
            Self::Command => ("Command", Icon::Code),
            Self::Compare => ("Compare", Icon::Table),
            Self::Io => ("File I/O", Icon::Drive),
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Command => "Time a command",
            Self::Compare => "Compare commands",
            Self::Io => "Measure file I/O",
        }
    }
}

struct Desktop {
    lab: lab::Lab,
    view: View,
    command: Draft,
    comparison: Vec<Draft>,
    next_id: usize,
    directory: String,
    browsed_directory: Option<PathBuf>,
    sampling: Sampling,
    size_mib: u32,
    worker: Option<Worker>,
    report: Option<Report>,
    status: Status,
    closing: bool,
}

enum Status {
    Ready,
    Complete,
    Cancelled,
    Saved(PathBuf),
    Error(String),
}

struct Worker {
    progress: Arc<Progress>,
    total: usize,
    receiver: mpsc::Receiver<Outcome>,
}

enum Outcome {
    Complete(Report),
    Cancelled,
    Error(String),
}

impl Desktop {
    fn new() -> Self {
        Self {
            lab: lab::Lab::default(),
            view: View::Command,
            command: Draft::example(0, "--version"),
            comparison: vec![Draft::example(1, "--version"), Draft::example(2, "--help")],
            next_id: 3,
            directory: String::new(),
            browsed_directory: None,
            sampling: Sampling {
                warmup: 2,
                repeat: 10,
                json: false,
            },
            size_mib: 16,
            worker: None,
            report: None,
            status: Status::Ready,
            closing: false,
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let job = match self.view {
            View::Command => self.command.argv().map(|argv| Job::Commands(vec![argv])),
            View::Compare => self
                .comparison
                .iter()
                .enumerate()
                .map(|(index, draft)| {
                    draft
                        .argv()
                        .map_err(|error| format!("Command {}: {error}", index + 1))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Job::Commands),
            View::Io => {
                let directory = self.browsed_directory.clone().or_else(|| {
                    (!self.directory.is_empty()).then(|| PathBuf::from(&self.directory))
                });
                Ok(Job::Io(directory, self.size_mib))
            }
        };
        let job = match job {
            Ok(job) => job,
            Err(error) => {
                self.status = Status::Error(error);
                return;
            }
        };

        let progress = Arc::new(Progress::default());
        let sampling = self.sampling;
        let cases = match &job {
            Job::Commands(commands) => commands.len(),
            Job::Io(..) => 1,
        };
        let (sender, receiver) = mpsc::channel();
        let worker_progress = Arc::clone(&progress);
        let ctx = ctx.clone();
        let thread = std::thread::Builder::new()
            .name("benchwiz-measure".into())
            .spawn(move || {
                let report = job.measure(sampling, &worker_progress);
                let result = if worker_progress.cancelled() {
                    Outcome::Cancelled
                } else {
                    match report {
                        Ok(report) => Outcome::Complete(report),
                        Err(error) => Outcome::Error(error.to_string()),
                    }
                };
                let _ = sender.send(result);
                ctx.request_repaint();
            });
        match thread {
            Ok(_) => {
                self.worker = Some(Worker {
                    progress,
                    total: cases * (sampling.warmup + sampling.repeat) as usize,
                    receiver,
                });
                self.status = Status::Ready;
            }
            Err(error) => {
                self.status = Status::Error(format!("Could not start benchmark: {error}"))
            }
        }
    }

    fn update_job(&mut self, ctx: &egui::Context) {
        let Some(worker) = &self.worker else {
            return;
        };
        let outcome = match worker.receiver.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Disconnected) => Outcome::Error(
                "Benchmark worker exited before sending a result. Run again to retry.".into(),
            ),
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
        };
        self.worker = None;
        self.status = match outcome {
            Outcome::Complete(report) => {
                self.report = Some(report);
                Status::Complete
            }
            Outcome::Cancelled => Status::Cancelled,
            Outcome::Error(error) => Status::Error(error),
        };
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn export(&mut self) {
        let Some(report) = &self.report else {
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export benchmark report")
            .add_filter("JSON report", &["json"])
            .set_file_name("benchwiz-report.json")
            .save_file()
        else {
            return;
        };
        self.status = match save_report(&path, report) {
            Ok(()) => Status::Saved(path),
            Err(error) => Status::Error(format!("Could not export {}: {error}", path.display())),
        };
    }

    fn setup(&mut self, ui: &mut Ui) {
        let palette = wiz_ui::palette(ui.ctx());
        heading(ui, self.view.heading(), 24.0);
        ui.label(
            egui::RichText::new(match self.view {
                View::Command => "Measure an executable from launch to exit.",
                View::Compare => "Run each command once per round and rotate which goes first.",
                View::Io => "Write and sync a temporary file, then measure the immediate read. The read can use the filesystem cache.",
            })
            .color(palette.muted),
        );
        ui.add_space(12.0);

        ui.add_enabled_ui(self.worker.is_none(), |ui| {
            match self.view {
                View::Command => {
                    self.command.show(ui);
                }
                View::Compare => self.comparison_fields(ui),
                View::Io => self.io_fields(ui),
            }
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Warmups");
                ui.add(egui::DragValue::new(&mut self.sampling.warmup).range(0..=10_000))
                    .on_hover_text("Rounds excluded from the report");
                ui.label("Trials");
                ui.add(egui::DragValue::new(&mut self.sampling.repeat).range(1..=10_000))
                    .on_hover_text("Recorded rounds per benchmark");
            });
        });

        ui.add_space(12.0);
        if let Some(worker) = &self.worker {
            let stopping = worker.progress.cancelled();
            if ui
                .add_enabled(!stopping, Button::secondary(Icon::Stop, "Cancel benchmark"))
                .on_hover_text("Escape")
                .clicked()
            {
                worker.progress.cancel();
            }
        } else if ui
            .add(Button::primary(Icon::Play, "Run benchmark"))
            .on_hover_text(ui.ctx().format_shortcut(&START))
            .clicked()
        {
            self.start(ui.ctx());
        }
    }

    fn comparison_fields(&mut self, ui: &mut Ui) {
        let mut removed = None;
        let editable = self.comparison.len() > 2;
        for (index, draft) in self.comparison.iter_mut().enumerate() {
            ui.push_id(draft.id, |ui| {
                card(ui).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        label(
                            ui,
                            if index == 0 {
                                "Command 1 (baseline)".into()
                            } else {
                                format!("Command {}", index + 1)
                            },
                        );
                        if editable {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            Button::quiet(
                                                Icon::Close,
                                                &format!("Remove command {}", index + 1),
                                            )
                                            .icon_only(),
                                        )
                                        .clicked()
                                    {
                                        removed = Some(index);
                                    }
                                },
                            );
                        }
                    });
                    draft.show(ui);
                });
            });
        }
        if let Some(index) = removed {
            self.comparison.remove(index);
        }
        if ui
            .add(Button::secondary(Icon::Plus, "Add command"))
            .clicked()
        {
            self.comparison.push(Draft::empty(self.next_id));
            self.next_id += 1;
        }
    }

    fn io_fields(&mut self, ui: &mut Ui) {
        let palette = wiz_ui::palette(ui.ctx());
        label(ui, "Temporary file directory");
        if ui
            .add(
                wiz_ui::text_edit(ui, &mut self.directory)
                    .desired_width(ui.available_width())
                    .hint_text("System temporary directory"),
            )
            .on_hover_text("Temporary file directory. Leave blank for the OS default.")
            .changed()
        {
            self.browsed_directory = None;
        }
        if ui
            .add(Button::secondary(Icon::Folder, "Browse for folder"))
            .clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Select benchmark directory")
                .pick_folder()
        {
            self.directory = path.display().to_string();
            self.browsed_directory = Some(path);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            label(ui, "File size");
            ui.add(
                egui::DragValue::new(&mut self.size_mib)
                    .range(1..=256)
                    .suffix(" MiB"),
            )
            .on_hover_text("Temporary file size in MiB");
        });
        ui.label(
            egui::RichText::new("BenchWiz removes its temporary file after the run.")
                .color(palette.muted),
        );
    }

    fn status(&self, ui: &mut Ui) {
        let palette = wiz_ui::palette(ui.ctx());
        if let Some(worker) = &self.worker {
            let completed = worker.progress.completed();
            let text = if worker.progress.cancelled() {
                "Stopping the benchmark…".to_owned()
            } else if self.view == View::Io {
                format!("File I/O rounds · {completed} / {}", worker.total)
            } else {
                format!("Command runs · {completed} / {}", worker.total)
            };
            ui.add(
                egui::ProgressBar::new(completed as f32 / worker.total as f32)
                    .desired_width(ui.available_width())
                    .fill(palette.accent)
                    .text(text),
            );
        } else {
            let text = match &self.status {
                Status::Ready => "Ready to benchmark".into(),
                Status::Complete => "Benchmark complete".into(),
                Status::Cancelled => "Benchmark cancelled".into(),
                Status::Saved(path) => format!("Saved {}", path.display()),
                Status::Error(error) => {
                    ui.label(egui::RichText::new(error).color(ui.visuals().error_fg_color));
                    return;
                }
            };
            ui.label(egui::RichText::new(text).color(palette.muted));
        }
    }
}

impl eframe::App for Desktop {
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(gl) = gl {
            self.lab.gpu.destroy(gl);
        }
    }

    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(root);
    }
}

impl Desktop {
    fn draw(&mut self, root: &mut Ui) {
        if !self.lab.tools {
            self.lab.draw(root);
            return;
        }
        self.update_job(root.ctx());
        if let Some(worker) = &self.worker {
            if root.ctx().input(|input| input.viewport().close_requested()) {
                root.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.closing = true;
                worker.progress.cancel();
            }
            if root.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
                worker.progress.cancel();
            }
        } else if root.input_mut(|input| input.consume_shortcut(&START)) {
            self.start(root.ctx());
        }
        if self.worker.is_none()
            && self.report.is_some()
            && root.input_mut(|input| input.consume_shortcut(&EXPORT))
        {
            self.export();
        }

        let palette = wiz_ui::palette(root.ctx());
        Header::new(PRODUCT).window().show_inside(root, |bar| {
            bar.leading(|ui| {
                ui.add_enabled_ui(self.worker.is_none(), |ui| {
                    // Only icons where the names would reach the buttons on the right.
                    let names = ui.available_width() >= 470.0;
                    if ui
                        .add(Button::icon(Icon::Back, "Back to hardware benchmarks"))
                        .clicked()
                    {
                        self.lab.tools = false;
                    }
                    for view in [View::Command, View::Compare, View::Io] {
                        let (label, icon) = view.tab();
                        let tab = Button::tab(self.view == view, icon, label);
                        if ui.add(if names { tab } else { tab.icon_only() }).clicked() {
                            self.view = view;
                        }
                    }
                });
            });
            bar.trailing(|ui| {
                let mut export = Button::secondary(Icon::File, "Export JSON");
                if ui.available_width() < 130.0 {
                    export = export.icon_only();
                }
                if ui
                    .add_enabled(self.report.is_some() && self.worker.is_none(), export)
                    .on_hover_text(ui.ctx().format_shortcut(&EXPORT))
                    .clicked()
                {
                    self.export();
                }
            });
        });
        egui::Panel::bottom("run-status")
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(palette.panel)
                    .inner_margin(Margin::symmetric(20, 9)),
            )
            .show_inside(root, |ui| self.status(ui));

        let layout = Frame::new().fill(palette.bg).inner_margin(20);
        let stacked = root.available_width() < STACKED_WIDTH;
        if !stacked {
            egui::Panel::left("benchmark-setup")
                .exact_size(350.0)
                .resizable(false)
                .frame(layout.fill(palette.panel))
                .show_inside(root, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("setup-scroll")
                        .show(ui, |ui| self.setup(ui));
                });
        }
        egui::CentralPanel::default()
            .frame(layout)
            .show_inside(root, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("report-scroll")
                    .show(ui, |ui| {
                        if stacked {
                            self.setup(ui);
                            ui.add_space(16.0);
                            ui.separator();
                            ui.add_space(16.0);
                        }
                        results::show(ui, self.report.as_ref(), self.worker.is_some());
                    });
            });
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        if let Some(worker) = &self.worker {
            worker.progress.cancel();
        }
    }
}

struct Draft {
    id: usize,
    program: String,
    executable: Option<PathBuf>,
    arguments: Vec<String>,
}

impl Draft {
    fn empty(id: usize) -> Self {
        Self {
            id,
            program: String::new(),
            executable: None,
            arguments: Vec::new(),
        }
    }

    fn example(id: usize, argument: &str) -> Self {
        let mut draft = Self::empty(id);
        if let Ok(path) = std::env::current_exe() {
            draft.program = path.display().to_string();
            draft.executable = Some(path);
            draft.arguments.push(argument.to_owned());
        }
        draft
    }

    fn argv(&self) -> Result<Vec<OsString>, String> {
        if self.program.trim().is_empty() {
            return Err("Choose an executable or enter its name.".into());
        }
        let program = self.executable.as_ref().map_or_else(
            || OsString::from(&self.program),
            |path| path.as_os_str().to_owned(),
        );
        Ok(std::iter::once(program)
            .chain(self.arguments.iter().map(OsString::from))
            .collect())
    }

    fn show(&mut self, ui: &mut Ui) {
        label(ui, "Executable");
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 48.0).max(64.0);
            if ui
                .add(
                    wiz_ui::text_edit(ui, &mut self.program)
                        .id(Id::new(("executable", self.id)))
                        .desired_width(width)
                        .hint_text("Program name or path"),
                )
                .on_hover_text("Executable name or path. Enter paths without quotes.")
                .changed()
            {
                self.executable = None;
            }
            if ui
                .add(Button::secondary(Icon::Folder, "Browse for executable").icon_only())
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("Select executable")
                    .pick_file()
            {
                self.program = path.display().to_string();
                self.executable = Some(path);
            }
        });
        ui.add_space(5.0);
        label(ui, "Arguments");
        ui.label(
            egui::RichText::new("Enter one literal argument per field.")
                .color(wiz_ui::palette(ui.ctx()).muted),
        );
        let mut removed = None;
        for (index, value) in self.arguments.iter_mut().enumerate() {
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 48.0).max(64.0);
                    ui.add(
                        wiz_ui::text_edit(ui, value)
                            .desired_width(width)
                            .hint_text(format!("Argument {}", index + 1)),
                    )
                    .on_hover_text(format!("Argument {}", index + 1));
                    if ui
                        .add(
                            Button::quiet(Icon::Close, &format!("Remove argument {}", index + 1))
                                .icon_only(),
                        )
                        .clicked()
                    {
                        removed = Some(index);
                    }
                });
            });
        }
        if let Some(index) = removed {
            self.arguments.remove(index);
        }
        if ui.add(Button::quiet(Icon::Plus, "Add argument")).clicked() {
            self.arguments.push(String::new());
        }
    }
}

enum Job {
    Commands(Vec<Vec<OsString>>),
    Io(Option<PathBuf>, u32),
}

impl Job {
    fn measure(self, sampling: Sampling, progress: &Progress) -> AppResult<Report> {
        let (mode, benchmarks) = match self {
            Self::Commands(commands) => {
                let mode = if commands.len() == 1 {
                    Mode::Run
                } else {
                    Mode::Compare
                };
                let commands: Vec<_> = commands.iter().map(Vec::as_slice).collect();
                (mode, command::measure(&commands, sampling, Some(progress))?)
            }
            Self::Io(directory, size) => (
                Mode::Io,
                file_io::measure(directory.as_deref(), size, sampling, Some(progress))?,
            ),
        };
        Ok(Report::new(mode, sampling, benchmarks))
    }
}

fn save_report(path: &Path, report: &Report) -> AppResult<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut target = path.to_owned();
    let mut parent = parent.to_owned();
    // Write through a link, so the file it points to gets the report and the link stays.
    if let Ok(real) = std::fs::canonicalize(path) {
        parent = real.parent().unwrap_or(Path::new(".")).to_owned();
        target = real;
    }
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = tempfile::Builder::new();
    // A new report gets the usual permissions under the umask, not the private temporary ones.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    let mut staged = builder.tempfile_in(parent)?;
    {
        let mut output = BufWriter::new(staged.as_file_mut());
        serde_json::to_writer_pretty(&mut output, report)?;
        writeln!(output)?;
        output.flush()?;
    }
    #[cfg(unix)]
    if let Ok(old) = std::fs::metadata(&target) {
        staged.as_file().set_permissions(old.permissions())?;
    }
    staged.as_file().sync_all()?;
    staged.persist(target)?;
    Ok(())
}

fn heading(ui: &mut Ui, text: &str, size: f32) {
    ui.label(fonts::weight(ui.ctx(), text, fonts::HEADING).size(size));
}

fn label(ui: &mut Ui, text: impl Into<String>) {
    ui.label(fonts::weight(ui.ctx(), text.into(), fonts::LABEL));
}

fn card(ui: &Ui) -> Frame {
    let palette = wiz_ui::palette(ui.ctx());
    Frame::new()
        .fill(palette.panel)
        .stroke(egui::Stroke::new(1.0_f32, palette.line))
        .corner_radius(8)
        .inner_margin(14)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    /// The header's buttons stay apart at every width.
    #[test]
    fn header_buttons_stay_apart() {
        let ctx = egui::Context::default();
        wiz_ui::configure_product_local(&ctx, PRODUCT);
        let mut desktop = Desktop::new();
        desktop.lab.tools = true;
        for width in (590..=1300).step_by(5) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width as f32, 540.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| desktop.draw(ui));
            let buttons: Vec<egui::Rect> = ctx.viewport(|viewport| {
                let layers = viewport.prev_pass.widgets.layers();
                layers
                    .flat_map(|(_, widgets)| widgets)
                    .filter(|widget| {
                        widget.sense.senses_click()
                            && !widget.sense.senses_drag()
                            // The edges that resize the window are lower than any button.
                            && widget.rect.height() > 20.0
                            && widget.rect.bottom() < wiz_ui::header::HEIGHT
                    })
                    .map(|widget| widget.rect)
                    .collect()
            });
            assert!(buttons.len() >= 7, "{width}: {buttons:?}");
            for (index, a) in buttons.iter().enumerate() {
                for b in &buttons[index + 1..] {
                    let apart = !a.expand(0.9).intersects(b.expand(0.9));
                    assert!(apart, "{width}: {a:?} and {b:?}");
                }
            }
        }
    }

    #[test]
    fn run_controls_fit_compact_and_wide_windows() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        wiz_ui::configure_product_local(&ctx, PRODUCT);
        let mut desktop = Desktop::new();
        desktop.lab.tools = true;
        for width in [570.0, 620.0, 879.0, 880.0, 1130.0] {
            let frame = || egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 630.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run_ui(frame(), |ui| desktop.draw(ui));
            let output = ctx.run_ui(frame(), |ui| desktop.draw(ui));
            let tree = output
                .platform_output
                .accesskit_update
                .expect("accessibility tree");
            for label in [
                "Command",
                "Compare",
                "File I/O",
                "Export JSON",
                "Run benchmark",
            ] {
                let rect = tree
                    .nodes
                    .iter()
                    .find(|(_, node)| node.label() == Some(label))
                    .and_then(|(_, node)| node.bounds())
                    .unwrap_or_else(|| panic!("missing {label} at {width}"));
                assert!(
                    rect.x0 >= 0.0 && rect.x1 <= f64::from(width),
                    "{label} exceeds {width}: {rect:?}"
                );
            }
        }
    }

    #[test]
    fn file_job_updates_progress_and_exports_the_cli_schema() {
        let directory = tempfile::tempdir().unwrap();
        let progress = Progress::default();
        let mut sampling = Desktop::new().sampling;
        sampling.warmup = 1;
        sampling.repeat = 2;
        let report = Job::Io(Some(directory.path().to_owned()), 1)
            .measure(sampling, &progress)
            .unwrap();
        assert_eq!(progress.completed(), 3);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);

        let path = directory.path().join("report.json");
        std::fs::write(&path, "replace this").unwrap();
        save_report(&path, &report).unwrap();
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(report["schema_version"], 1);
        assert_eq!(report["mode"], "io");
        assert_eq!(
            report["benchmarks"][0]["samples_ns"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[cfg(unix)]
    #[test]
    fn export_keeps_links_and_permissions() {
        use std::fs;
        use std::os::unix::fs::{PermissionsExt, symlink};

        let directory = tempfile::tempdir().unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode();
        let report = Report::new(
            Mode::Run,
            Desktop::new().sampling,
            vec![crate::Benchmark::new("sample".into(), vec![1], None)],
        );
        let plain = directory.path().join("plain");
        fs::write(&plain, "").unwrap();
        let new = directory.path().join("new.json");
        save_report(&new, &report).unwrap();
        assert_eq!(mode(&new), mode(&plain));

        let shared = directory.path().join("shared.json");
        fs::write(&shared, "old").unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o664)).unwrap();
        let link = directory.path().join("link.json");
        symlink(&shared, &link).unwrap();
        save_report(&link, &report).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(mode(&shared) & 0o777, 0o664);
        assert_ne!(fs::read_to_string(&shared).unwrap(), "old");
    }

    #[cfg(windows)]
    #[test]
    fn cancel_also_ends_the_processes_the_child_started() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("pid");
        let script = format!(
            "$p = Start-Process powershell.exe -NoNewWindow -PassThru \
             -ArgumentList '-NoProfile','-Command','Start-Sleep 30'; \
             Set-Content -LiteralPath '{}' -Value $p.Id; Start-Sleep 30",
            file.display()
        );
        let command = ["powershell.exe", "-NoProfile", "-Command", &script]
            .into_iter()
            .map(OsString::from)
            .collect();
        let progress = Arc::new(Progress::default());
        let observer = Arc::clone(&progress);
        let join = std::thread::spawn(move || {
            let mut sampling = Desktop::new().sampling;
            sampling.warmup = 0;
            sampling.repeat = 1;
            Job::Commands(vec![command])
                .measure(sampling, &progress)
                .is_err()
        });
        // PowerShell starts twice, which takes a while on a new Windows machine.
        let until = Instant::now() + Duration::from_secs(90);
        let pid = loop {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            if text.ends_with('\n') {
                break text.trim().to_owned();
            }
            assert!(Instant::now() < until, "the grandchild never started");
            std::thread::sleep(Duration::from_millis(20));
        };
        observer.cancel();
        assert!(join.join().unwrap());
        let running = || {
            let output = std::process::Command::new("tasklist")
                .args(["/NH", "/FI", &format!("PID eq {pid}")])
                .output()
                .unwrap();
            String::from_utf8_lossy(&output.stdout).contains(&pid)
        };
        // Less than the 30 seconds after which it ends by itself.
        let until = Instant::now() + Duration::from_secs(20);
        while running() {
            assert!(Instant::now() < until, "the grandchild outlived cancel");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn cancel_terminates_an_in_flight_child_and_prevents_extra_trials() {
        #[cfg(windows)]
        let command = [
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Sleep -Seconds 30",
        ];
        #[cfg(unix)]
        let command = ["/bin/sleep", "30"];

        let progress = Arc::new(Progress::default());
        let observer = Arc::clone(&progress);
        let join = std::thread::spawn(move || {
            Job::Commands(vec![command.into_iter().map(OsString::from).collect()])
                .measure(
                    Sampling {
                        warmup: 0,
                        repeat: 2,
                        json: false,
                    },
                    &progress,
                )
                .is_err()
        });
        let until = Instant::now() + Duration::from_secs(8);
        while !observer.has_child() && !join.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let started = observer.has_child();
        let cancelled = Instant::now();
        observer.cancel();
        assert!(join.join().unwrap());
        assert!(started, "benchmark never launched the child");
        assert!(cancelled.elapsed() < Duration::from_secs(5));
        assert_eq!(observer.completed(), 0);
    }
}
