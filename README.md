<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">BenchWiz</h1>
<p align="center">Time a command twice, then find out whether the difference holds across twenty runs.</p>

## Install

**[Download the universal installer for BenchWiz (.ewz)](https://github.com/BatchRouter/StartWiz/releases/latest/download/BenchWiz-Setup.ewz)**

Windows x64 · macOS Intel and Apple Silicon · Linux x64.

Open the file with [ExeWiz](https://github.com/BatchRouter/ExeWiz). StartWiz opens with BenchWiz selected and downloads it after you confirm. The ExeWiz preview runs on Windows and Linux x64. For macOS or ARM64, use the native downloads below. [Installer SHA-256 checksums](https://github.com/BatchRouter/StartWiz/releases/latest/download/SHA256SUMS)

---

**Windows x64 · PowerShell with [Scoop](https://scoop.sh/)**

```powershell
scoop install https://raw.githubusercontent.com/BatchRouter/StartWiz/main/bucket/benchwiz.json
```

**macOS Intel or Apple Silicon and Linux x64 · Terminal**

```sh
installer=$(curl -q -fsSL --proto '=https' --proto-redir '=https' https://batchrouter.github.io/BenchWiz/install.sh) && [ -n "$installer" ] && sh -c "$installer" sh v0.1.1
```

<details>
<summary>Portable archives, standalone Windows installer, and PATH</summary>

Download and run the standalone Windows installer from a folder where you can save the script. [Read the installer](https://batchrouter.github.io/BenchWiz/install.ps1).

```powershell
Invoke-WebRequest 'https://batchrouter.github.io/BenchWiz/install.ps1' -UseBasicParsing -OutFile install.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 v0.1.1
```

Add `%LOCALAPPDATA%\BenchWiz` to PATH after using the standalone Windows installer. Add `${XDG_BIN_HOME:-$HOME/.local/bin}` to `PATH` on macOS and Linux to run `benchwiz` by name. With Rust installed, run `cargo install --locked --path .` from a checkout to install into Cargo's binary directory.

**Portable downloads**

[Windows x64 ZIP](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.1/benchwiz-0.1.1-x86_64-pc-windows-msvc.zip) · [macOS Intel tar.gz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.1/benchwiz-0.1.1-x86_64-apple-darwin.tar.gz) · [macOS Apple Silicon tar.gz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.1/benchwiz-0.1.1-aarch64-apple-darwin.tar.gz) · [Linux x64 tar.gz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.1/benchwiz-0.1.1-x86_64-unknown-linux-gnu.tar.gz) · [SHA256SUMS](https://github.com/BatchRouter/BenchWiz/releases/download/v0.1.1/SHA256SUMS)

</details>

[Website](https://batchrouter.github.io/BenchWiz/) · [Downloads](https://github.com/BatchRouter/BenchWiz/releases) · [Docs](https://batchrouter.github.io/DocWiz/benchwiz/) · [Contribute](CONTRIBUTING.md)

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
