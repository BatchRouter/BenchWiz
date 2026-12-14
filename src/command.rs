use crate::{AppResult, Benchmark, Sampling, report::nanos};
use std::ffi::OsString;
use std::time::Instant;

pub fn measure(commands: &[&[OsString]], sampling: Sampling) -> AppResult<Vec<Benchmark>> {
    let context = platform::Context::new()?;
    let mut cases = commands
        .iter()
        .map(|argv| Case::new(argv, sampling.repeat))
        .collect::<AppResult<Vec<_>>>()?;

    sampling.run_rounds(|round, record| {
        let start = round as usize % cases.len();
        let (first, last) = cases.split_at_mut(start);
        for case in last.iter_mut().chain(first) {
            let started = Instant::now();
            let status = case.command.run(&context);
            let elapsed = started.elapsed();
            if let Err(error) = status {
                let (phase, number) = sampling.phase(round);
                return Err(format!("{} failed in {phase} {number}: {error}", case.label).into());
            }
            if record {
                case.samples.push(nanos(elapsed));
            }
        }
        Ok(())
    })?;

    Ok(cases
        .into_iter()
        .map(|case| Benchmark::new(case.label, case.samples, None))
        .collect())
}

struct Case {
    label: String,
    command: platform::Command,
    samples: Vec<u64>,
}

impl Case {
    fn new(argv: &[OsString], repeat: u32) -> AppResult<Self> {
        if argv[0].is_empty() {
            return Err("program name cannot be empty".into());
        }
        let label = argv
            .iter()
            .map(|argument| format!("{argument:?}"))
            .collect::<Vec<_>>()
            .join(" ");
        let command = platform::Command::new(argv).map_err(|error| format!("{label}: {error}"))?;
        Ok(Self {
            label,
            command,
            samples: Vec::with_capacity(repeat as usize),
        })
    }
}

#[cfg(windows)]
mod platform {
    use crate::AppResult;
    use std::ffi::OsString;
    use std::path::Path;
    use std::process::{self, Stdio};

    pub struct Context;

    impl Context {
        pub fn new() -> AppResult<Self> {
            Ok(Self)
        }
    }

    pub struct Command(process::Command);

    impl Command {
        pub fn new(argv: &[OsString]) -> AppResult<Self> {
            // Rust's Windows launcher sends batch files to cmd.exe. Restrict
            // extensions to native programs, including implicit .exe lookup.
            if let Some(extension) = Path::new(&argv[0]).extension() {
                if !(extension.eq_ignore_ascii_case("exe") || extension.eq_ignore_ascii_case("com"))
                {
                    return Err(
                        "use a Windows executable (.exe or .com), or omit the .exe extension"
                            .into(),
                    );
                }
            }
            let mut command = process::Command::new(&argv[0]);
            command
                .args(&argv[1..])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            Ok(Self(command))
        }

        pub fn run(&mut self, _context: &Context) -> AppResult<()> {
            let status = self.0.status()?;
            match status.code() {
                Some(0) => Ok(()),
                Some(code) => Err(format!("exit status: {code}").into()),
                None => Err(status.to_string().into()),
            }
        }
    }
}

#[cfg(unix)]
mod platform {
    use crate::AppResult;
    use nix::errno::Errno;
    use nix::fcntl::OFlag;
    use nix::spawn::{PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags, posix_spawn};
    use nix::sys::signal::{SigSet, Signal};
    use nix::sys::stat::Mode;
    use nix::sys::wait::{WaitStatus, waitpid};
    use std::env;
    use std::ffi::{CString, OsString};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    pub struct Context {
        actions: PosixSpawnFileActions,
        attributes: PosixSpawnAttr,
        environment: Vec<CString>,
    }

    impl Context {
        pub fn new() -> AppResult<Self> {
            let mut actions = PosixSpawnFileActions::init()?;
            for (fd, mode) in [
                (0, OFlag::O_RDONLY),
                (1, OFlag::O_WRONLY),
                (2, OFlag::O_WRONLY),
            ] {
                actions.add_open(fd, "/dev/null", mode, Mode::empty())?;
            }
            let mut attributes = PosixSpawnAttr::init()?;
            let mut signals = SigSet::empty();
            signals.add(Signal::SIGPIPE);
            attributes.set_sigdefault(&signals)?;
            attributes.set_flags(PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF)?;
            let environment = env::vars_os()
                .map(|(mut key, value)| {
                    key.push("=");
                    key.push(value);
                    CString::new(key.into_vec())
                })
                .collect::<Result<_, _>>()?;
            Ok(Self {
                actions,
                attributes,
                environment,
            })
        }
    }

    pub struct Command {
        argv: Vec<CString>,
        candidates: Vec<CString>,
    }

    impl Command {
        pub fn new(argv: &[OsString]) -> AppResult<Self> {
            // Some platforms implement a shell fallback for posix_spawnp on
            // ENOEXEC. Resolve PATH candidates ourselves and spawn directly.
            let candidates = if argv[0].as_bytes().contains(&b'/') {
                vec![CString::new(argv[0].as_bytes())?]
            } else {
                let path = env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
                env::split_paths(&path)
                    .map(|dir| CString::new(dir.join(&argv[0]).into_os_string().into_vec()))
                    .collect::<Result<Vec<_>, _>>()?
            };
            let argv = argv
                .iter()
                .map(|argument| CString::new(argument.as_bytes()))
                .collect::<Result<_, _>>()?;
            Ok(Self { argv, candidates })
        }

        pub fn run(&mut self, context: &Context) -> AppResult<()> {
            let mut last = Errno::ENOENT;
            let mut child = None;
            for candidate in &self.candidates {
                match posix_spawn(
                    candidate.as_c_str(),
                    &context.actions,
                    &context.attributes,
                    &self.argv,
                    &context.environment,
                ) {
                    Ok(pid) => {
                        child = Some(pid);
                        break;
                    }
                    Err(Errno::ENOENT | Errno::ENOTDIR) => continue,
                    Err(Errno::EACCES) => last = Errno::EACCES,
                    Err(error) => return Err(error.into()),
                }
            }
            let pid = child.ok_or(last)?;
            loop {
                match waitpid(pid, None) {
                    Ok(WaitStatus::Exited(_, 0)) => return Ok(()),
                    Ok(WaitStatus::Exited(_, code)) => {
                        return Err(format!("exit status: {code}").into());
                    }
                    Ok(WaitStatus::Signaled(_, signal, _)) => {
                        return Err(format!("terminated by {signal}").into());
                    }
                    Ok(_) | Err(Errno::EINTR) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
    }
}
