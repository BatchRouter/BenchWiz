mod command;
#[cfg(feature = "desktop")]
mod desktop;
mod file_io;
mod progress;
mod report;

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, error::ErrorKind};
use std::ffi::OsString;
#[cfg(feature = "desktop")]
use std::io::IsTerminal;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use report::{Benchmark, Mode, Report};

type AppResult<T> = Result<T, Box<dyn std::error::Error>>;

const EXAMPLES: &str = "Examples:
    bwiz desktop
    bwiz run --repeat 10 -- bwiz --version
    bwiz compare -- bwiz --version ::: bwiz --help
    bwiz io --size-mib 16 --json";

#[derive(Parser)]
#[command(version, about, after_help = EXAMPLES)]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Open the desktop benchmark workspace.
    Desktop,
    /// Time one executable and its arguments.
    #[command(visible_alias = "command")]
    Run {
        #[command(flatten)]
        sampling: Sampling,
        /// Program and arguments, after --.
        #[arg(last = true, required = true, value_name = "PROGRAM [ARGS...]")]
        command: Vec<OsString>,
    },
    /// Time multiple commands in rotating order. Separate commands with :::.
    Compare {
        #[command(flatten)]
        sampling: Sampling,
        /// Commands after --, with a standalone ::: between commands.
        #[arg(
            last = true,
            required = true,
            value_name = "PROGRAM [ARGS...] ::: PROGRAM [ARGS...]"
        )]
        commands: Vec<OsString>,
    },
    /// Time synced writes and immediate reads in a temporary file.
    Io {
        #[command(flatten)]
        sampling: Sampling,
        /// Directory in which to create the file. Defaults to the OS temp directory.
        #[arg(long, value_name = "PATH")]
        directory: Option<PathBuf>,
        /// MiB written and read per round.
        #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u32).range(1..=256))]
        size_mib: u32,
    },
}

#[derive(Args, Clone, Copy)]
struct Sampling {
    /// Warmup rounds excluded from the report.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(0..=10_000))]
    warmup: u32,
    /// Recorded rounds per benchmark.
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..=10_000))]
    repeat: u32,
    /// Write a machine-readable report to stdout.
    #[arg(long)]
    json: bool,
}

impl Sampling {
    fn run_rounds(self, mut run: impl FnMut(u32, bool) -> AppResult<()>) -> AppResult<()> {
        for round in 0..self.warmup {
            run(round, false)?;
        }
        for round in self.warmup..self.warmup + self.repeat {
            run(round, true)?;
        }
        Ok(())
    }

    fn phase(self, round: u32) -> (&'static str, u32) {
        if round < self.warmup {
            ("warmup", round + 1)
        } else {
            ("sample", round - self.warmup + 1)
        }
    }
}

fn execute(action: Action, name: &'static str) -> AppResult<()> {
    let (mode, sampling, benchmarks): (Mode, Sampling, Vec<Benchmark>) = match action {
        Action::Desktop => return open_desktop(),
        Action::Run { sampling, command } => (
            Mode::Run,
            sampling,
            command::measure(&[&command], sampling, None)?,
        ),
        Action::Compare { sampling, commands } => {
            let commands: Vec<_> = commands.split(|argument| argument == ":::").collect();
            if commands.len() < 2 || commands.iter().any(|command| command.is_empty()) {
                Cli::command()
                    .name(name)
                    .bin_name(name)
                    .error(
                        ErrorKind::InvalidValue,
                        "compare needs at least two commands separated by :::",
                    )
                    .exit();
            }
            (
                Mode::Compare,
                sampling,
                command::measure(&commands, sampling, None)?,
            )
        }
        Action::Io {
            sampling,
            directory,
            size_mib,
        } => (
            Mode::Io,
            sampling,
            file_io::measure(directory.as_deref(), size_mib, sampling, None)?,
        ),
    };

    let report = Report::new(mode, sampling, benchmarks);
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    if sampling.json {
        // JSON leaves DEL and the C1 controls as they are, and a terminal can act on them.
        let json = serde_json::to_string_pretty(&report)?;
        writeln!(stdout, "{}", wiz_base::json_text::escape_controls(json))?;
    } else {
        report.write_text(&mut stdout)?;
    }
    stdout.flush()?;
    Ok(())
}

#[cfg(feature = "desktop")]
fn open_desktop() -> AppResult<()> {
    desktop::run().map_err(|error| format!("could not open the desktop window: {error}").into())
}

#[cfg(not(feature = "desktop"))]
fn open_desktop() -> AppResult<()> {
    Err("this build has no desktop support; rebuild with the default Cargo features".into())
}

#[doc(hidden)]
pub fn run_cli(name: &'static str) -> ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    #[cfg(feature = "desktop")]
    let args = if desktop_on_empty(
        &args,
        name == "bwiz" && io::stdin().is_terminal() && io::stdout().is_terminal(),
    ) {
        vec![args[0].clone(), "desktop".into()]
    } else {
        args
    };
    let matches = Cli::command()
        .name(name)
        .bin_name(name)
        .get_matches_from(args);
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
    match execute(cli.action, name) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{name}: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "desktop")]
fn desktop_on_empty(args: &[OsString], interactive: bool) -> bool {
    if args.len() != 1 {
        return false;
    }
    interactive
        || std::path::Path::new(&args[0])
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|name| name.eq_ignore_ascii_case("benchwiz-desktop"))
}

#[cfg(all(test, feature = "desktop"))]
mod launch_tests {
    use super::*;

    #[test]
    fn only_interactive_or_dedicated_empty_launch_enters_the_desktop() {
        let args = ["BenchWiz-Desktop.EXE".into()];
        assert!(desktop_on_empty(&args, false));
        let args = ["benchwiz-desktop".into(), "--version".into()];
        assert!(!desktop_on_empty(&args, false));
        let args = ["bwiz".into()];
        assert!(desktop_on_empty(&args, true));
        assert!(!desktop_on_empty(&args, false));
    }
}
