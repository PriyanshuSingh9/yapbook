# Yapbook UI Framework Comparison (Tauri v2 vs Rune vs GPUI-CE vs Slint vs Native Shell)

This directory contains the benchmark suite and measured comparison data for [Decision D-010](../../docs/decisions.md#d-010--evaluate-native-rust-ui-frameworks-rune-vs-gpui-to-replace-tauri-v2), expanded to evaluate five desktop UI architectures on an identical Yapbook workload: **Tauri v2 + React 19**, **Rune**, **GPUI-CE**, **Slint**, and **Native Shell (GTK3 via `gtk-rs`)**.

## 1. Overview & Decision Context

Per [D-010](../../docs/decisions.md#d-010--evaluate-native-rust-ui-frameworks-rune-vs-gpui-to-replace-tauri-v2), the shared benchmark core crate lives in [`yapbook-core/`](yapbook-core/src/lib.rs) ([Cargo.toml](yapbook-core/Cargo.toml)), and the Tauri v2 + React prototype was relocated to [`tauri/`](tauri/src/App.tsx) alongside four native Rust UI harnesses ([`rune/`](rune/src/main.rs), [`gpui/`](gpui/src/main.rs), [`slint/`](slint/src/main.rs), and [`native-shell/`](native-shell/src/main.rs)).

All five harnesses execute the same shared pipeline via [`load_benchmark_workload`](yapbook-core/src/workload.rs) on the committed benchmark chat export (`WhatsApp Chat with आंतरिक मित्र मंडल (antarik).txt`):

1. **Streaming parser** (`parse_whatsapp_file`): parses 125,597 non-system messages (`totalMessages`: `125597`).
2. **Single-pass analytics** (`compute_analytics`): aggregates member counts, active days, link/media/deleted counters, and the 7x24 UTC hourly activity heatmap.
3. **Session segmenter + signal gate** (`segment_sessions` with 1,800 s / 30-minute gap): produces `1,026` sessions (`totalSessions`), of which `637` pass the signal gate (`highSignalSessions`).
4. **Storyboard builder** (`build_default_comic_panels`): constructs `4` comic storyboard panels (`Opening Roll Call`, `Peak Signal Burst`, `Rapid Cross-Talk`, `Closing Punchline`) with positioned speech bubbles.

## 2. Test Harness Architecture & Parity

Each framework implements an identical 3-tab Yapbook UI and runs a deterministic 120-frame interaction workload orchestrated by [`bench.py`](bench.py), writing structured telemetry to [`results.json`](results.json).

### UI Parity Across Harnesses

| Component | Tauri v2 + React ([`tauri/`](tauri/src/App.tsx)) | Rune ([`rune/src/main.rs`](rune/src/main.rs)) | GPUI-CE ([`gpui/src/main.rs`](gpui/src/main.rs)) | Slint ([`slint/src/main.rs`](slint/src/main.rs)) | Native Shell (GTK3) ([`native-shell/src/main.rs`](native-shell/src/main.rs)) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Core data path | [`load_workload`](tauri/src-tauri/src/commands/workload.rs) via `tokio::task::spawn_blocking` + JSON IPC to WebKitGTK | Direct in-process `BenchmarkWorkload` in `AppState` (zero IPC, `#![forbid(unsafe_code)]`) | Direct in-process `BenchmarkWorkload` in `YapbookState` (zero IPC) | Direct in-process `BenchmarkWorkload` mapped into Slint `ModelRc` properties (zero IPC) | Direct in-process `BenchmarkWorkload` inside `gtk::Application` (zero IPC) |
| Tab 1: Overview & Heatmap | 4 metric cards, top 12 member bars, 7x24 CSS Grid heatmap with React hover state ([`OverviewTab.tsx`](tauri/src/components/OverviewTab.tsx)) | 4 metric cards, top 10 member bars, 7x24 grid heatmap (`hm-{day}-{hour}`) with `LiveText` hover updates | 4 metric cards, top 10 member bars, 7x24 grid heatmap with `.on_hover` callbacks | 4 metric cards, top 10 member bars, 7x24 `168`-cell heatmap with `TouchArea` `has-hover` readout | 4 metric cards, Cairo/Pango top-10 bar chart `gtk::DrawingArea`, interactive 7x24 heatmap `gtk::DrawingArea` |
| Tab 2: Sessions (1,026) | Search + `High-Signal Only` toggle; renders all 1,026 `<article>` nodes in DOM ([`SessionsTab.tsx`](tauri/src/components/SessionsTab.tsx)) | `All` / `High Signal Only` buttons + built-in `.virtual_rows` and `memo` per row | `All` / `High Signal Only` buttons + built-in `uniform_list` and `UniformListScrollHandle` | `All` / `High Signal Only` buttons + built-in `ListView` (`content-y` / `content-height`) | `All Sessions` / `High Signal Only` buttons + virtualized `gtk::TreeView` backed by `gtk::TreeModelFilter` and `gtk::ListStore` |
| Tab 3: Comic Canvas (4 panels) | 2x2 grid, `translate3d` bubble positioning, pointer capture drag ([`ComicCanvasTab.tsx`](tauri/src/components/ComicCanvasTab.tsx)) | 2x2 grid, `.on_drag` handler clamping bubble coordinates to `panel_bounds` | 2x2 grid, `canvas` dot-grid (`PaintQuad`), `on_mouse_down`/`move`/`up` drag clamping | 2x2 grid of `ComicPanelView` stages with `TouchArea` drag and `clamp_bubble_coords` | 2x2 `gtk::Grid` of `gtk::DrawingArea` stages using Cairo/Pango rendering and pointer drag clamping |

### 120-Frame Parity Workload

1. **Frames 0..29 (30 frames, Overview)**: activates Overview tab and cycles hover across 7x24 heatmap cells.
2. **Frames 30..74 (45 frames, Sessions)**: switches to Sessions tab, toggles `high_signal_only` ON at frame 35 (637 rows) and OFF at frame 42 (1,026 rows), and sweeps scroll through the session list (`scrollTop` in Tauri, `scroll_to_item_strict` in GPUI-CE, `tx.scroll_to_instant` / `rt.wheel` in Rune, `content-y` in Slint, and `vadjustment().set_value` in GTK3).
3. **Frames 75..119 (45 frames, Comic Canvas)**: switches to Comic Canvas tab and drags bubble `p1-b1` along a parametric curve inside Panel 1.

### Measurement Notes

- **Tauri standalone asset feature**: In bare `cargo build --release`, Tauri v2 builds with `is_dev() == true` unless `tauri/custom-protocol` is enabled. [`bench.py`](bench.py) passes `--features tauri/custom-protocol` when building `tauri` so release binaries embed `dist/` cleanly instead of polling `http://localhost:1420`.
- **Session list virtualization**: [`SessionsTab.tsx`](tauri/src/components/SessionsTab.tsx) mounts all 1,026 DOM `<article>` nodes directly (causing Tauri's `461.0 ms` worst-frame DOM mount spike). All four native toolkits virtualize rows via built-in primitives (`uniform_list`, `.virtual_rows`, `ListView`, and `gtk::TreeView`).
- **`firstFrameMs` measurement boundary**:
  - **Headless**: Rune (`headlessFirstFrameMs`, median `78.448 ms`) and Slint (`headlessFirstFrameMs`, median `11.355 ms`) measure only the first frame draw call *after* `load_benchmark_workload` and window setup finish (Slint headless `startupMs` is `253.529 ms`). GPUI-CE (`firstFrameMs`, median `299.339 ms`) measures from `process_start` through `load_benchmark_workload`, `open_window`, and frame 0 (`window.draw(cx)`).
  - **Live windowed**: Rune, GPUI-CE, Slint, and Native Shell (GTK3) measure `firstFrameMs` from `process_start`. Tauri's `firstPaintMs` (`336.0 ms`) uses WebView JS `performance.now()`, whereas Rust backend `ProcessTimer` records `startupMs` (`871.134 ms`) and `interactiveReadyMs` (`1388.44 ms` after initial render + IPC load + commit).
- **Headless rendering scope**: Tauri (`WebKitGTK`) and Native Shell (`GTK3` display-server toolkit) set `supports_headless = false`. Rune (`Runtime::new` + `rt.frame`), GPUI-CE (`gpui_platform::headless()`), and Slint (`MinimalSoftwareWindow` with `RepaintBufferType::ReusedBuffer` rasterizing a 1280x860 `Rgb8Pixel` buffer) run CPU frame preparation/rasterization without Wayland swapchain presentation.
- **Live Wayland execution**: All five frameworks ran in an unlocked GNOME Wayland session (`org.gnome.ScreenSaver.GetActive == false`, `WAYLAND_DISPLAY=wayland-0`) with `3/3` OK trials each. In GTK3 (`native-shell`), trial 1 saw a single `12157.85 ms` compositor/startup frame pause (`6.721 FPS`), while trials 2 and 3 ran at `50.214` and `51.13` FPS (`median = 50.214 FPS`).

## 3. Measured Results

All numbers below come directly from [`results.json`](results.json) (`mode`: `all-split`, `trials`: `3`, host `Linux-7.0.0-48-generic-x86_64-with-glibc2.43`, Python `3.12.14`, default `rustc 1.97.1 (8bab26f4f 2026-07-14)`, nightly `rustc 1.100.0-nightly (67eda617e 2026-09-10)`, `pnpm 12.3.4`).

### Static Artifacts & Dependencies

| Framework | `Cargo.lock` Pkgs | Unstripped Binary | Stripped Binary | Rust Toolchain | Frontend / System Deps |
| :--- | ---: | ---: | ---: | :--- | :--- |
| Tauri v2 + React | 473 | 16.605 MiB (17,411,560 B) | 11.075 MiB (11,613,096 B) | `default` (`rustc 1.97.1`) | `pnpm-lock.yaml`: 167 pkgs; `dist/`: 0.213 MiB (223,344 B); `node_modules/`: 96.77 MiB (101,470,268 B); system WebKitGTK 4.1 |
| Rune | 475 | 54.624 MiB (57,277,176 B) | 42.312 MiB (44,367,752 B) | `+nightly` (`rustc 1.100.0-nightly`) | Self-contained (`wgpu` / Vello) |
| GPUI-CE | 633 | 39.560 MiB (41,481,776 B) | 29.877 MiB (31,328,536 B) | `default` (`rustc 1.97.1`) | Self-contained (`gpui_ce_wgpu`) |
| Slint | 546 | 33.647 MiB (35,281,144 B) | 25.463 MiB (26,699,736 B) | `default` (`rustc 1.97.1`) | FemtoVG / Software renderers + `winit` |
| Native Shell (GTK3) | 108 | 3.239 MiB (3,395,960 B) | 2.423 MiB (2,540,360 B) | `default` (`rustc 1.97.1`) | Dynamically links system `gtk+-3.0`, `cairo`, `pango` |

### Offline Release Build Latency

| Benchmark Phase | Framework | Status | Frontend (`ms`) | Cargo (`ms`) | Total (`ms`) | `CARGO_HOME` Mode |
| :--- | :--- | :--- | ---: | ---: | ---: | :--- |
| Incremental Build | Tauri v2 + React | `ok` | 1662.719 | 18731.336 | 20394.055 | `temp-symlinked-fallback` |
| Incremental Build | Rune | `ok` | N/A | 4638.918 | 4638.918 | `default` |
| Incremental Build | GPUI-CE | `ok` | N/A | 3031.021 | 3031.021 | `default` |
| Incremental Build | Slint | `ok` | N/A | 7989.263 | 7989.263 | `default` |
| Incremental Build | Native Shell (GTK3) | `ok` | N/A | 1332.201 | 1332.201 | `temp-symlinked-fallback` |
| Clean Build | Tauri v2 + React | `ok` | 1574.075 | 83952.679 | 85526.754 | `temp-symlinked` |
| Clean Build | Rune | `ok` | N/A | 155024.822 | 155024.822 | `temp-symlinked` |
| Clean Build | GPUI-CE | `ok` | N/A | 121011.342 | 121011.342 | `temp-symlinked` |
| Clean Build | Slint | `ok` | N/A | 78083.731 | 78083.731 | `temp-symlinked` |
| Clean Build | Native Shell (GTK3) | `ok` | N/A | 39513.472 | 39513.472 | `temp-symlinked` |

### Headless 120-Frame Benchmark (3-Trial Medians)

Tauri v2 and Native Shell (GTK3) require a live display server (`supports_headless = false`). Values below report the 3-trial median followed by `[min..max]` from `headless.<framework>.summary.metrics` in [`results.json`](results.json).

| Metric | Rune (`3/3` OK) | GPUI-CE (`3/3` OK) | Slint (`3/3` OK) |
| :--- | ---: | ---: | ---: |
| `startupMs` | N/A | 294.950 ms `[291.495..322.814]` | 253.529 ms `[249.696..253.815]` |
| `firstFrameMs` | 78.448 ms `[75.911..137.156]` | 299.339 ms `[295.824..327.173]` | 11.355 ms `[10.544..11.387]` |
| `workloadLoadMs` | 188.513 ms `[188.459..202.074]` | 195.444 ms `[190.991..195.782]` | 189.561 ms `[189.455..192.897]` |
| `totalCoreMs` | 183.294 ms `[183.102..195.608]` | 188.649 ms `[185.194..189.975]` | 184.130 ms `[184.073..187.678]` |
| `avgFrameMs` | 0.645 ms `[0.630..1.032]` | 2.437 ms `[2.419..2.537]` | 1.724 ms `[1.682..1.750]` |
| `p95FrameMs` | 1.423 ms `[1.383..1.720]` | 4.357 ms `[4.134..4.819]` | 3.705 ms `[3.600..3.802]` |
| `maxFrameMs` | 27.165 ms `[25.908..69.855]` | 6.750 ms `[6.715..8.086]` | 4.440 ms `[4.326..4.565]` |
| `fps` | 1550.419 `[968.914..1587.181]` | 410.398 `[394.101..413.437]` | 579.945 `[571.343..594.529]` |
| `idleRssKb` | 6224.0 KB `[6184.0..6280.0]` | 6660.0 KB `[6640.0..6788.0]` | 7324.0 KB `[7228.0..7352.0]` |
| `loadedRssKb` | 22408.0 KB `[22368.0..22476.0]` | 32220.0 KB `[31632.0..32572.0]` | 30884.0 KB `[30756.0..31044.0]` |
| `postBenchRssKb` | 56936.0 KB `[56748.0..57312.0]` | 37564.0 KB `[37464.0..37932.0]` | 36148.0 KB `[35920.0..36324.0]` |
| `treePeakRssKb` | 56936.0 KB (55.6 MiB) | 44628.0 KB (43.6 MiB) | 43556.0 KB (42.5 MiB) |
| `wallClockMs` | 361.019 ms `[351.802..501.515]` | 610.653 ms `[600.649..641.264]` | 480.811 ms `[480.525..480.875]` |

### Live Windowed Wayland 120-Frame Benchmark (3-Trial Medians)

All five frameworks succeeded `3/3` in unlocked GNOME Wayland. Values report 3-trial medians (`[min..max]` in parens where notable).

| Framework | OK/N | `startupMs` | `firstFrameMs` | `totalCoreMs` | `avgFrameMs` | `p95FrameMs` | `maxFrameMs` | `fps` | `treePeakRssKb` | `childPeakRssKb` | `wallClockMs` | Observed `childNames` |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| Tauri v2 + React | `3/3` | 871.134 ms (`interactiveReadyMs`: 1388.440 ms, `ipcMs`: 210.0 ms) | 336.000 ms (JS DOM) | 200.551 ms | 23.467 ms | 22.000 ms | 461.000 ms | 42.614 `[41.652..43.119]` | 848828.0 KB (828.9 MiB) | 580536.0 KB (566.9 MiB) | 5090.583 ms | `WebKitNetworkPr`, `WebKitWebProces`, `bwrap`, `glycin-svg` |
| Rune | `3/3` | 254.203 ms | 254.160 ms `[243.973..255.814]` | 196.896 ms | 9.722 ms | 17.153 ms | 53.557 ms | 102.860 `[98.513..105.101]` | 190996.0 KB (186.5 MiB) | 8964.0 KB (8.8 MiB) | 1481.081 ms | `fc-match` |
| GPUI-CE | `3/3` | 538.164 ms | 542.447 ms `[540.053..635.506]` | 190.147 ms | 8.933 ms | 12.041 ms | 42.862 ms | 111.943 `[107.912..115.657]` | 189092.0 KB (184.7 MiB) | 0.0 KB (0.0 MiB) | 1736.884 ms | None |
| Slint | `3/3` | 242.699 ms | 463.449 ms `[429.335..526.609]` | 192.458 ms | 10.746 ms | 22.898 ms | 28.175 ms | 93.058 `[92.835..99.668]` | 179788.0 KB (175.6 MiB) | 0.0 KB (`[0.0..9068.0]`) | 1786.188 ms | `fc-match` |
| Native Shell (GTK3) | `3/3` | 342.040 ms | 342.892 ms `[342.137..350.499]` | 189.858 ms | 19.915 ms | 33.658 ms | 83.335 ms `[83.335..12157.85]` | 50.214 `[6.721..51.130]` | 131072.0 KB (128.0 MiB) | 21368.0 KB (20.9 MiB) | 2748.709 ms | `bwrap`, `glycin-svg` |

Note: Linux `/proc/<pid>/status` truncates process `Name:` values to 15 bytes (`WebKitNetworkPr` corresponds to `WebKitNetworkProcess`; `WebKitWebProces` corresponds to `WebKitWebProcess`).

## 4. Trade-offs & Evaluation Matrix

| Criterion | Tauri v2 + React | Rune | GPUI-CE | Slint | Native Shell (GTK3) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Toolchain & Licensing | Stable `rustc 1.97.1` + Node.js/pnpm (`pnpm 12.3.4`); Apache-2.0/MIT | Requires `+nightly` (`rustc 1.100.0-nightly`) and pins `anomalyco/rune` Git rev `96326c69` + 9 `[patch.crates-io]` overrides | Stable `rustc 1.97.1` with crates.io `gpui-ce 0.3` | Stable `rustc 1.97.1` with crates.io `slint 1.19.1`; GPLv3 / Royalty-free / Commercial dual license | Stable `rustc 1.97.1` + system `gtk+-3.0` (`gtk 0.18.2`); LGPL-2.1 / MIT |
| Footprint (Binary + Packages) | 11.075 MiB stripped + `96.77 MiB` `node_modules/` + WebKitGTK (473 Cargo + 167 pnpm pkgs) | 42.312 MiB stripped, zero JS (475 Cargo pkgs) | 29.877 MiB stripped, zero JS (633 Cargo pkgs) | 25.463 MiB stripped, zero JS (546 Cargo pkgs) | 2.423 MiB stripped + OS GTK3 libs (108 Cargo pkgs) |
| Live Wayland RAM | `828.9 MiB` tree peak (`566.9 MiB` WebKit child processes + `272.5 MiB` main) | `186.5 MiB` tree peak (~4.4x lower than Tauri), zero persistent children | `184.7 MiB` tree peak (~4.5x lower than Tauri), zero children | `175.6 MiB` tree peak (~4.7x lower than Tauri) | `128.0 MiB` tree peak (`107.2 MiB` main + `20.9 MiB` `bwrap`/`glycin-svg`, ~6.5x lower than Tauri) |
| Live Wayland Throughput | `42.6 FPS` (`23.47 ms` avg, `461.0 ms` max spike); `1388.4 ms` ready + `210.0 ms` IPC | `102.9 FPS` (`9.72 ms` avg, `17.15 ms` p95), `254.2 ms` first frame | `111.9 FPS` (`8.93 ms` avg, `12.04 ms` p95: fastest & tightest tail) | `93.1 FPS` (`10.75 ms` avg, `22.90 ms` p95, `28.18 ms` max) | `50.2 FPS` (`19.92 ms` avg, `33.66 ms` p95, CPU Cairo rasterizer) |
| Build Speed (Clean / Incr.) | `85.53 s` clean / `20.39 s` incremental | `155.02 s` clean / `4.64 s` incremental | `121.01 s` clean / `3.03 s` incremental | `78.08 s` clean / `7.99 s` incremental | `39.51 s` clean / `1.33 s` incremental |
| Feature 12 / 13 / 15 Fit | WebView DOM duplicates canvas layout math with Rust `image`; cross-OS WebView behavioral drift | Direct GPU canvas parity, but nightly compiler + Git patch graph add CI maintenance risk | Direct GPU `canvas` parity on stable Rust across Windows/macOS/Linux; 111.9 FPS live | Clean `.slint` declarative layout + software fallback (`579.9 FPS` headless), but dual-license + custom canvas ergonomics | Tiny binary & RAM on Linux, but slow Cairo CPU rendering (`50.2 FPS`) and non-portable GTK3 widget tree across Windows/macOS |

### Key Findings & Recommendation

1. **All native Rust options beat Tauri v2 on RAM and live speed**: Every native candidate eliminates the JSON IPC copy (`210.0 ms`), drops live peak RSS from `828.9 MiB` down to `128.0` to `186.5 MiB` (4.4x to 6.5x savings), eliminates `96.77 MiB` of `node_modules/`, and accelerates incremental rebuilds from `20.39 s` down to `1.33` to `7.99 s`.
2. **GPUI-CE leads on live GPU throughput, tail latency, and engineering fit**: GPUI-CE hits the highest live Wayland throughput (`111.9 FPS`, `8.93 ms` avg) and tightest 95th-percentile frame latency (`12.04 ms`, half Slint's `22.90 ms`), compiles cleanly on stable `rustc 1.97.1` with fast `3.03 s` incremental rebuilds, spawns `0` child processes (`184.7 MiB` peak RSS), and provides a Rust-native `canvas`/`PaintQuad` API suited for Yapbook's pan/zoom/drag Comic Studio canvas ([Feature 12](../../docs/milestones.md#feature-12--comic-studio-canvas)) and cross-platform builds ([Feature 15](../../docs/milestones.md#feature-15--hardening--multi-platform-cicd)).
3. **Where the runners-up shine**:
   - **Slint** is second overall for cross-platform shipping on stable Rust: lowest GPU-toolkit tree RAM (`175.6 MiB`), fastest GPU clean build (`78.08 s`), strong CPU software fallback (`579.9 FPS`), and `93.1 FPS` live, though live p95 latency (`22.90 ms`) is nearly 2x GPUI-CE and licensing constraints apply.
   - **Rune** delivers `102.9 FPS` live and fastest first frame (`254.2 ms`), but requires `+nightly`, `9` pinned Git overrides, `155.0 s` clean builds, and `42.3 MiB` binaries.
   - **Native Shell (GTK3)** proves how light native OS widgets are (`2.42 MiB` stripped, `128.0 MiB` RAM, `1.33 s` incremental build), making it ideal for small utility apps, but its `50.2 FPS` Cairo repaint rate and Linux-only GTK3 widget surface do not fit Yapbook's cross-platform GPU canvas goals.

## 5. How to Reproduce

Run unit tests across `yapbook-core` and the five harnesses:

```bash
cargo test --manifest-path benchmarks/framework-comparison/yapbook-core/Cargo.toml
cargo test --manifest-path benchmarks/framework-comparison/tauri/src-tauri/Cargo.toml
cargo +nightly test --manifest-path benchmarks/framework-comparison/rune/Cargo.toml
cargo test --manifest-path benchmarks/framework-comparison/gpui/Cargo.toml
cargo test --manifest-path benchmarks/framework-comparison/slint/Cargo.toml
cargo test --manifest-path benchmarks/framework-comparison/native-shell/Cargo.toml
```

Run static + headless comparison suites (`3` trials):

```bash
uv run python3 benchmarks/framework-comparison/bench.py --mode static --trials 3
uv run python3 benchmarks/framework-comparison/bench.py --mode headless --trials 3
```

Measure offline incremental and clean release builds:

```bash
uv run python3 benchmarks/framework-comparison/bench.py --mode static --measure-incremental --measure-clean-builds
```

Run live GPU-presented Wayland benchmarks inside an unlocked desktop session:

```bash
uv run python3 benchmarks/framework-comparison/bench.py --mode live --trials 3
```
