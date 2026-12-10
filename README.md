# Yapbook

> Turn group chat histories into comic-book memories.

Yapbook is a privacy-first native desktop application that turns WhatsApp group chat exports into illustrated comic book stories.

---

## Core Invariant & Workspace Status

> Rust owns durable truth and orchestration. Workers perform computation. The UI shell owns presentation and interaction.

Per [Decision D-010](docs/decisions.md#d-010--evaluate-native-rust-ui-frameworks-rune-vs-gpui-to-replace-tauri-v2), the original Tauri v2 + React prototype was moved to `benchmarks/framework-comparison/tauri/` and the shared benchmark core crate (`yapbook-core`) lives in `benchmarks/framework-comparison/yapbook-core/` alongside four native harnesses (`rune/`, `gpui/`, `slint/`, and `native-shell/`). The repository root is kept clean so the production application workspace can be built from scratch.

---

## How It Works

1. **Import**: Ingests WhatsApp group chat exports (`.zip` / `.txt`).
2. **Streaming Preprocessing**: Cleans and normalizes messages, builds social interaction heatmaps, and segments conversations into episodes using a 30-minute inactivity boundary.
3. **LLM Memory & Event Extraction**: Extracts narrative events, builds member profiles, and tracks running jokes with application-verified source message provenance.
4. **Comic Studio & Generation**: Converts events into multi-panel comic scripts, generates consistent character illustrations via reference turnaround sheets, and supports interactive speech bubble layout editing.
5. **Deterministic Export**: Renders print-ready 300 DPI multi-page PDF comic books and PNG strips using the native Rust image pipeline.

---

## Technology Stack

| Layer | Technology | Notes |
| :--- | :--- | :--- |
| Core Engine (Planned) | Rust | Domain models, streaming parser, analytics, sessionizer, Tokio orchestration, `rusqlite`, `reqwest`, native compositor (benchmark prototype in `benchmarks/framework-comparison/yapbook-core/`) |
| Desktop UI (Under D-010 Evaluation) | Tauri v2 + React 19 vs Rune vs GPUI-CE vs Slint vs Native Shell (GTK3) | Evaluated via `benchmarks/framework-comparison/bench.py` (`tauri/`, `rune/`, `gpui/`, `slint/`, `native-shell/`) |
| Persistence (Planned) | SQLite in WAL mode | Single Database Writer Actor pattern, tiered commit policies, crash-safe state |
| Inference Sidecar (Planned) | `llama-server` (`llama.cpp`) | Quantized GGUF models (swappable via `ModelManifest` registry) |
| Image Generation (Planned) | Cloud API (fal.ai / Replicate Flux) + Local Worker | Anonymized prompts, character turnaround reference consistency |
| Compositing (Planned) | Interactive Studio Canvas + Rust `image` crate | Interactive comic layout preview paired with print-ready 300 DPI PDF/PNG export in Rust |

---

## Project Structure

```
yapbook/
|-- agents.md                          # Project rules (pnpm-only, zero emojis)
|-- benchmarks/
|   |-- chat-stats/                    # 126k-message empirical benchmark suite
|   |   |-- benchmark.md               # Benchmark specification
|   |   |-- conclusion.md              # Empirical findings & validation
|   |   |-- processing-times.md        # Empirical pipeline processing estimates
|   |   |-- report.json                # Generated benchmark report JSON
|   |   `-- code/                      # Standalone pnpm + TypeScript analyzer & web UI
|   `-- framework-comparison/          # D-010 UI framework evaluation suite
|       |-- bench.py                   # Automated benchmark runner (Tauri, Rune, GPUI-CE, Slint, GTK3)
|       |-- yapbook-core/              # Benchmark core crate (models, parser, analytics, sessions)
|       |-- tauri/                     # Relocated Tauri v2 + React 19 baseline prototype
|       |-- rune/                      # Rune native Rust UI benchmark harness
|       |-- gpui/                      # GPUI-CE native Rust UI benchmark harness
|       |-- slint/                     # Slint declarative Rust UI benchmark harness
|       `-- native-shell/              # GTK3 (gtk-rs) native widget shell harness
`-- docs/
    |-- README.md                      # Documentation index & track conventions
    |-- architecture.md                # Master system architecture & technical invariants
    |-- milestones.md                  # Master roadmap (15 features across 5 sprints)
    |-- contracts.md                   # Shared TS/Rust interface agreement
    |-- decisions.md                   # Architectural decision log (D-001..D-010)
    |-- setup.md                       # Setup & getting started guide
    |-- ashwani/
    |   `-- milestones.md              # Frontend & Comic Studio roadmap (Ashwani)
    |-- priyanshu/
    |   `-- milestones.md              # Core Engine & Systems roadmap (Priyanshu)
    `-- learn/                         # Supporting learning records and lessons
```

---

## Getting Started

### Prerequisites

- Rust: stable toolchain (`rustup default stable`); nightly toolchain (`+nightly`) is also required for the Rune harness in `benchmarks/framework-comparison/rune/`
- Python 3 + uv: for running `benchmarks/framework-comparison/bench.py`
- Node.js (v20+) + pnpm (v9+): for `benchmarks/framework-comparison/tauri/` and `benchmarks/chat-stats/code/`
- Platform dependencies (for desktop UI builds):
  - Linux: `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `build-essential`, `curl`, `wget`, `file`, `libssl-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`
  - macOS: Xcode Command Line Tools
  - Windows: Microsoft C++ Build Tools & WebView2

### Benchmark Core Verification & Testing

```bash
# Type-check the benchmark yapbook-core crate
cargo check --manifest-path benchmarks/framework-comparison/yapbook-core/Cargo.toml

# Run Rust unit tests for the benchmark yapbook-core crate
cargo test --manifest-path benchmarks/framework-comparison/yapbook-core/Cargo.toml
```

### Framework Comparison Benchmark (D-010)

```bash
# Run the automated 5-framework comparison suite
uv run python3 benchmarks/framework-comparison/bench.py
```

### Relocated Tauri v2 + React Prototype

```bash
cd benchmarks/framework-comparison/tauri

# Install frontend dependencies (pnpm only)
pnpm install

# Run frontend only with Vite
pnpm dev

# Run TypeScript type check and Vite bundle
pnpm build

# Run desktop application (Tauri + React + yapbook-core)
pnpm tauri dev
```

### 126k Chat Benchmark Analyzer

```bash
cd benchmarks/chat-stats/code
pnpm install
pnpm run dev
```

---

## Privacy & Security

- **Local-First Processing**: Chat parsing, analytics calculation, sessionization, and local LLM extraction run offline on the user device.
- **Strict Privacy Boundary**: When cloud image generation is enabled, prompts are anonymized locally before dispatch (`Character A (young man, hoodie, glasses)`). No real names, message quotes, or personal identifiers leave the computer.
- **Zero Telemetry on Messages**: Raw chat files, prompts, and extracted memories are stored only in local SQLite and content-addressed filesystem storage.

---

## Documentation

Start with [docs/README.md](docs/README.md) for the documentation map, [docs/architecture.md](docs/architecture.md) for system invariants, and [docs/decisions.md](docs/decisions.md) for architectural decisions.
