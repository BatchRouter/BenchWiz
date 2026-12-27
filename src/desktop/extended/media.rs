//! Dedicated accelerator tests. Missing accelerators never enter a software path.
use super::Meter;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(all(windows, target_arch = "x86_64"))]
#[path = "media/tensor.rs"]
mod tensor;

pub(super) fn tensor(ctx: &Meter) -> Result<(f64, String), String> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        tensor::measure(ctx)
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
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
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
    let mut first = None;
    let mut previous = 0;
    let mut rate = 0.0;
    let mut ended = false;

    // The subprocess must be reaped on every exit path. Use a hard deadline
    // even if the driver stops producing frames.

    loop {
        let status = child.0.try_wait().map_err(io)?;
        let elapsed = start.elapsed();
        if errors.as_file().metadata().map_err(io)?.len() > 128 * 1024 {
            return Err(format!("{backend} generated excessive diagnostics."));
        }
        if ctx.cancelled() {
            return Err("Cancelled".into());
        }
        if elapsed > Duration::from_secs(30) {
            return Err(format!("{backend} timed out after 30 seconds."));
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
        if progress.as_file().metadata().map_err(io)?.len() > 128 * 1024 {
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
                    if count == previous {
                        continue;
                    }
                    if count < previous || count > frames {
                        return Err("Unexpected FFmpeg frame count.".into());
                    }
                    previous = count;
                    // Exclude the first 0.5 s of startup, clip generation,
                    // device initialization and initial driver buffering.
                    if timed && count > 0 && elapsed >= Duration::from_millis(500) {
                        let (base, time) = *first.get_or_insert((count, elapsed));
                        if count > base && elapsed > time {
                            rate = f64::from(count - base) / (elapsed - time).as_secs_f64();
                            ctx.update(count as f32 / frames as f32, rate);
                        }
                    }
                }
            }
            log.drain(..=end);
        }
        if status.is_some() {
            if !ended || previous != frames || (timed && rate <= 0.) {
                return Err(format!(
                    "{backend} did not complete the expected {frames} frames."
                ));
            }
            return Ok(rate);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
