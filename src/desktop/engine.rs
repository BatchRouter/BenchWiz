use std::hint::black_box;
use std::io::{Read, Seek, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub const NAMES: [&str; 7] = [
    "Single-core compute",
    "Multi-core compute",
    "Image filtering",
    "Memory bandwidth",
    "Random access",
    "Synced write",
    "Buffered read",
];

pub const DESCRIPTIONS: [&str; 7] = [
    "Double-precision multiply-adds on one thread.",
    "The same math across up to 64 logical processors.",
    "Sobel edge detection on a grayscale image.",
    "Copy 64 MiB buffers, counting reads and writes.",
    "Follow a shuffled chain of pointers across 64 MiB.",
    "Write and flush up to 256 MiB in the system temp folder.",
    "Read a fresh 64 MiB temp file through the OS cache.",
];

const MIB: usize = 1024 * 1024;
const MILLION: f64 = 1_000_000.0;
const IO_BATCH: usize = 16 * MIB;
const WRITE_PASSES: usize = 256 * MIB / IO_BATCH;
const UPDATE: Duration = Duration::from_millis(100);

fn checkpoint(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Cancelled".into())
    } else {
        Ok(())
    }
}

pub fn measure(
    index: usize,
    seconds: f32,
    cancel: &AtomicBool,
    progress: impl Fn(f32, f64),
) -> Result<f64, String> {
    checkpoint(cancel)?;
    if !(0.0 < seconds && seconds <= 60.0) {
        return Err("Test duration must be positive and at most 60 seconds.".into());
    }
    let duration = Duration::from_secs_f32(seconds).max(Duration::from_millis(1));
    let test = Test {
        duration,
        cancel,
        progress: &progress,
    };
    match index {
        0 => compute(&test, 1),
        1 => compute(
            &test,
            thread::available_parallelism()
                .map_or(1, usize::from)
                .min(64),
        ),
        2 => image(&test),
        3 => bandwidth(&test),
        4 => random_access(&test),
        5 | 6 => storage(&test, index == 5),
        _ => Err("Unknown hardware test.".into()),
    }
}

struct Test<'a> {
    duration: Duration,
    cancel: &'a AtomicBool,
    progress: &'a dyn Fn(f32, f64),
}

impl Test<'_> {
    // Exclude setup and a warmup pass. Weight each observation by its actual
    // duration so short bursts and long syncs contribute proportionally.
    fn sample(
        &self,
        max_batches: usize,
        mut batch: impl FnMut() -> Result<f64, String>,
    ) -> Result<f64, String> {
        checkpoint(self.cancel)?;
        let warmup = Instant::now();
        loop {
            batch()?;
            checkpoint(self.cancel)?;
            if max_batches != usize::MAX || warmup.elapsed() >= Duration::from_millis(50) {
                break;
            }
        }
        let start = Instant::now();
        let mut last = Duration::ZERO;
        let mut total = 0.0;
        let mut previous = 0.0;
        for count in 1..=max_batches {
            total += batch()?;
            let elapsed = start.elapsed();
            checkpoint(self.cancel)?;
            if elapsed >= self.duration || count == max_batches {
                let rate = total / elapsed.as_secs_f64();
                if !rate.is_finite() || rate <= 0.0 {
                    return Err("Unable to measure a positive rate.".into());
                }
                (self.progress)(1.0, rate);
                return Ok(rate);
            }
            if elapsed - last >= UPDATE {
                let fraction = (elapsed.as_secs_f32() / self.duration.as_secs_f32())
                    .max(count as f32 / max_batches as f32);
                (self.progress)(
                    fraction,
                    (total - previous) / (elapsed - last).as_secs_f64(),
                );
                checkpoint(self.cancel)?;
                last = elapsed;
                previous = total;
            }
        }
        Err("No samples collected.".into())
    }
}

