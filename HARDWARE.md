# BenchWiz hardware suite

Open **benchwiz-desktop** or run `bwiz desktop`. To build from source, use `cargo build --locked --release --bins`. The app needs no account, network connection or administrator rights.

## Try a run

1. Edit **Profile** if you want to use a name like “Studio PC” or “Quiet mode”. Close competing workloads and use the same power settings for comparisons.
2. Choose **1080p**, **1440p** (default), **4K** or **Extreme** for the three standard graphics scenes. **Run all 27** runs the ten standard tests followed by the 17 advanced tests. Allow about three minutes per pass, or four with Extreme. **Standard 10** runs just the original suite. **Customize** selects standard tests and **Advanced** selects advanced tests. You can also run a single test or a group.
3. Keep the window visible during GPU tests. **Esc** discards the unfinished suite. A disk flush or a graphics batch already in progress can take a moment to return. In a combined run the standard result saves before the advanced tests start.
4. Open **History** to revisit results. **All runs** shows combined runs once. Use **Standard** to access their ten-test reports and choose a baseline with **Compare with**. Each row shows the measured rate, the baseline rate if available, and the percentage change. Higher is better for every test.
5. Select three or five passes for a repeatability check. Each pass runs every selected test once. The result uses the median of each test. The consistency percentage divides the slowest rate by the fastest for that test. Review **All passes** for individual rates. This can reveal variation under load but cannot certify long-term stability.

**Tools** opens the command timer, rotating command comparisons and configurable file I/O tests. Those tools have separate reports and do not affect hardware scores.

## 4K Extreme

Select **Extreme** and **Run GPU tests** to push the graphics card for 20 measured seconds per scene. Extreme uses the same 3840 × 2160 target as 4K. It adds work to each frame and runs for longer. Low frame rates are expected even on fast hardware. Start with one pass. Keep the computer ventilated and use **Esc** to stop.

- **Ember Strait** combines two samples per pixel with fine terrain displacement, extra shading, refraction and shoreline foam.
- **Ion Orrery** combines four samples per pixel, traces up to four surface interactions per ray and adds helical light guides around the rings.
- **Verdant Array** submits 307,200 animated hexagonal crystals with recessed caps and 12 moving lights. Each frame submits 16,588,800 triangles before clipping and depth testing.

The CPU, memory and storage workloads stay the same. Standard 4K and Extreme have separate rankings and comparison lists, even though their pixel dimensions match.

## Standard tests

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

## Advanced tests

The four new scenes render offscreen at **2560 × 1440** for every preset. Resizing the window only changes the scaled preview. The timer includes command recording, submission and waiting for the GPU. It excludes preview readback and presentation. Each scene gets at least 350 ms of warmup and six measured seconds. Compare the first two rows to see how the two drivers and APIs handle the same scene on your PC. This comparison applies to this workload.

| Test | Workload | 1,000-point reference |
| --- | --- | ---: |
| DirectX 12 | Solar Arcade city flythrough on Windows | 60 FPS |
| Vulkan | Same city geometry, shaders and camera path | 60 FPS |
| Ray tracing | Prism Arcade mirrors and shadows using Vulkan hardware ray queries | 60 FPS |
| Mesh shaders | Solar Dunes terrain generated by Vulkan mesh shaders | 60 FPS |
| GPU compute | Tiled FP32 gravity calculation for 8,192 particles | 100 billion pairs/s |
| VRAM stream | GPU buffer reads and writes across 256 MiB | 300 GB/s |
| VRAM chase | Dependent pointer reads in a shuffled 64 MiB GPU buffer | 5 million reads/s |
| Host upload | System RAM to GPU transfers in 32 MiB blocks, including staging | 10 GB/s |
| Tensor cores | Dense FP16 matrix products with FP32 accumulation | 30 TFLOPS |
| Image inference | Three FP32 convolution layers on 128 × 128 images, synthetic weights, CPU reference check | 4,000 images/s |
| H.264 encode | 1,800 synthetic 1080p frames through NVENC at P4 and 8 Mbit/s | 240 FPS |
| H.264 decode | 3,600 1080p frames through NVDEC, output kept on the GPU | 480 FPS |
| Compression | Single-thread DEFLATE on 1 MiB of mixed data with a round-trip check | 40 MB/s |
| Audio processing | CPU filter with 128 taps on synthetic PCM, no playback | 30 million samples/s |
| CPU cache | Dependent reads through a shuffled 16 KiB working set | 400 million reads/s |
| Random write | One 4 KiB write at a time followed by a data flush on the temporary drive | 3,000 IOPS |
| TCP loopback | 64-byte echoes on 127.0.0.1, measuring the local network stack only | 30,000 trips/s |

