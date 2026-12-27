<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">BenchWiz</h1>
<p align="center">Benchmark CPU, GPU, memory and storage, compare scores, or time commands and file I/O.</p>

The stable desktop app includes ten hardware tests with live 3D scenes at 1080p, 1440p or 4K. The **0.5 preview** adds 4K Extreme and 17 advanced tests. Fly through the same city on DirectX 12 and Vulkan, try hardware ray tracing and mesh shaders, or measure GPU memory, AI, video, storage and CPU workloads.

Build this preview with `cargo build --locked --release --bins` and open `target/release/benchwiz-desktop`. Choose **Run all 27** for a combined score or **Advanced** to run individual tests. Full coverage requires compatible NVIDIA hardware on Windows x64 and FFmpeg. [Hardware guide and scoring](HARDWARE.md).

<details>
<summary>Find a 0.5.0 preview archive in a CI build</summary>

Open a successful [build](https://github.com/BatchRouter/BenchWiz/actions/workflows/build.yml) for this revision and download its artifacts while they are available. After extracting the artifact, create an empty folder named `preview`. Run the matching command from the archive folder to unpack the binaries there. On macOS these archives contain the terminal tools only.

| System | x64 | ARM64 |
| --- | --- | --- |
| Windows | `tar -xf ./benchwiz-0.5.0-x86_64-pc-windows-msvc.zip -C ./preview` | `tar -xf ./benchwiz-0.5.0-aarch64-pc-windows-msvc.zip -C ./preview` |
| macOS | `tar -xf ./benchwiz-0.5.0-x86_64-apple-darwin.tar.gz -C ./preview` | `tar -xf ./benchwiz-0.5.0-aarch64-apple-darwin.tar.gz -C ./preview` |
| Linux | `tar -xf ./benchwiz-0.5.0-x86_64-unknown-linux-gnu.tar.gz -C ./preview` | `tar -xf ./benchwiz-0.5.0-aarch64-unknown-linux-gnu.tar.gz -C ./preview` |

</details>

## Install the stable release

**[Download the universal installer for BenchWiz (.ewz)](https://github.com/BatchRouter/StartWiz/releases/latest/download/StartWiz-Setup.ewz)**

Windows, macOS and Linux, on x64 and ARM64.

Open the file with [ExeWiz](https://batchrouter.github.io/ExeWiz/). In StartWiz, tick BenchWiz and choose Install. You can also use a native download below. [Installer SHA-256 checksums](https://github.com/BatchRouter/StartWiz/releases/latest/download/SHA256SUMS)


---

**Windows x64 · PowerShell with [Scoop](https://scoop.sh/)**

```powershell
scoop install https://raw.githubusercontent.com/BatchRouter/StartWiz/main/bucket/benchwiz.json
```

**macOS and Linux · Terminal**

```sh
installer=$(curl -q -fsSL --proto '=https' --proto-redir '=https' https://batchrouter.github.io/BenchWiz/install.sh) && [ -n "$installer" ] && sh -c "$installer" sh v0.4.0
```

<details>
<summary>Portable archives, standalone Windows installer, and PATH</summary>

Download and run the standalone Windows installer from a folder where you can save the script. [Read the installer](https://batchrouter.github.io/BenchWiz/install.ps1).

```powershell
Invoke-WebRequest 'https://batchrouter.github.io/BenchWiz/install.ps1' -UseBasicParsing -OutFile install.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 v0.4.0
```

The standalone Windows installer creates the BenchWiz Start menu shortcut and adds the install directory to your user PATH. Open a new terminal, or pass `-NoPath` when you want to manage PATH yourself. Add `${XDG_BIN_HOME:-$HOME/.local/bin}` to `PATH` on macOS and Linux to run `bwiz` by name. With Rust installed, run `cargo install --locked --path .` from a checkout to install into Cargo's binary directory.

The scripts are also in each release: [install.sh](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/install.sh) and [install.ps1](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/install.ps1).

</details>

### Downloads

| System | Installer | Without installing |
| --- | --- | --- |
| Every system, with [ExeWiz](https://github.com/BatchRouter/ExeWiz) | [BenchWiz-Setup.ewz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/BenchWiz-Setup.ewz) |  |
| Windows x64 | [Setup](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-windows-x64-setup.exe) | [ZIP](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-0.4.0-x86_64-pc-windows-msvc.zip) |
| Windows ARM64 | [Setup](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-windows-arm64-setup.exe) | [ZIP](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-0.4.0-aarch64-pc-windows-msvc.zip) |
| macOS 11 or later | [Disk image](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-macos-universal.dmg), [Package](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-macos-universal.pkg) | [Apple silicon](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-0.4.0-aarch64-apple-darwin.tar.gz), [Intel](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-0.4.0-x86_64-apple-darwin.tar.gz) |
| Linux x64 | [DEB](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-linux-x64.deb), [RPM](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-linux-x64.rpm) | [AppImage](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-linux-x64.AppImage), [tar.gz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-0.4.0-x86_64-unknown-linux-gnu.tar.gz) |
| Linux ARM64 | [DEB](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-linux-arm64.deb), [RPM](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-linux-arm64.rpm) | [AppImage](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-linux-arm64.AppImage), [tar.gz](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/benchwiz-0.4.0-aarch64-unknown-linux-gnu.tar.gz) |

The Windows setup, DEB and RPM put BenchWiz in the app menu and `bwiz` on your `PATH`. On macOS the disk image and the package have the app. The package also puts the commands on your `PATH`, and the archives have the commands only. [SHA256SUMS](https://github.com/BatchRouter/BenchWiz/releases/download/v0.4.0/SHA256SUMS) lists the checksum of every file. The programs are not signed by Microsoft or Apple, so your system can warn when you open one. On Linux you need glibc 2.35 or later and OpenGL.

[Website](https://batchrouter.github.io/BenchWiz/) · [Downloads](https://github.com/BatchRouter/BenchWiz/releases) · [Docs](https://batchrouter.github.io/DocWiz/benchwiz/) · [Contribute](CONTRIBUTING.md)

## Quick start

### Desktop

Open **BenchWiz** from the Windows Start menu or run `bwiz desktop`. An interactive `bwiz` with no arguments also opens the app.

- **Benchmarks** runs the full hardware suite, one component or a custom selection. **History** compares individual measurements. **Leaderboard** ranks complete runs and accepts shared JSON results.
- Open **Tools** for the original benchmarks. **Command** times one executable. **Compare** rotates the order of two or more commands. Enter the executable and each literal argument in its own field.
- **File I/O** measures a synced write and immediate read in the directory and file size you choose. The OS temporary directory is the default.
- Set warmups and trials, then run. Compare the sample distributions, median, MAD, p95, range and file throughput. Export JSON to save the complete report with every sample.
- Press **Ctrl+Enter** to run, **Esc** to cancel, and **Ctrl+E** to export. On macOS, use **Command** for the run and export shortcuts. Cancellation stops the measured command or waits for the current I/O call to return.

### Terminal

```sh
bwiz --help
bwiz run --warmup 2 --repeat 10 -- bwiz --version
bwiz compare --repeat 20 -- bwiz --version ::: bwiz --help
bwiz io --directory . --size-mib 16
bwiz io --json
```

The first `--` ends BenchWiz's options. Everything after it is the program and the arguments to pass. In comparisons, a standalone `:::` starts another command. Quote paths and individual arguments as your terminal requires. Existing scripts can continue using `benchwiz`.

## Features

- **Command timing.** Includes launching the executable and waiting for it to exit. Commands inherit the current directory and environment and use the OS null device for stdin, stdout and stderr. BenchWiz passes arguments directly to the executable. On Windows, use a native `.exe` or `.com` executable, including names with the `.exe` extension omitted.
- **Repeated comparisons.** Each command runs once per round, with the starting command rotating each round. The default is two warmups followed by ten recorded samples per command. Use `--warmup 0 --repeat 1` for one run without a BenchWiz warmup.
- **Robust statistics.** Reports the median, median absolute deviation (MAD), nearest-rank 95th percentile and range. A comparison’s median ratio uses the first command as the baseline, so a ratio of 0.8 means 20% less elapsed time.
- **File I/O.** Writes and syncs deterministic data, seeks back, then reads it immediately through the filesystem cache. BenchWiz uses an exclusive OS-managed temporary file in the specified directory, or the OS temp directory by default. File size defaults to 16 MiB and accepts 1–256 MiB. The file is released automatically when the handle closes. On Linux the temp directory is often held in memory (tmpfs). The result names then say so, and `--directory` picks a folder on the disk you want to measure.
- **JSON results.** `--json` emits one report with all recorded durations in nanoseconds. Operational errors go to stderr with exit status 1. Command-line syntax errors use status 2. A failed child aborts the run before a report is emitted.

The [CLI reference and report format](https://batchrouter.github.io/DocWiz/benchwiz/) cover all options and report fields. Run `bwiz compare --help` for the installed version’s usage.

## Research and benchmarks

The [startup and file I/O measurements](research/startup-and-io/README.md) include the hardware, commands, raw samples and timing methodology.

![Samples and medians for command startup and 16 MiB temporary-file I/O](research/startup-and-io/timings.svg)

## Build from source

Use Rust 1.92 or later and the native linker for your target. On Linux, desktop builds need development libraries for EGL, OpenGL, X11, Wayland and xkbcommon. The desktop uses X11 or Wayland with OpenGL and the desktop file chooser portal. Run these commands from the repository root.

```sh
cargo build --release --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Build a terminal-only binary pair with `cargo build --release --locked --no-default-features`.

To see changes in the window while you write them, use [live mode](https://github.com/BatchRouter/CoreWiz/blob/dev/AI/instructions/live.md) from CoreWiz.

## The Wiz family

BenchWiz measures repeated command runs and file I/O. Find the other tools in [StartWiz](https://batchrouter.github.io/StartWiz/), the shared development workspace in [CoreWiz](https://github.com/BatchRouter/CoreWiz), and manuals in [DocWiz](https://batchrouter.github.io/DocWiz/).

## License

[Apache License 2.0](LICENSE).
