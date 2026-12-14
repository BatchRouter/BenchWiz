<h1 align="center"><img src="docs/assets/benchwiz.svg" width="48" height="48" alt=""><br>BenchWiz</h1>

Time commands and temporary-file I/O, compare repeated runs, and save the raw measurements. Built by [BatchRouter](https://batchrouter.com).

[Product site](https://batchrouter.github.io/BenchWiz/) · [Documentation](https://batchrouter.github.io/DocWiz/benchwiz/) · [Releases](https://github.com/BatchRouter/BenchWiz/releases) · [Source](https://github.com/BatchRouter/BenchWiz)

## Install

The installers download the v0.1.0 portable package and verify its SHA-256 checksum. Use the [release page](https://github.com/BatchRouter/BenchWiz/releases/tag/v0.1.0) for release notes and packaged assets.

**Windows x64, 64-bit PowerShell**

```powershell
Invoke-WebRequest https://batchrouter.github.io/BenchWiz/install.ps1 -OutFile install.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 v0.1.0
& "$env:LOCALAPPDATA\BenchWiz\benchwiz.exe" --version
```

**macOS Intel or Apple Silicon and Linux x64, POSIX shell and curl**

```sh
curl -fsSLo install.sh https://batchrouter.github.io/BenchWiz/install.sh
sh ./install.sh v0.1.0
"${XDG_BIN_HOME:-$HOME/.local/bin}/benchwiz" --version
```

Add `%LOCALAPPDATA%\BenchWiz` on Windows or `${XDG_BIN_HOME:-$HOME/.local/bin}` on macOS and Linux to `PATH` to run `benchwiz` by name. With Rust installed, run `cargo install --locked --path .` from a checkout to install into Cargo's binary directory.

**Portable downloads**

[Windows x64 ZIP](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.0/benchwiz-0.1.0-x86_64-pc-windows-msvc.zip) · [macOS Intel tar.gz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.0/benchwiz-0.1.0-x86_64-apple-darwin.tar.gz) · [macOS Apple Silicon tar.gz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.0/benchwiz-0.1.0-aarch64-apple-darwin.tar.gz) · [Linux x64 tar.gz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.0/benchwiz-0.1.0-x86_64-unknown-linux-gnu.tar.gz) · [SHA256SUMS](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.0/SHA256SUMS)

## Quick start

```sh
benchwiz run --warmup 2 --repeat 10 -- benchwiz --version
benchwiz compare --repeat 20 -- benchwiz --version ::: benchwiz --help
benchwiz io --directory . --size-mib 16
benchwiz io --json
```

The first `--` ends BenchWiz’s options. Everything after it is the program and the arguments to pass. In comparisons, a standalone `:::` starts another command. Quote paths and individual arguments as your terminal requires.

## Features

- **Command timing.** Includes launching the executable and waiting for it to exit. Commands inherit the current directory and environment and use the OS null device for stdin, stdout and stderr. BenchWiz passes arguments directly to the executable. On Windows, use a native `.exe` or `.com` executable, including names with the `.exe` extension omitted.
- **Repeated comparisons.** Each command runs once per round, with the starting command rotating each round. The default is two warmups followed by ten recorded samples per command. Use `--warmup 0 --repeat 1` for one run without a BenchWiz warmup.
- **Robust statistics.** Reports the median, median absolute deviation (MAD), nearest-rank 95th percentile and range. A comparison’s median ratio uses the first command as the baseline, so a ratio of 0.8 means 20% less elapsed time.
- **File I/O.** Writes and syncs deterministic data, seeks back, then reads it immediately through the filesystem cache. BenchWiz uses an exclusive OS-managed temporary file in the specified directory, or the OS temp directory by default. File size defaults to 16 MiB and accepts 1–256 MiB. The file is released automatically when the handle closes.
- **JSON results.** `--json` emits one report with all recorded durations in nanoseconds. Operational errors go to stderr with exit status 1. Command-line syntax errors use status 2. A failed child aborts the run before a report is emitted.

The [CLI reference and report format](https://batchrouter.github.io/DocWiz/benchwiz/) cover all options and report fields. Run `benchwiz compare --help` for the installed version’s usage.

## Research and benchmarks

The [startup and file I/O measurements](research/startup-and-io/README.md) include the hardware, commands, raw samples and timing methodology.

![Samples and medians for command startup and 16 MiB temporary-file I/O](research/startup-and-io/timings.svg)

## Build from source

Use Rust 1.85 or later and the native linker for your target. Run these commands from the repository root.

```sh
cargo build --release --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## The Wiz family

BenchWiz times workloads you run from a terminal. Find the other tools in [StartWiz](https://batchrouter.github.io/StartWiz/), the shared development workspace in [CoreWiz](https://github.com/BatchRouter/CoreWiz), and manuals in [DocWiz](https://batchrouter.github.io/DocWiz/).

## License

[Apache License 2.0](LICENSE).