// Each lane is an independent exponential moving average. Count a multiply
// followed by an add as one update, regardless of vector width or FMA support.
const ITERATIONS: usize = 8192;
fn smooth(values: &mut [f64; 8]) {
    let factors = black_box([
        0.99997, 0.99995, 0.99993, 0.99991, 0.99989, 0.99987, 0.99985, 0.99983,
    ]);
    for _ in 0..ITERATIONS {
        for (value, factor) in values.iter_mut().zip(factors) {
            *value = *value * factor + 0.0001;
        }
    }
    black_box(values);
}

fn compute(test: &Test<'_>, threads: usize) -> Result<f64, String> {
    // Signal all helpers before scope joins them, including on an error or
    // unwind from a UI progress callback.
    struct StopWorkers<'a>(&'a AtomicBool);
    impl Drop for StopWorkers<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    let batches = AtomicU64::new(0);
    let cancel = test.cancel;
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        let _stop = StopWorkers(&done);
        for worker in 1..threads {
            let batches = &batches;
            let done = &done;
            thread::Builder::new()
                .spawn_scoped(scope, move || {
                    let mut values = [worker as f64; 8];
                    while !done.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
                        smooth(&mut values);
                        batches.fetch_add(1, Ordering::Relaxed);
                    }
                })
                .map_err(|error| format!("Cannot start compute worker: {error}"))?;
        }
        let mut values = [0.0; 8];
        test.sample(usize::MAX, || {
            smooth(&mut values);
            let count = 1 + batches.swap(0, Ordering::Relaxed);
            Ok(count as f64 * (ITERATIONS * 8) as f64 / MILLION)
        })
    })
}

// Fixed xorshift64 inputs keep the fixture independent of machine or run.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn fill(&mut self, data: &mut [u8]) {
        for word in data.as_chunks_mut::<8>().0 {
            *word = self.next().to_le_bytes();
        }
    }
}

fn image(test: &Test<'_>) -> Result<f64, String> {
    const SIZE: usize = 1024;
    const STRIDE: usize = SIZE + 2;
    let mut input = vec![0; STRIDE * STRIDE];
    Noise(0xcafe).fill(&mut input);
    let rows = input.as_chunks::<STRIDE>().0;
    let mut output = vec![0; SIZE * SIZE];
    test.sample(usize::MAX, || {
        for (window, out) in rows.windows(3).zip(output.as_chunks_mut::<SIZE>().0) {
            let [top, mid, bottom] = [&window[0], &window[1], &window[2]];
            for x in 1..=SIZE {
                let dx = top[x + 1] as i16 - top[x - 1] as i16
                    + 2 * (mid[x + 1] as i16 - mid[x - 1] as i16)
                    + bottom[x + 1] as i16
                    - bottom[x - 1] as i16;
                let dy = bottom[x - 1] as i16 - top[x - 1] as i16
                    + 2 * (bottom[x] as i16 - top[x] as i16)
                    + bottom[x + 1] as i16
                    - top[x + 1] as i16;
                out[x - 1] = (dx.abs() + dy.abs()).min(255) as u8;
            }
        }
        black_box(&output);
        Ok(output.len() as f64 / MILLION)
    })
}

fn bandwidth(test: &Test<'_>) -> Result<f64, String> {
    let mut source = vec![0; 64 * MIB];
    let mut destination = vec![0; source.len()];
    let mut noise = Noise(0xface);
    for block in source.chunks_mut(MIB) {
        checkpoint(test.cancel)?;
        noise.fill(block);
    }
    test.sample(usize::MAX, || {
        destination.copy_from_slice(black_box(&source));
        black_box(&destination);
        Ok(2.0 * source.len() as f64 / 1e9)
    })
}

// Sattolo's shuffle creates one cycle. A regular permutation could return
// to the start after just a few hops and accidentally measure L1 cache.
fn chain(count: usize, cancel: &AtomicBool) -> Result<Vec<u32>, String> {
    let mut links: Vec<u32> = (0..count as u32).collect();
    let mut noise = Noise(0xc0ffee);
    for i in (1..count).rev() {
        if i % 16384 == 0 {
            checkpoint(cancel)?;
        }
        links.swap(i, noise.next() as usize % i);
    }
    Ok(links)
}

