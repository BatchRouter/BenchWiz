mod command;
mod file_io;
mod report;

use clap::{Args, CommandFactory, Parser, Subcommand, error::ErrorKind};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use report::{Benchmark, Mode, Report};

type AppResult<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Time one executable and its arguments.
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

fn execute(action: Action) -> AppResult<()> {
    let (mode, sampling, benchmarks): (Mode, Sampling, Vec<Benchmark>) = match action {
        Action::Run { sampling, command } => (
            Mode::Run,
            sampling,
            command::measure(&[&command], sampling)?,
        ),
        Action::Compare { sampling, commands } => {
            let commands: Vec<_> = commands.split(|argument| argument == ":::").collect();
            if commands.len() < 2 || commands.iter().any(|command| command.is_empty()) {
                Cli::command()
                    .error(
                        ErrorKind::InvalidValue,
                        "compare needs at least two commands separated by :::",
                    )
                    .exit();
            }
            (
                Mode::Compare,
                sampling,
                command::measure(&commands, sampling)?,
            )
        }
        Action::Io {
            sampling,
            directory,
            size_mib,
        } => (
            Mode::Io,
            sampling,
            file_io::measure(directory.as_deref(), size_mib, sampling)?,
        ),
    };

    let report = Report::new(mode, sampling, benchmarks);
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    if sampling.json {
        serde_json::to_writer_pretty(&mut stdout, &report)?;
        writeln!(stdout)?;
    } else {
        report.write_text(&mut stdout)?;
    }
    stdout.flush()?;
    Ok(())
}

fn main() -> ExitCode {
    match execute(Cli::parse().action) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("benchwiz: {error}");
            ExitCode::FAILURE
        }
    }
}
