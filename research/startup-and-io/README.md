<p align="center"><img src="../../.github/wiz-mark.svg" width="64" height="64" alt="BenchWiz"></p>

# Command startup and temporary-file I/O

[BenchWiz](../../README.md)

Measurements were taken on December 14, 2026 using BenchWiz 0.1.0, release profile, Rust 1.100.1, x86-64 Windows GNU. The host ran Windows 11 25H2 build 26200.9711 on an AMD Ryzen 5 3600 with 32 GiB RAM. The I/O target was NTFS on a Kingston A2000 NVMe SSD. This is a desktop measurement with ambient background load.

Run these commands from the BenchWiz directory to reproduce the measurements.

```powershell
cargo build --locked --release
$env:PATH = "$(Join-Path $PWD 'target/release');$env:PATH"
benchwiz compare --warmup 10 --repeat 50 --json -- benchwiz --version ::: benchwiz --help
benchwiz io --directory . --size-mib 16 --warmup 5 --repeat 20 --json
```

The [command receipt](commands.json) compares launching the same executable with `--version` and `--help`. Both round orders were sampled, and the child output went to the null device. The measured interval starts before spawning the child and ends after the child exits, so it includes process startup and wait overhead.

The [I/O receipt](io.json) records writing and syncing a reproducible 16 MiB buffer to an exclusive temporary file, followed by an immediate read. Temporary-file creation, truncation, positioning and fixture preparation are outside the timed intervals. The read can be served by the OS page cache. The write measures what the OS reports through `sync_data` on this filesystem.

| Workload | Median | MAD | p95 |
| --- | ---: | ---: | ---: |
| `benchwiz --version` | 242.04 ms | 85.14 ms | 1,010.45 ms |
| `benchwiz --help` | 251.19 ms | 71.24 ms | 650.34 ms |
| 16 MiB write + sync | 22.40 ms | 2.32 ms | 37.19 ms |
| 16 MiB immediate read | 4.72 ms | 0.46 ms | 6.95 ms |

The two command medians differ by 9.15 ms while both median absolute deviations exceed 70 ms. The raw samples show the variability of process startup on this host during the measurement.

![Command startup and temporary-file measurements. Dots show individual samples. Diamonds show medians.](timings.svg)

To regenerate the figure from the receipts, run `python research/startup-and-io/plot.py` with Matplotlib installed.
