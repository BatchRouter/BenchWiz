//! Dedicated accelerator tests. Missing accelerators never enter a software path.
use super::Meter;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(all(windows, target_arch = "x86_64"))]
#[path = "media/tensor.rs"]
mod tensor;

#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) use tensor::worker as tensor_worker;

pub(super) fn tensor(ctx: &Meter) -> Result<(f64, String), String> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        tensor::supervise(ctx)
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = ctx;
        Err("Requires Windows x64 and NVIDIA Tensor Cores (Ampere or newer).".into())
    }
}

pub(super) fn encode(ctx: &Meter) -> Result<(f64, String), String> {
    video(ctx, true)
}

pub(super) fn decode(ctx: &Meter) -> Result<(f64, String), String> {
    video(ctx, false)
}

const SOURCE: [&str; 4] = ["-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=60"];

fn ffmpeg() -> Result<Command, String> {
    let binary = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    // Avoid Windows' implicit current-directory search when starting the tool.
    let path = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(binary))
        .find(|path| path.is_file())
        .ok_or("Install FFmpeg with NVIDIA codec support and add it to PATH.")?;
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command.stdin(Stdio::null()).args([
        "-hide_banner",
        "-nostdin",
        "-nostats",
        "-v",
        "error",
        "-xerror",
        "-stats_period",
        "0.1",
        "-progress",
        "pipe:1",
    ]);
    Ok(command)
}

fn video(ctx: &Meter, encode: bool) -> Result<(f64, String), String> {
    if ctx.cancelled() {
        return Err("Cancelled".into());
    }
    let mut cmd = ffmpeg()?;
    // The setup clip lives only until the decoder process exits. It is
    // generated independently so NVDEC works even when NVENC is unavailable.
    let fixture;
    let (backend, frames) = if encode {
        // Loop a half-second of NV12 in memory (~89 MiB). Each frame must
        // still be uploaded and converted into an actual H.264 packet.
        cmd.args(SOURCE).args([
            "-vf",
            "format=nv12,loop=loop=-1:size=30:start=0",
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-g",
            "60",
            "-bf",
            "2",
            "-b:v",
            "8M",
        ]);
        ("NVENC · H.264 P4 · 8 Mbit/s", 1800)
    } else {
        fixture = tempfile::tempdir().map_err(|e| format!("Video temp folder: {e}"))?;
        let clip = fixture.path().join("input.h264");
        let mut prepare = ffmpeg()?;
        prepare
            .args(SOURCE)
            .args([
                "-frames:v",
                "120",
                "-pix_fmt",
                "yuv420p",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-threads",
                "4",
                "-g",
                "60",
                "-bf",
                "2",
                "-b:v",
                "12M",
                "-fs",
                "8M",
            ])
            .arg(&clip);
        run(ctx, prepare, "FFmpeg test footage", 120, false)?;
        // Force the hardware decoder and keep the output in GPU memory.
        // Concatenating the same elementary stream keeps the decoder alive
        // across IDR boundaries. Seeking back to frame zero flushes CUVID.
        let input = format!("concat:{}", vec!["input.h264"; 30].join("|"));
        cmd.current_dir(fixture.path()).args([
            "-hwaccel",
            "cuda",
            "-hwaccel_output_format",
            "cuda",
            "-c:v",
            "h264_cuvid",
            "-framerate",
            "60",
            "-f",
            "h264",
            "-i",
            &input,
        ]);
        ("NVDEC · H.264 CUVID · GPU output", 3600)
    };
    cmd.args(["-frames:v", &frames.to_string(), "-f", "null", "-"]);
    let rate = run(ctx, cmd, backend, frames, true)?;
    Ok((rate, format!("{backend} · 1920 × 1080 · {frames} frames")))
}

// Own just the child this test started. Kill and reap it on cancellation,
// timeout and worker unwinding. try_wait already reaps a completed child.
struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) && self.0.kill().is_ok() {
            // Windows termination can be asynchronous during driver cleanup.
            // Bound the wait and release the process handle even in that case.
            #[cfg(windows)]
            {
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(1)
                    && matches!(self.0.try_wait(), Ok(None))
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            #[cfg(not(windows))]
            let _ = self.0.wait();
        }
    }
}

// Time advancing frame counts only. FFmpeg also emits periodic reports
// with the same count while a decoder or encoder is blocked.
#[derive(Default)]
struct VideoClock {
    previous: u32,
    advanced: Duration,
    baseline: Option<(u32, Duration)>,
    before_warmup: Option<(u32, Duration)>,
    rate: f64,
}

impl VideoClock {
    fn observe(&mut self, count: u32, frames: u32, elapsed: Duration) -> Result<(), String> {
        if count < self.previous || count > frames {
            return Err("Unexpected FFmpeg frame count.".into());
        }
        if count == self.previous {
            return Ok(());
        }
        self.previous = count;
        self.advanced = elapsed;
        // Prefer a baseline after initialization. For fast hardware that
        // finishes by the first post-warmup report, keep an earlier frame
        // count so the measured interval still excludes initial startup.
        if count < frames && elapsed < Duration::from_millis(500) {
            self.before_warmup.get_or_insert((count, elapsed));
            return Ok(());
        }
        let short = self
            .baseline
            .is_none_or(|(_, time)| elapsed.saturating_sub(time) < Duration::from_millis(100));
        if count == frames && short && self.before_warmup.is_some() {
            self.baseline = self.before_warmup;
        }
        let (base, time) = *self.baseline.get_or_insert((count, elapsed));
        if count > base && elapsed > time {
            self.rate = f64::from(count - base) / (elapsed - time).as_secs_f64();
        }
        Ok(())
    }