Compute, memory and inference use Vulkan or Metal on macOS. Their throughput includes synchronization. Buffer rates can reflect caches and shared memory. The Tensor Core test requires Windows x64 and an NVIDIA Ampere or newer GPU with its driver. The video tests require FFmpeg on PATH with lavfi and NVIDIA codec support. Decode also uses libx264 to create a temporary input clip before timing. Video tests stop after 30 seconds without frame progress. Tensor work runs in a separate process with a 30-second limit so the app can cancel an unresponsive worker. The app downloads nothing. Random write adds up to 48 MiB of writes per pass and the video fixture uses about 8 MB or less.

### Reading advanced results

Open a report from **History**. Use **All passes** for individual measurements and hover over a rate for its reference. The median of one, three or five passes divided by its reference earns 1,000 points per unit. **Graphics** uses the geometric mean of the eight rendering, compute and memory ratios multiplied by 1,000. **Advanced** uses all 17 ratios. **Combined** is the rounded geometric mean of the Standard and Advanced integer scores. Each suite has equal weight.

Unavailable or failed tests show a reason. Every required test must finish for its score to qualify. For example, a PC without NVENC can still earn Graphics and Standard scores. Check the adapter names in the report on multi-GPU systems. Each backend selects a compatible device independently. A warning appears if DirectX and Vulkan report different adapter names. Identical names alone cannot distinguish multiple cards of the same model.

**History → Advanced & combined** keeps the last 100 local reports in `advanced-v1.json` beside the standard history file. **Leaderboard** opens on Combined and filters by score type and pass count, plus preset for combined runs. **Export JSON** saves detailed measurements and scores. Advanced reports are export-only. The standard importer accepts standard reports.

## Standard scores and sharing

BenchWiz divides each rate by the reference above, takes the geometric mean within each component and multiplies by 1,000 for the component score. The system score uses the geometric mean of the four unrounded component ratios × 1,000. Each component has equal weight. The reference rates define a fixed scale based on initial desktop measurements and a 60 FPS target. They are not percentiles. Drivers, system load, cache, compiler and power limits can all change the results.

**Leaderboard → Standard** ranks complete standard runs on this computer. Select **Export JSON** in a report to share it with a friend. The file contains the suite version, profile, timestamp, CPU and GPU labels, memory size, preset, selected tests, measurements for each pass and import status. **Import standard** recomputes scores from the file. Imported results are unverified, since anyone can edit a file. **Local only** hides imports. No results upload automatically.

Only complete runs qualify for the overall ranking. Choose the same preset and pass count on the leaderboard to compare runs. The comparison menu also requires the same test selection. A failed pass leaves that test incomplete and prevents a system score. BenchWiz treats any rate outside the history format’s range of 0.000001 to 10,000 times its reference as a failed measurement. Valid results from other tests can still be saved. The earlier 720p preview used a different suite and its files stay separate. A partial run can still earn scores for completed components. Debug builds have separate files and a separate suite ID. History holds up to 1,000 runs. Open a report and confirm **Remove** to free space. If another window changes history, export any unsaved result, reload history and import the saved copy.

On the first successful history change, BenchWiz 0.5 carries your 0.4 results into a new file and leaves the original `history-v2.json` unchanged. The two histories then evolve independently. Export and import JSON to transfer later runs. Standard results use the v2 sharing format. Extreme results require v3 support.

| Platform | Release history |
| --- | --- |
| Windows | `%LOCALAPPDATA%\BenchWiz\history-v3.json` |
| macOS | `~/Library/Application Support/BenchWiz/history-v3.json` |
| Linux | `$XDG_DATA_HOME/BenchWiz/history-v3.json` or `~/.local/share/BenchWiz/history-v3.json` |
