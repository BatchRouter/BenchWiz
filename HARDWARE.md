# BenchWiz hardware suite

Open **benchwiz-desktop** or run `bwiz desktop`. To build from source, use `cargo build --locked --release --bins`. The app needs no account, network connection or administrator rights.

## Try a run

1. Edit **Profile** if you want to use a name like “Studio PC” or “Quiet mode”. Close competing workloads and use the same power settings for comparisons.
2. Choose **1080p**, **1440p** (default), **4K** or **Extreme** and select **Run full test** for all ten tests. Allow roughly a minute per standard pass or two minutes for Extreme, depending on graphics speed and display refresh. **Customize** lets you select any combination, including a single animated scene. Each component also has a one-click shortcut.
3. Keep the window visible during GPU tests. **Esc** cancels without recording a score. A disk flush or a graphics batch already in progress can take a moment to return.
4. Open **History** to revisit results. Choose a baseline with **Compare with**. Each row shows the measured rate, the baseline rate if available, and the percentage change. Higher is better for every test.
5. Select three or five passes for a repeatability check. Each pass runs every selected test once. The result uses the median of each test. The consistency percentage divides the slowest rate by the fastest for that test. Review **All passes** for individual rates. This can reveal variation under load but cannot certify long-term stability.

**Tools** opens the command timer, rotating command comparisons and configurable file I/O tests. Those tools have separate reports and do not affect hardware scores.

## 4K Extreme

Select **Extreme** and **Run GPU tests** to push the graphics card for 20 measured seconds per scene. Extreme uses the same 3840 × 2160 target as 4K. It adds work to each frame and runs for longer. Low frame rates are expected even on fast hardware. Start with one pass. Keep the computer ventilated and use **Esc** to stop.

- **Ember Strait** combines two samples per pixel with fine terrain displacement, extra shading, refraction and shoreline foam.
- **Ion Orrery** combines four samples per pixel, traces up to four surface interactions per ray and adds helical light guides around the rings.
- **Verdant Array** submits 307,200 animated hexagonal crystals with recessed caps and 12 moving lights. Each frame submits 16,588,800 triangles before clipping and depth testing.

The CPU, memory and storage workloads stay the same. Standard 4K and Extreme have separate rankings and comparison lists, even though their pixel dimensions match.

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

Each CPU multiply-add counts as one update. Memory access rates include the cache hierarchy. The storage suite writes at most 320 MiB per pass (1,600 MiB for five passes) in the OS temporary directory, including warmup and the read fixture. The temporary files are removed automatically. Buffered read rates can reflect RAM speed. Use **Tools → File I/O** to pick another drive.

CPU, memory and storage stages use roughly three measured seconds after warmup. The write test also has a 256 MiB cap. Throughput divides total work by measured elapsed time. The line chart shows recent sample rates, with the final rate calculated over the whole stage.

GPU tests require hardware-accelerated OpenGL 3.3 or OpenGL ES 3.0. They render into a fixed color and depth target at 1920 × 1080, 2560 × 1440 or 3840 × 2160, then scale to the window. A 4K monitor is optional. Each scene uses at least 500 ms of warmup and eight seconds of completed rendering work on standard presets or 20 seconds on Extreme. The timer brackets batches with graphics synchronization. It includes CPU submission and synchronization, excludes window presentation and the UI, and reports total completed frames per measured second. The preview refresh rate can differ from the measured FPS. The live chart shows average milliseconds per frame in each recent batch. A software renderer or a failed test cannot produce a full system score.

## Scores and sharing

BenchWiz divides each rate by the reference above, takes the geometric mean within each component and multiplies by 1,000 for the component score. The system score uses the geometric mean of the four unrounded component ratios × 1,000. Each component has equal weight. The reference rates define a fixed scale based on initial desktop measurements and a 60 FPS target. They are not percentiles. Drivers, system load, cache, compiler and power limits can all change the results.

**Leaderboard** ranks complete runs on this computer. Select **Export JSON** in a report to share it with a friend. The file contains the suite version, profile, timestamp, CPU and GPU labels, memory size, preset, selected tests, measurements for each pass and import status. **Import run** recomputes scores from the file. Imported results are unverified, since anyone can edit a file. **Local only** hides imports. No results upload automatically.

Only complete runs qualify for the overall ranking. Choose the same preset and pass count on the leaderboard to compare runs. The comparison menu also requires the same test selection. A failed pass leaves that test incomplete and prevents a system score. The earlier 720p preview used a different suite and its files stay separate. A partial run can still earn scores for completed components. Debug builds have separate files and a separate suite ID. History holds up to 1,000 runs. Open a report and confirm **Remove** to free space. If another window changes history, export any unsaved result, reload history and import the saved copy.

On the first successful history change, the 0.5 preview carries your 0.4 results into a new file and leaves the original `history-v2.json` unchanged. The two histories then evolve independently. Export and import JSON to transfer later runs. Standard results use the v2 sharing format. Extreme results require v3 support.

| Platform | Release history |
| --- | --- |
| Windows | `%LOCALAPPDATA%\BenchWiz\history-v3.json` |
| macOS | `~/Library/Application Support/BenchWiz/history-v3.json` |
| Linux | `$XDG_DATA_HOME/BenchWiz/history-v3.json` or `~/.local/share/BenchWiz/history-v3.json` |