    fn stalled(&self, elapsed: Duration) -> bool {
        elapsed.saturating_sub(self.advanced) >= Duration::from_secs(30)
    }
}

// Capture progress in a private file with a separate read handle. A full
// output pipe must never prevent the worker from processing cancellation.
fn run(
    ctx: &Meter,
    mut cmd: Command,
    backend: &str,
    frames: u32,
    timed: bool,
) -> Result<f64, String> {
    if ctx.cancelled() {
        return Err("Cancelled".into());
    }
    let io = |e| format!("{backend}: {e}");
    let progress = tempfile::NamedTempFile::new().map_err(io)?;
    let mut reader = progress.reopen().map_err(io)?;
    let mut errors = tempfile::NamedTempFile::new().map_err(io)?;
    cmd.stdout(progress.reopen().map_err(io)?)
        .stderr(errors.reopen().map_err(io)?);
    let mut child = Worker(
        cmd.spawn()
            .map_err(|e| format!("Cannot start FFmpeg for {backend}: {e}"))?,
    );
    drop(cmd);
    let start = Instant::now();
    let mut log = String::new();
    let mut clock = VideoClock::default();
    let mut ended = false;

    loop {
        let status = child.0.try_wait().map_err(io)?;
        let elapsed = start.elapsed();
        if errors.as_file().metadata().map_err(io)?.len() > 128 * 1024 {
            return Err(format!("{backend} generated excessive diagnostics."));
        }
        if ctx.cancelled() {
            return Err("Cancelled".into());
        }
        if let Some(status) = status
            && !status.success()
        {
            let mut detail = String::new();

            let _ = errors.as_file_mut().take(2048).read_to_string(&mut detail);
            let reason = detail
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("Unavailable. Check your NVIDIA driver and FFmpeg build.");
            return Err(format!(
                "{backend}: {}",
                reason.chars().take(170).collect::<String>()
            ));
        }
        reader
            .by_ref()
            .take(32 * 1024)
            .read_to_string(&mut log)
            .map_err(io)?;
        if progress.as_file().metadata().map_err(io)?.len() > 8 * 1024 * 1024 {
            return Err("Too much FFmpeg progress data.".into());
        }
        if let Some(end) = log.rfind('\n') {
            let complete = &log[..end];
            for line in complete.lines() {
                if line.trim() == "progress=end" {
                    ended = true;
                }
                if let Some(count) = line
                    .strip_prefix("frame=")
                    .and_then(|v| v.trim().parse::<u32>().ok())
                {
                    let advanced = count > clock.previous;
                    clock.observe(count, frames, elapsed)?;
                    if advanced && timed && clock.rate > 0. {
                        ctx.update(count as f32 / frames as f32, clock.rate);
                    }
                }
            }
            log.drain(..=end);
        }
        if status.is_some() {
            if !ended || clock.previous != frames {
                return Err(format!(
                    "{backend} did not complete the expected {frames} frames."
                ));
            }
            if timed && clock.rate <= 0. {
                return Err(format!(
                    "{backend} produced too few distinct timing samples."
                ));
            }
            return Ok(clock.rate);
        }
        if clock.stalled(elapsed) {
            return Err(format!("{backend} made no frame progress for 30 seconds."));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_progress_extends_watchdog_but_repeated_counts_do_not() {
        let mut clock = VideoClock::default();
        for i in 1..=4 {
            let elapsed = Duration::from_secs(i * 15);
            clock.observe(i as u32 * 300, 1800, elapsed).unwrap();
            assert!(!clock.stalled(elapsed));
        }
        assert_eq!(clock.rate, 20.);
        clock.observe(1200, 1800, Duration::from_secs(89)).unwrap();
        assert!(clock.stalled(Duration::from_secs(90)));
        assert!(clock.observe(1199, 1800, Duration::from_secs(91)).is_err());
        assert!(clock.observe(1801, 1800, Duration::from_secs(91)).is_err());
    }

    #[test]
    fn video_timing_excludes_startup_and_handles_short_clips() {
        let mut clock = VideoClock::default();
        for (frame, time) in [(1, 100), (600, 500), (1800, 1500)] {
            clock
                .observe(frame, 1800, Duration::from_millis(time))
                .unwrap();
        }
        assert_eq!(clock.rate, 1200.);
        let mut fast = VideoClock::default();
        fast.observe(200, 1800, Duration::from_millis(200)).unwrap();
        fast.observe(1800, 1800, Duration::from_millis(600))
            .unwrap();
        assert_eq!(fast.rate, 4000.);
        let mut tail = VideoClock::default();
        for (frame, time) in [(200, 200), (1799, 580), (1800, 600)] {
            tail.observe(frame, 1800, Duration::from_millis(time))
                .unwrap();
        }
        assert_eq!(tail.rate, 4000.);
    }
}
