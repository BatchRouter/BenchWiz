use crate::Sampling;
use serde::Serialize;
use std::io::{self, Write};
use std::time::Duration;

const NANOS_PER_SECOND: f64 = 1_000_000_000.0;
const BYTES_PER_MIB: f64 = 1_048_576.0;

pub fn nanos(duration: Duration) -> u64 {
    duration.as_nanos().try_into().unwrap_or(u64::MAX)
}

#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Run,
    Compare,
    Io,
}

#[derive(Serialize)]
pub struct Report {
    schema_version: u32,
    mode: Mode,
    pub(crate) warmup: u32,
    pub(crate) repeat: u32,
    pub(crate) benchmarks: Vec<Benchmark>,
}

impl Report {
    pub fn new(mode: Mode, sampling: Sampling, mut benchmarks: Vec<Benchmark>) -> Self {
        if mode == Mode::Compare {
            let baseline = benchmarks[0].statistics.median_ns;
            if baseline > 0.0 {
                for benchmark in &mut benchmarks {
                    benchmark.relative_to_first = Some(benchmark.statistics.median_ns / baseline);
                }
            }
        }
        Self {
            schema_version: 1,
            mode,
            warmup: sampling.warmup,
            repeat: sampling.repeat,
            benchmarks,
        }
    }

    pub fn write_text(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(
            out,
            "{} samples per benchmark, {} warmup rounds",
            self.repeat, self.warmup
        )?;
        for bench in &self.benchmarks {
            let stats = &bench.statistics;
            writeln!(out, "\n{}", bench.label)?;
            writeln!(
                out,
                "  Median {}    MAD {}    p95 {}    Range {}–{}",
                display_time(stats.median_ns),
                display_time(stats.mad_ns),
                display_time(stats.p95_ns as f64),
                display_time(stats.min_ns as f64),
                display_time(stats.max_ns as f64),
            )?;
            if let Some(ratio) = bench.relative_to_first {
                writeln!(out, "  Median time {ratio:.3}x the first command")?;
            }
            if let Some(rate) = bench.median_mib_per_second() {
                writeln!(out, "  {rate:.2} MiB/s at the median")?;
            }
        }
        Ok(())
    }
}

pub(crate) fn display_time(nanos: f64) -> String {
    if nanos >= NANOS_PER_SECOND {
        format!("{:.3} s", nanos / NANOS_PER_SECOND)
    } else if nanos >= 1_000_000.0 {
        format!("{:.3} ms", nanos / 1_000_000.0)
    } else if nanos >= 1_000.0 {
        format!("{:.3} µs", nanos / 1_000.0)
    } else {
        format!("{nanos:.1} ns")
    }
}

#[derive(Serialize)]
pub struct Benchmark {
    pub(crate) label: String,
    pub(crate) samples_ns: Vec<u64>,
    pub(crate) statistics: Statistics,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) relative_to_first: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes_per_sample: Option<usize>,
}

impl Benchmark {
    pub fn new(label: String, samples_ns: Vec<u64>, bytes_per_sample: Option<usize>) -> Self {
        let statistics = Statistics::new(&samples_ns);
        Self {
            label,
            samples_ns,
            statistics,
            relative_to_first: None,
            bytes_per_sample,
        }
    }

    pub(crate) fn median_mib_per_second(&self) -> Option<f64> {
        let bytes = self.bytes_per_sample?;
        let median = self.statistics.median_ns;
        if median > 0.0 {
            Some(bytes as f64 / BYTES_PER_MIB / (median / NANOS_PER_SECOND))
        } else {
            None
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Statistics {
    pub(crate) median_ns: f64,
    pub(crate) mad_ns: f64,
    pub(crate) p95_ns: u64,
    pub(crate) min_ns: u64,
    pub(crate) max_ns: u64,
}

impl Statistics {
    fn new(samples: &[u64]) -> Self {
        let mut ordered = samples.to_vec();
        ordered.sort_unstable();
        let median_ns = median(ordered.len(), |index| ordered[index] as f64);
        let mut deviations: Vec<_> = ordered
            .iter()
            .map(|&time| (time as f64 - median_ns).abs())
            .collect();
        deviations.sort_unstable_by(f64::total_cmp);
        let mad_ns = median(deviations.len(), |index| deviations[index]);
        let p95 = (95 * ordered.len()).div_ceil(100) - 1;
        Self {
            median_ns,
            mad_ns,
            p95_ns: ordered[p95],
            min_ns: ordered[0],
            max_ns: ordered[ordered.len() - 1],
        }
    }
}

fn median(count: usize, at: impl Fn(usize) -> f64) -> f64 {
    f64::midpoint(at((count - 1) / 2), at(count / 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn robust_statistics_keep_outliers_without_shifting_the_center() {
        let stats = Statistics::new(&[12, 1000, 10, 14]);
        assert_eq!(stats.median_ns, 13.0);
        assert_eq!(stats.mad_ns, 2.0);
        assert_eq!(stats.p95_ns, 1000);
        assert_eq!((stats.min_ns, stats.max_ns), (10, 1000));
    }

    #[test]
    fn nearest_rank_p95_and_single_sample() {
        assert_eq!(Statistics::new(&(1..=20).collect::<Vec<_>>()).p95_ns, 19);
        let stats = Statistics::new(&[5]);
        assert_eq!(stats.median_ns, 5.0);
        assert_eq!(stats.mad_ns, 0.0);
        assert_eq!(stats.p95_ns, 5);
    }
}
