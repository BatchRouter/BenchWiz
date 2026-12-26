# BenchWiz hardware suite

Open **benchwiz-desktop** or run `bwiz desktop`. For this preview, build from source with `cargo build --locked --release --bins`. The app needs no account, network connection or administrator rights.

## Try a run

1. Edit **Profile** if you want to use a name like “Studio PC” or “Quiet mode”. Close competing workloads and use the same power settings for comparisons.
2. Select **Run full test** for all ten tests. Allow roughly a minute, depending on graphics speed and display refresh. **Customize** lets you select any combination, including a single animated scene. Each component also has a one-click shortcut.
3. Keep the window visible during GPU tests. **Esc** cancels without recording a score. A disk flush or a graphics batch already in progress can take a moment to return.
4. Open **History** to revisit results. Choose a baseline with **Compare with**. Each row shows the measured rate, the baseline rate if available, and the percentage change. Higher is better for every test.
5. For a repeatability check, run three times after the machine has warmed up. Compare the middle result, and check individual rates if the spread seems large.

**Tools** opens the command timer, rotating command comparisons and configurable file I/O tests. Those tools have separate reports and do not affect hardware scores.

## What's measured

| Component | Test | Workload | 1,000-point reference |
| --- | --- | --- | ---: |
| CPU | Single-core compute | Eight independent streams of double-precision multiply-adds on one thread | 4,000 Mops/s |
| CPU | Multi-core compute | Same workload, up to 64 available logical processors | 32,000 Mops/s |
| CPU | Image filtering | Sobel edge detection on 1,024 × 1,024 grayscale images | 1,400 MP/s |
| Memory | Memory bandwidth | Copy 64 MiB buffers, counting bytes read and written | 16 GB/s |
| Memory | Random access | Traverse a single shuffled cycle of dependent 32-bit indices in 64 MiB | 7 million accesses/s |
| Storage | Synced write | Sequential 16 MiB batches with a data flush after each | 1,000 MB/s |
| Storage | Buffered read | Repeatedly read a newly written 64 MiB file through the OS cache | 2,000 MB/s |
| GPU | Ember Strait | Volcanic coastline, atmospheric lighting and water | 60 FPS |
| GPU | Ion Orrery | Ray-marched metallic surfaces, orbital motion and reflections | 60 FPS |
| GPU | Verdant Array | 76,800 instanced pillars with animated geometry, depth and lighting | 60 FPS |

Each CPU multiply-add counts as one update. Memory access rates include the cache hierarchy. The storage suite writes at most 320 MiB in the OS temporary directory, including warmup and the read fixture. The temporary files are removed automatically. Buffered read rates can reflect RAM speed. Use **Tools → File I/O** to pick another drive.

CPU, memory and storage stages use roughly three measured seconds after warmup. The write test also has a 256 MiB cap. Throughput divides total work by measured elapsed time. The line chart shows recent sample rates, with the final rate calculated over the whole stage.

GPU tests require hardware-accelerated OpenGL 3.3 or OpenGL ES 3.0. They run in a fixed 1280 × 720 color and depth target, then scale to the window. Each scene uses 350 ms of warmup and five seconds of completed rendering work. The timer brackets batches with graphics synchronization. It includes CPU submission and synchronization, excludes window presentation and the UI, and reports total completed frames per measured second. The preview refresh rate can differ from the measured FPS. A software renderer or a failed test cannot produce a full system score.

## Scores and sharing

BenchWiz divides each rate by the reference above, takes the geometric mean within each component and multiplies by 1,000 for the component score. The system score uses the geometric mean of the four unrounded component ratios × 1,000. Each component has equal weight. The reference rates define a fixed scale based on initial desktop measurements and a 60 FPS target. They are not percentiles. Drivers, system load, cache, compiler and power limits can all change the results.

**Leaderboard** ranks complete runs on this computer. Select **Export JSON** in a report to share it with a friend. The file contains the suite version, profile, timestamp, CPU and GPU labels, memory size, measurements and import status. **Import run** recomputes scores from the file. Imported results are unverified, since anyone can edit a file. **Local only** hides imports. No results upload automatically.

Only complete v1 runs qualify for the overall ranking. A partial run can still earn scores for completed components. Debug builds have separate files and a separate suite ID. History holds up to 1,000 runs. Open a report and confirm **Remove** to free space. If another window changes history, export any unsaved result, reload history and import the saved copy.

| Platform | Release history |
| --- | --- |
| Windows | `%LOCALAPPDATA%\BenchWiz\history-v1.json` |
| macOS | `~/Library/Application Support/BenchWiz/history-v1.json` |
| Linux | `$XDG_DATA_HOME/BenchWiz/history-v1.json` or `~/.local/share/BenchWiz/history-v1.json` |
