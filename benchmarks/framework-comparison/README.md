# Yapbook UI Framework Comparison (Tauri v2 vs Rune vs GPUI-CE)

This directory contains the benchmark suite and measured comparison data for [Decision D-010](../../docs/decisions.md#d-010--evaluate-native-rust-ui-frameworks-rune-vs-gpui-to-replace-tauri-v2): evaluating whether to replace Yapbook's Tauri v2 + React 19 desktop shell with a native GPU-rendered Rust UI framework (Rune or GPUI-CE).

## 1. Overview & Decision Context

Per [D-010](../../docs/decisions.md#d-010--evaluate-native-rust-ui-frameworks-rune-vs-gpui-to-replace-tauri-v2), the framework-agnostic domain engine was extracted into the root Cargo workspace crate [`crates/yapbook-core`](../../crates/yapbook-core/src/lib.rs) ([Cargo.toml](../../Cargo.toml)), and the Tauri v2 + React prototype was relocated to [`tauri/`](tauri/src/App.tsx) alongside two native Rust UI harnesses ([`rune/`](rune/src/main.rs) and [`gpui/`](gpui/src/main.rs)).

All three harnesses execute the same shared pipeline via [`load_benchmark_workload`](../../crates/yapbook-core/src/workload.rs) on the committed benchmark chat export (`WhatsApp Chat with आंतरिक मित्र मंडल (antarik).txt`):

1. **Streaming parser** (`parse_whatsapp_file`): parses 125,597 non-system messages (`totalMessages`: `125597`).
2. **Single-pass analytics** (`compute_analytics`): aggregates member counts, active days, link/media/deleted counters, and the 7x24 UTC hourly activity heatmap.
3. **Session segmenter + signal gate** (`segment_sessions` with 1,800 s / 30-minute gap): produces `1,026` sessions (`totalSessions`), of which `637` pass the signal gate (`highSignalSessions`).
4. **Storyboard builder** (`build_default_comic_panels`): constructs `4` comic storyboard panels (`Opening Roll Call`, `Peak Signal Burst`, `Rapid Cross-Talk`, `Closing Punchline`) with positioned speech bubbles.

## 2. Test Harness Architecture & Parity

Each framework implements an identical 3-tab Yapbook UI and runs a deterministic 120-frame interaction workload orchestrated by [`bench.py`](bench.py), writing structured output to [`results.json`](results.json).

### UI Parity Across Harnesses

| Component | Tauri v2 + React ([`tauri/`](tauri/src/App.tsx)) | Rune ([`rune/src/main.rs`](rune/src/main.rs)) | GPUI-CE ([`gpui/src/main.rs`](gpui/src/main.rs)) |
| :--- | :--- | :--- | :--- |
| Core data path | [`load_workload`](tauri/src-tauri/src/commands/workload.rs) via `tokio::task::spawn_blocking` + JSON IPC to WebKitGTK | Direct in-process `BenchmarkWorkload` in `AppState` (zero IPC, `#![forbid(unsafe_code)]`) | Direct in-process `BenchmarkWorkload` in `YapbookState` (zero IPC) |
| Tab 1: Overview & Heatmap | 4 metric cards, top 12 member bars, 7x24 CSS Grid heatmap with React hover state ([`OverviewTab.tsx`](tauri/src/components/OverviewTab.tsx)) | 4 metric cards, top 10 member bars, 7x24 grid heatmap (`hm-{day}-{hour}`) with `LiveText` hover updates | 4 metric cards, top 10 member bars, 7x24 grid heatmap with `.on_hover` callbacks |
| Tab 2: Sessions (1,026) | Search + `High-Signal Only` toggle; renders all 1,026 `<article>` nodes in DOM ([`SessionsTab.tsx`](tauri/src/components/SessionsTab.tsx)) | `All` / `High Signal Only` buttons + built-in `.virtual_rows` and `memo` per row | `All` / `High Signal Only` buttons + built-in `uniform_list` and `UniformListScrollHandle` |
| Tab 3: Comic Canvas (4 panels) | 2x2 grid, `translate3d` bubble positioning, pointer capture drag ([`ComicCanvasTab.tsx`](tauri/src/components/ComicCanvasTab.tsx)) | 2x2 grid, `.on_drag` handler clamping bubble coordinates to `panel_bounds` | 2x2 grid, `canvas` dot-grid (`PaintQuad`), `on_mouse_down`/`move`/`up` drag clamping |

### 120-Frame Parity Workload

1. **Frames 0..29 (30 frames, Overview)**: activates Overview tab and cycles hover across 7x24 heatmap cells.
2. **Frames 30..74 (45 frames, Sessions)**: switches to Sessions tab, toggles `high_signal_only` ON at frame 35 (637 rows) and OFF at frame 42 (1,026 rows), and sweeps scroll through the session list (`scrollTop` in Tauri, `scroll_to_item_strict` in GPUI-CE, `tx.scroll_to_instant` in Rune windowed mode, and `rt.wheel` in Rune headless mode).
3. **Frames 75..119 (45 frames, Comic Canvas)**: switches to Comic Canvas tab and drags bubble `p1-b1` along a parametric curve inside Panel 1.

### Measurement Notes

- **Session list virtualization**: [`SessionsTab.tsx`](tauri/src/components/SessionsTab.tsx) mounts all 1,026 DOM `<article>` nodes directly with no virtualization dependency. GPUI-CE uses built-in `uniform_list` and Rune uses built-in `.virtual_rows` combined with `memo`.
- **`firstFrameMs` measurement boundary**: In headless mode, Rune (`headlessFirstFrameMs`, median `79.39 ms`) measures only `rt.frame(0.0)` *after* `load_benchmark_workload` and `Runtime::new` have finished. GPUI-CE (`firstFrameMs`, median `298.208 ms`) measures from process start (`process_start`) through `load_benchmark_workload` (median `193.422 ms`), `open_window`, and frame 0 (`window.draw(cx)`).
- **Headless rendering scope**: GPUI-CE headless (`gpui_platform::headless()`, running `HeadlessWindow` and `HeadlessAtlas`) measures CPU layout, Parley text shaping, and scene construction via `window.draw(cx)` without compositor or GPU frame output (`on_request_frame` drops callbacks unless `test-support`/`bench-support` `WgpuHeadlessRenderer` is used). Rune headless (`Runtime::new` + `rt.frame`) measures CPU layout, text shaping, and scene encoding without wgpu submission. Headless FPS figures reflect CPU frame-preparation throughput rather than GPU swapchain presentation.
- **Live Wayland status**: All live windowed trials in [`results.json`](results.json) failed to record 120-frame FPS/frame-time telemetry (`0/1` OK: Tauri and GPUI-CE timed out after `30.0s`; Rune exited at `25175.416 ms` with missing stdout JSON). The host session had GNOME screen lock active (`org.gnome.ScreenSaver.GetActive == true`), which causes Mutter/Wayland to withhold `wl_surface::frame` callbacks across WebKitGTK, Rune, and GPUI-CE. During those launches, [`bench.py`](bench.py) polled `/proc` every `10 ms` and recorded actual Wayland peak RSS (`treePeakRssKb`, `mainPeakRssKb`, `childPeakRssKb`, and `childNames`).

## 3. Measured Results

All numbers below come directly from [`results.json`](results.json) (`generatedAtUtc`: `2026-12-07T18:29:57.767573+00:00`, host `Linux-7.0.0-44-generic-x86_64-with-glibc2.43`, Python `3.12.14`, default `rustc 1.97.1 (8bab26f4f 2026-07-14)`, nightly `rustc 1.100.0-nightly (67eda617e 2026-09-10)`, `pnpm 12.3.4`).

### Static Artifacts & Dependencies

| Framework | `Cargo.lock` Pkgs | Unstripped Binary | Stripped Binary | Rust Toolchain | Frontend Footprint |
| :--- | ---: | ---: | ---: | :--- | :--- |
| Tauri v2 + React | 473 | 16.537 MiB (17,340,472 B) | 11.014 MiB (11,549,480 B) | `default` (`rustc 1.97.1`) | `pnpm-lock.yaml`: 167 pkgs (167 snapshots); `dist/`: 0.213 MiB (223,344 B); `node_modules/`: 96.77 MiB (101,470,268 B) |
| Rune | 475 | 54.624 MiB (57,276,944 B) | 42.312 MiB (44,367,624 B) | `+nightly` (`rustc 1.100.0-nightly`) | N/A |
| GPUI-CE | 633 | 39.56 MiB (41,481,664 B) | 29.877 MiB (31,328,536 B) | `default` (`rustc 1.97.1`) | N/A |

### Offline Release Build Latency

| Benchmark Phase | Framework | Status | Frontend (`ms`) | Cargo (`ms`) | Total (`ms`) | `CARGO_HOME` Mode |
| :--- | :--- | :--- | ---: | ---: | ---: | :--- |
| Incremental Build | Tauri v2 + React | `ok` | 1810.295 | 17275.938 | 19086.233 | `temp-symlinked-fallback` |
| Incremental Build | Rune | `ok` | N/A | 4224.041 | 4224.041 | `default` |
| Incremental Build | GPUI-CE | `ok` | N/A | 4505.326 | 4505.326 | `default` |
| Clean Build | Tauri v2 + React | `ok` | 1539.289 | 80815.034 | 82354.323 | `temp-symlinked` |
| Clean Build | Rune | `ok` | N/A | 145191.42 | 145191.42 | `temp-symlinked` |
| Clean Build | GPUI-CE | `ok` | N/A | 112955.116 | 112955.116 | `temp-symlinked` |

### Headless 120-Frame Benchmark (3-Trial Medians)

Tauri v2 does not support headless execution (`supports_headless = false`). Values below report the 3-trial median followed by `[min..max]` from `headless.<framework>.summary.metrics` in [`results.json`](results.json).

| Metric | Rune (`3/3` OK) | GPUI-CE (`3/3` OK) | Notes |
| :--- | ---: | ---: | :--- |
| `firstFrameMs` | 79.39 ms `[76.122..80.95]` | 298.208 ms `[295.38..319.115]` | Rune times `rt.frame(0.0)` only; GPUI-CE times from `process_start` (includes `startupMs` median `293.561 ms`) |
| `workloadLoadMs` | 193.65 ms `[190.591..193.675]` | 193.422 ms `[193.232..195.662]` | Shared `load_benchmark_workload` call |
| `totalCoreMs` | 188.172 ms `[185.169..188.226]` | 187.452 ms `[187.356..189.739]` | Core parse/analytics/sessionize pipeline (`parseMs`: `173.769` vs `174.112`, `analyticsMs`: `7.404` vs `7.395`, `sessionizeMs`: `6.083` vs `5.938`) |
| `avgFrameMs` | 0.621 ms `[0.615..0.63]` | 2.396 ms `[2.336..2.42]` | CPU layout, text shaping, and scene construction/encoding per frame |
| `p95FrameMs` | 1.396 ms `[1.348..1.4]` | 4.277 ms `[4.082..4.504]` | 95th percentile frame-prep latency |
| `maxFrameMs` | 24.53 ms `[24.183..24.997]` | 7.339 ms `[7.039..7.8]` | Worst-case frame spike across the 120-frame sequence |
| `fps` | 1610.418 `[1588.56..1625.215]` | 417.376 `[413.302..428.126]` | Effective CPU throughput (`1000 / avgFrameMs`), without GPU rasterization |
| `idleRssKb` | 6528.0 KB `[6448.0..6580.0]` | 6684.0 KB `[6392.0..6716.0]` | RSS before loading chat workload |
| `loadedRssKb` | 22764.0 KB `[22680.0..22944.0]` | 32284.0 KB `[32036.0..32660.0]` | RSS after workload load |
| `postBenchRssKb` | 57760.0 KB `[57688.0..57860.0]` | 37884.0 KB `[37636.0..38024.0]` | RSS after 120 frames |
| `treePeakRssKb` | 57760.0 KB `[57688.0..58012.0]` | 44812.0 KB `[44524.0..45080.0]` | Process-tree peak RSS (`childPeakRssKb = 0.0` for both) |
| `wallClockMs` | 361.174 ms `[361.042..361.364]` | 590.713 ms `[580.679..630.664]` | End-to-end headless subprocess runtime |

### Live Wayland Memory Footprint & Process Tree (`1` Trial Each)

All three frameworks recorded `0/1` OK (`status: "error"`) because GNOME screen lock prevented `wl_surface::frame` callbacks from advancing the 120-frame loop. Process-tree RSS values below are peak `/proc` measurements during live Wayland launch.

| Framework | Frame Bench Status | Wall Clock | `mainPeakRssKb` | `childPeakRssKb` | `treePeakRssKb` | Observed `childNames` |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| Tauri v2 + React | `0/1` (`timed out after 30.0s`, exit `-15`) | 30507.076 ms | 229888 KB (224.5 MiB) | 332016 KB (324.2 MiB) | 561788 KB (548.6 MiB) | `WebKitNetworkPr`, `WebKitWebProces`, `bwrap`, `glycin-svg` |
| Rune | `0/1` (`missing YAPBOOK benchmark JSON output on stdout`, exit `0`) | 25175.416 ms | 173784 KB (169.7 MiB) | 0 KB (0.0 MiB) | 173784 KB (169.7 MiB) | None |
| GPUI-CE | `0/1` (`timed out after 30.0s`, exit `-15`) | 30509.875 ms | 184076 KB (179.8 MiB) | 0 KB (0.0 MiB) | 184076 KB (179.8 MiB) | None |

Note: Linux `/proc/<pid>/status` truncates process `Name:` values to 15 bytes (`WebKitNetworkPr` corresponds to `WebKitNetworkProcess`; `WebKitWebProces` corresponds to `WebKitWebProcess`).

## 4. Trade-offs & Evaluation Matrix

| Criterion | Tauri v2 + React | Rune | GPUI-CE |
| :--- | :--- | :--- | :--- |
| Toolchain Stability | Stable `rustc 1.97.1` + Node.js/pnpm (`pnpm 12.3.4`) | Requires `+nightly` (`rustc 1.100.0-nightly`) and pins `anomalyco/rune` Git rev `96326c69` with 9 `[patch.crates-io]` overrides ([`rune/Cargo.toml`](rune/Cargo.toml)) | Stable `rustc 1.97.1` with crates.io `gpui-ce 0.3` / `gpui_ce_linux 0.3` ([`gpui/Cargo.toml`](gpui/Cargo.toml)) |
| Binary & Dependency Footprint | 11.014 MiB stripped binary + OS WebKitGTK + 0.213 MiB `dist/` + 96.77 MiB `node_modules/` (473 Cargo + 167 pnpm pkgs) | 42.312 MiB stripped binary, zero JS runtime/deps (475 Cargo pkgs) | 29.877 MiB stripped binary, zero JS runtime/deps (633 Cargo pkgs) |
| Process Model & Live RAM | Multi-process isolation (main + 4 WebKit/sandbox/SVG child processes): `561788 KB` (`548.6 MiB`) peak RSS + JSON IPC copy | Single process (`0` children): `173784 KB` (`169.7 MiB`) peak RSS (~3.2x lower than Tauri), zero IPC | Single process (`0` children): `184076 KB` (`179.8 MiB`) peak RSS (~3.1x lower than Tauri), zero IPC |
| Build Latency | Fastest clean build (`82354.323 ms`); slowest incremental rebuild (`19086.233 ms`) | Slowest clean build (`145191.42 ms`); fastest incremental rebuild (`4224.041 ms`) | Mid clean build (`112955.116 ms`); fast incremental rebuild (`4505.326 ms`) |
| Feature 12 / 13 Parity | HTML/SVG Canvas in WebView requires duplicating layout math with Rust `image` compositor ([Feature 12](../../docs/milestones.md#feature-12--comic-studio-canvas), [Feature 13](../../docs/milestones.md#feature-13--compositor--high-res-export)) | Native GPU canvas directly sharing `yapbook-core` geometry; `0.621 ms` avg / `1.396 ms` p95 / `24.53 ms` max CPU frame prep | Native GPU canvas (`canvas` + `PaintQuad`) directly sharing `yapbook-core` geometry; `2.396 ms` avg / `4.277 ms` p95 / `7.339 ms` max CPU frame prep |
| 1K+ Session Virtualization | Unvirtualized 1,026-node DOM in harness; production would require external React virtualizer | Built-in `.virtual_rows` + `memo` | Built-in `uniform_list` |
| Feature 15 CI/CD Fit | Mature multi-platform packaging, but relies on OS WebView parity (WebKitGTK vs WebView2 vs WKWebView) | Nightly compiler requirement and Git dependency patches increase multi-OS CI churn risk ([Feature 15](../../docs/milestones.md#feature-15--hardening--multi-platform-cicd)) | Stable `rustc` across Windows/macOS/Linux targets with self-contained GPU rendering |

### Current Findings

1. **Native Rust UI vs Tauri v2**: Moving off Tauri v2 + React removes the JSON IPC boundary, cuts live Wayland launch peak RSS from `548.6 MiB` to `169.7 MiB` (Rune) or `179.8 MiB` (GPUI-CE), eliminates the `96.77 MiB` frontend `node_modules` tree, and reduces incremental release rebuilds from `19.086 s` to `4.224 s` (Rune) / `4.505 s` (GPUI-CE).
2. **GPUI-CE vs Rune**:
   - GPUI-CE leads on stable toolchain support (`rustc 1.97.1`), smaller stripped binary (`29.877 MiB` vs `42.312 MiB`), faster clean builds (`112.955 s` vs `145.191 s`), lower headless peak RSS (`44812.0 KB` vs `57760.0 KB`), and tighter headless worst-case frame time (`7.339 ms` vs `24.53 ms`).
   - Rune leads on headless average CPU frame preparation (`0.621 ms` vs `2.396 ms`), headless p95 (`1.396 ms` vs `4.277 ms`), smaller Cargo package graph (`475` vs `633`), and `#![forbid(unsafe_code)]`, but requires `+nightly` and pinned Git crate overrides.
3. **Next Step Before Finalizing D-010**: Run the live Wayland benchmark inside an unlocked Wayland desktop session so `wl_surface::frame` callbacks fire and record GPU-presented FPS, `avgFrameMs`, `p95FrameMs`, `maxFrameMs`, and `firstFrameMs` across Tauri v2, Rune, and GPUI-CE before writing the final ADR superseding D-001, D-003, and D-007.

## 5. How to Reproduce

Run workspace unit tests for `crates/yapbook-core`:

```bash
cargo test --workspace
```

Run the static and headless comparison suite (3 trials):

```bash
uv run python3 benchmarks/framework-comparison/bench.py --mode all --trials 3
```

Include offline incremental and clean release build measurements:

```bash
uv run python3 benchmarks/framework-comparison/bench.py --mode all --trials 3 --measure-incremental --measure-clean-builds
```

Run live GPU-presented Wayland benchmarks (execute inside an unlocked desktop session):

```bash
uv run python3 benchmarks/framework-comparison/bench.py --mode live --trials 3
```