fn random_access(test: &Test<'_>) -> Result<f64, String> {
    let links = chain(64 * MIB / size_of::<u32>(), test.cancel)?;
    let mut next = 0;
    test.sample(usize::MAX, || {
        for _ in 0..16384 {
            next = links[next] as usize;
        }
        black_box(next);
        Ok(16384.0 / MILLION)
    })
}

fn storage(test: &Test<'_>, write: bool) -> Result<f64, String> {
    let mut file =
        tempfile::tempfile().map_err(|error| format!("Cannot create temporary file: {error}"))?;
    let mut noise = Noise(0xbadc0ffee);
    let mut buffer = vec![0; IO_BATCH];
    noise.fill(&mut buffer);
    let transfer = |result: std::io::Result<()>| {
        result.map_err(|error| format!("Temporary-file I/O failed: {error}"))
    };
    if write {
        // 16 MiB warmup + 15 recorded, each followed by a data flush.
        return test.sample(WRITE_PASSES - 1, || {
            for block in buffer.chunks(MIB) {
                checkpoint(test.cancel)?;
                transfer(file.write_all(block))?;
            }
            transfer(file.sync_data())?;
            Ok(buffer.len() as f64 / MILLION)
        });
    }
    for _ in 0..4 {
        for block in buffer.chunks_mut(MIB) {
            checkpoint(test.cancel)?;
            noise.fill(block);
            transfer(file.write_all(block))?;
        }
    }
    transfer(file.sync_data())?;
    test.sample(usize::MAX, || {
        transfer(file.rewind())?;
        for _ in 0..4 {
            for block in buffer.chunks_mut(MIB) {
                checkpoint(test.cancel)?;
                transfer(file.read_exact(block))?;
            }
        }
        black_box(&buffer);
        Ok(4.0 * buffer.len() as f64 / MILLION)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn random_chain_visits_every_index_before_repeating() {
        let links = chain(4096, &AtomicBool::new(false)).unwrap();
        let mut next = 0;
        let mut seen = vec![false; links.len()];
        for _ in 0..links.len() {
            assert!(!seen[next]);
            seen[next] = true;
            next = links[next] as usize;
        }
        assert_eq!(next, 0);
    }

    #[test]
    fn write_cap_includes_the_warmup_and_reports_the_final_rate() {
        let final_rate = Cell::new(0.0);
        let test = Test {
            duration: Duration::from_secs(3),
            cancel: &AtomicBool::new(false),
            progress: &|fraction, rate| {
                if fraction == 1.0 {
                    final_rate.set(rate);
                }
            },
        };
        let mut bytes = 0;
        let result = test
            .sample(WRITE_PASSES - 1, || {
                bytes += IO_BATCH;
                Ok(IO_BATCH as f64 / MILLION)
            })
            .unwrap();
        assert_eq!(bytes, 256 * MIB);
        assert!(result.is_finite() && result > 0.0);
        assert_eq!(result, final_rate.get());
    }

    #[test]
    fn cancellation_stops_compute_helpers_and_suppresses_completion() {
        let cancel = AtomicBool::new(false);
        let test = Test {
            duration: Duration::from_secs(3),
            cancel: &cancel,
            progress: &|fraction, rate| {
                assert!(fraction > 0.0 && fraction < 1.0);
                assert!(rate.is_finite() && rate > 0.0);
                cancel.store(true, Ordering::Relaxed);
            },
        };
        assert!(compute(&test, 2).is_err());
        assert!(cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn rejected_requests_never_emit_results() {
        let cancel = AtomicBool::new(false);
        let report = |_, _| panic!("unexpected progress");
        for seconds in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(measure(0, seconds, &cancel, report).is_err());
        }
        assert!(measure(NAMES.len(), 1.0, &cancel, report).is_err());
        cancel.store(true, Ordering::Relaxed);
        for index in 0..NAMES.len() {
            assert!(measure(index, 1.0, &cancel, report).is_err());
        }
    }
}
