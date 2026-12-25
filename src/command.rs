use crate::{
    AppResult, Benchmark, Sampling,
    progress::{Progress, checkpoint},
    report::nanos,
};
use std::ffi::OsString;
use std::time::Instant;

pub fn measure(
    commands: &[&[OsString]],
    sampling: Sampling,
    progress: Option<&Progress>,
) -> AppResult<Vec<Benchmark>> {
    checkpoint(progress)?;
    let context = platform::Context::new(progress.is_some())?;
    let mut cases = commands
        .iter()
        .map(|argv| Case::new(argv, sampling.repeat))
        .collect::<AppResult<Vec<_>>>()?;

    sampling.run_rounds(|round, record| {
        let start = round as usize % cases.len();
        let (first, last) = cases.split_at_mut(start);
        for case in last.iter_mut().chain(first) {
            checkpoint(progress)?;
            let started = Instant::now();
            let status = case.command.run(&context, progress);
            let elapsed = started.elapsed();
            if let Err(error) = status {
                let (phase, number) = sampling.phase(round);
                return Err(format!("{} failed in {phase} {number}: {error}", case.label).into());
            }
            if record {
                case.samples.push(nanos(elapsed));
            }
            if let Some(progress) = progress {
                progress.advance();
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
        if argv.first().is_none_or(|program| program.is_empty()) {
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
    use crate::{AppResult, progress::Progress};
    use std::ffi::OsString;
    use std::os::windows::{
        io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    };
    use std::path::Path;
    use std::process::{self, Stdio};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, TerminateProcess};

    /// A job holding the child, so that cancel also ends the processes it starts.
    fn job_for(child: &process::Child) -> Option<OwnedHandle> {
        // SAFETY: a job without security attributes or a name is allowed.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return None;
        }
        // SAFETY: the handle is new and nothing else owns it.
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        // SAFETY: both handles are open. This fails for a child that has already ended.
        let assigned =
            unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) };
        (assigned != 0).then_some(job)
    }

    pub struct Context {
        desktop: bool,
    }

    impl Context {
        pub fn new(desktop: bool) -> AppResult<Self> {
            Ok(Self { desktop })
        }
    }

    pub struct Command(process::Command);

    impl Command {
        pub fn new(argv: &[OsString]) -> AppResult<Self> {
            // Rust's Windows launcher sends batch files to cmd.exe. Restrict
            // extensions to native programs, including implicit .exe lookup.
            let mut program = argv[0].clone();
            if let Some(extension) = Path::new(&argv[0]).extension()
                && !(extension.eq_ignore_ascii_case("exe") || extension.eq_ignore_ascii_case("com"))
            {
                if extension.eq_ignore_ascii_case("bat") || extension.eq_ignore_ascii_case("cmd") {
                    return Err(
                        "use a Windows executable (.exe or .com), or omit the .exe extension"
                            .into(),
                    );
                }
                // The dot belongs to the name, as in python3.12. The launcher adds
                // .exe only to names without one.
                program.push(".exe");
            }
            let mut command = process::Command::new(program);
            command
                .args(&argv[1..])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            Ok(Self(command))
        }

        pub fn run(&mut self, context: &Context, progress: Option<&Progress>) -> AppResult<()> {
            if context.desktop {
                self.0.creation_flags(CREATE_NO_WINDOW);
            }
            let mut child = self.0.spawn()?;
            let _guard = if let Some(progress) = progress {
                let handle = match child.as_handle().try_clone_to_owned() {
                    Ok(handle) => handle,
                    Err(error) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(error.into());
                    }
                };
                let job = job_for(&child);
                Some(progress.watch(move || {
                    if let Some(job) = &job {
                        // SAFETY: the closure owns the open job handle.
                        unsafe { TerminateJobObject(job.as_raw_handle(), 1) };
                    }
                    // The duplicate keeps the original process object alive even if it exits.
                    unsafe { TerminateProcess(handle.as_raw_handle(), 1) };
                }))
            } else {
                None
            };
            let status = child.wait()?;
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
    use crate::{AppResult, progress::Progress};
    use nix::errno::Errno;
    use nix::fcntl::OFlag;
    use nix::spawn::{PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags, posix_spawn};
    use nix::sys::signal::{SigSet, Signal, killpg};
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
        pub fn new(desktop: bool) -> AppResult<Self> {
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
            let mut flags = PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF;
            if desktop {
                attributes.set_pgroup(nix::unistd::Pid::from_raw(0))?;
                flags |= PosixSpawnFlags::POSIX_SPAWN_SETPGROUP;
            }
            attributes.set_flags(flags)?;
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

        pub fn run(&mut self, context: &Context, progress: Option<&Progress>) -> AppResult<()> {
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
            if let Some(progress) = progress {
                let guard = progress.watch(move || {
                    let _ = killpg(pid, Signal::SIGKILL);
                });
                // Keep the child PID reserved until the cancellation callback is
                // cleared. This prevents a concurrent signal reaching a reused PID.
                wait_before_reaping(pid);
                drop(guard);
            }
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

    fn wait_before_reaping(pid: nix::unistd::Pid) {
        use nix::libc;
        loop {
            let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::uninit();
            // The info object is output-only and waitid leaves the exited child
            // available for the normal waitpid below.
            let result = unsafe {
                libc::waitid(
                    libc::P_PID,
                    pid.as_raw() as libc::id_t,
                    info.as_mut_ptr(),
                    libc::WEXITED | libc::WNOWAIT,
                )
            };
            if result == 0 || Errno::last() != Errno::EINTR {
                break;
            }
        }
    }
}
