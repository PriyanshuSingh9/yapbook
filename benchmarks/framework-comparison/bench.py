#!/usr/bin/env python3
"""Automated benchmark runner comparing Tauri v2, Rune, and GPUI-CE for Yapbook."""

from __future__ import annotations

import argparse
from collections import deque
from dataclasses import dataclass
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import platform
import signal
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from typing import Any


SCRIPT_DIR = Path(__file__).resolve().parent
DEFAULT_OUTPUT_JSON = SCRIPT_DIR / "results.json"
MIB = 1024 * 1024
PROC_POLL_INTERVAL_S = 0.010
BENCH_TIMEOUT_S = 30.0
BUILD_TIMEOUT_S = 900.0
BENCH_PREFIXES = (
    "YAPBOOK_HEADLESS_BENCH_RESULT:",
    "YAPBOOK_BENCH_RESULT:",
)


@dataclass(frozen=True)
class FrameworkSpec:
    """Static paths and build/run configuration for one UI framework harness."""

    name: str
    display_name: str
    project_dir: Path
    cargo_manifest: Path
    cargo_lock: Path
    binary_path: Path
    entry_files: tuple[Path, ...]
    cargo_toolchain: str | None
    supports_headless: bool
    frontend_dir: Path | None
    pnpm_lock: Path | None
    frontend_dist_dir: Path | None
    node_modules_dir: Path | None
    toolchain_note: str
    cargo_features: tuple[str, ...] = ()


FRAMEWORKS: tuple[FrameworkSpec, ...] = (
    FrameworkSpec(
        name="tauri",
        display_name="Tauri v2 + React",
        project_dir=SCRIPT_DIR / "tauri",
        cargo_manifest=SCRIPT_DIR / "tauri" / "src-tauri" / "Cargo.toml",
        cargo_lock=SCRIPT_DIR / "tauri" / "src-tauri" / "Cargo.lock",
        binary_path=SCRIPT_DIR / "tauri" / "src-tauri" / "target" / "release" / "yapbook",
        entry_files=(
            SCRIPT_DIR / "tauri" / "src" / "App.tsx",
            SCRIPT_DIR / "tauri" / "src" / "main.tsx",
            SCRIPT_DIR / "tauri" / "src-tauri" / "src" / "lib.rs",
            SCRIPT_DIR / "tauri" / "src-tauri" / "src" / "main.rs",
        ),
        cargo_toolchain=None,
        supports_headless=False,
        frontend_dir=SCRIPT_DIR / "tauri",
        pnpm_lock=SCRIPT_DIR / "tauri" / "pnpm-lock.yaml",
        frontend_dist_dir=SCRIPT_DIR / "tauri" / "dist",
        node_modules_dir=SCRIPT_DIR / "tauri" / "node_modules",
        toolchain_note="Stable rustc (1.97.1 baseline) + Node.js/pnpm frontend build",
        cargo_features=("tauri/custom-protocol",),
    ),
    FrameworkSpec(
        name="rune",
        display_name="Rune",
        project_dir=SCRIPT_DIR / "rune",
        cargo_manifest=SCRIPT_DIR / "rune" / "Cargo.toml",
        cargo_lock=SCRIPT_DIR / "rune" / "Cargo.lock",
        binary_path=SCRIPT_DIR / "rune" / "target" / "release" / "yapbook-rune-bench",
        entry_files=(SCRIPT_DIR / "rune" / "src" / "main.rs",),
        cargo_toolchain="+nightly",
        supports_headless=True,
        frontend_dir=None,
        pnpm_lock=None,
        frontend_dist_dir=None,
        node_modules_dir=None,
        toolchain_note="Requires nightly rustc (1.99.1+ / +nightly toolchain)",
    ),
    FrameworkSpec(
        name="gpui",
        display_name="GPUI-CE",
        project_dir=SCRIPT_DIR / "gpui",
        cargo_manifest=SCRIPT_DIR / "gpui" / "Cargo.toml",
        cargo_lock=SCRIPT_DIR / "gpui" / "Cargo.lock",
        binary_path=SCRIPT_DIR / "gpui" / "target" / "release" / "yapbook-gpui-bench",
        entry_files=(SCRIPT_DIR / "gpui" / "src" / "main.rs",),
        cargo_toolchain=None,
        supports_headless=True,
        frontend_dir=None,
        pnpm_lock=None,
        frontend_dist_dir=None,
        node_modules_dir=None,
        toolchain_note="Stable rustc (1.97.1 baseline)",
    ),
    FrameworkSpec(
        name="slint",
        display_name="Slint",
        project_dir=SCRIPT_DIR / "slint",
        cargo_manifest=SCRIPT_DIR / "slint" / "Cargo.toml",
        cargo_lock=SCRIPT_DIR / "slint" / "Cargo.lock",
        binary_path=SCRIPT_DIR / "slint" / "target" / "release" / "yapbook-slint-bench",
        entry_files=(SCRIPT_DIR / "slint" / "src" / "main.rs",),
        cargo_toolchain=None,
        supports_headless=True,
        frontend_dir=None,
        pnpm_lock=None,
        frontend_dist_dir=None,
        node_modules_dir=None,
        toolchain_note="Stable rustc (1.97.1 baseline) + FemtoVG/Software backends",
    ),
    FrameworkSpec(
        name="native-shell",
        display_name="Native Shell (GTK3)",
        project_dir=SCRIPT_DIR / "native-shell",
        cargo_manifest=SCRIPT_DIR / "native-shell" / "Cargo.toml",
        cargo_lock=SCRIPT_DIR / "native-shell" / "Cargo.lock",
        binary_path=SCRIPT_DIR / "native-shell" / "target" / "release" / "yapbook-native-bench",
        entry_files=(SCRIPT_DIR / "native-shell" / "src" / "main.rs",),
        cargo_toolchain=None,
        supports_headless=False,
        frontend_dir=None,
        pnpm_lock=None,
        frontend_dist_dir=None,
        node_modules_dir=None,
        toolchain_note="Stable rustc (1.97.1 baseline) + system GTK3 (gtk+-3.0)",
    ),
)

FRAMEWORK_BY_NAME: dict[str, FrameworkSpec] = {spec.name: spec for spec in FRAMEWORKS}


def bytes_to_mib(byte_count: int | None) -> float | None:
    """Convert byte count to rounded MiB, returning None when input is None."""
    if byte_count is None:
        return None
    return round(byte_count / MIB, 3)


def run_version_cmd(cmd: list[str]) -> str | None:
    """Execute a short command and return stripped stdout on success."""
    try:
        proc = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=10.0,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if proc.returncode != 0:
        return None
    output = proc.stdout.strip()
    return output or None


def collect_toolchain_metadata() -> dict[str, Any]:
    """Inspect active default and nightly Rust toolchains and host details."""
    default_rustc = run_version_cmd(["rustc", "--version"])
    nightly_rustc = run_version_cmd(["rustc", "+nightly", "--version"])
    pnpm_version = run_version_cmd(["pnpm", "--version"])
    return {
        "defaultRustc": default_rustc,
        "nightlyRustc": nightly_rustc,
        "pnpmVersion": pnpm_version,
        "notes": {
            "stableBaseline": "rustc 1.97.1 baseline (used by tauri, gpui, slint, and native-shell)",
            "runeNightly": (
                f"rune requires cargo +nightly ({nightly_rustc})"
                if nightly_rustc
                else "rune requires cargo +nightly (1.99.1+ nightly toolchain)"
            ),
        },
    }


def count_cargo_lock_packages(lock_path: Path) -> int | None:
    """Count [[package]] entries inside a Cargo.lock file."""
    if not lock_path.is_file():
        return None
    count = 0
    with lock_path.open("r", encoding="utf-8", errors="replace") as handle:
        for line in handle:
            if line.strip() == "[[package]]":
                count += 1
    return count


def count_pnpm_lock_packages(lock_path: Path) -> dict[str, int | None]:
    """Count package and snapshot entries inside pnpm-lock.yaml."""
    if not lock_path.is_file():
        return {"packages": None, "snapshots": None}

    section: str | None = None
    package_count = 0
    snapshot_count = 0
    saw_packages = False
    saw_snapshots = False

    with lock_path.open("r", encoding="utf-8", errors="replace") as handle:
        for raw_line in handle:
            stripped = raw_line.strip()
            if not stripped or stripped.startswith("#"):
                continue
            if not raw_line.startswith(" "):
                if stripped == "packages:":
                    section = "packages"
                    saw_packages = True
                elif stripped == "snapshots:":
                    section = "snapshots"
                    saw_snapshots = True
                else:
                    section = None
                continue
            if raw_line.startswith("  ") and not raw_line.startswith("   "):
                if section == "packages":
                    package_count += 1
                elif section == "snapshots":
                    snapshot_count += 1

    return {
        "packages": package_count if saw_packages else None,
        "snapshots": snapshot_count if saw_snapshots else None,
    }


def measure_directory_bytes(path: Path) -> int | None:
    """Compute deduplicated regular-file byte total under a directory without following symlinks."""
    if not path.is_dir():
        return None
    total = 0
    seen_inodes: set[tuple[int, int]] = set()
    for root, _dirs, files in os.walk(path, followlinks=False):
        for filename in files:
            entry_path = os.path.join(root, filename)
            try:
                st = os.lstat(entry_path)
            except OSError:
                continue
            if os.path.islink(entry_path):
                continue
            inode_key = (st.st_dev, st.st_ino)
            if inode_key in seen_inodes:
                continue
            seen_inodes.add(inode_key)
            total += st.st_size
    return total


def measure_binary_artifact(binary_path: Path) -> dict[str, Any]:
    """Measure unstripped and stripped release binary sizes without modifying the original."""
    if not binary_path.is_file():
        return {
            "path": str(binary_path),
            "exists": False,
            "unstrippedBytes": None,
            "unstrippedMib": None,
            "strippedBytes": None,
            "strippedMib": None,
            "stripError": "release binary not found",
        }

    unstripped_bytes = binary_path.stat().st_size
    stripped_bytes: int | None = None
    strip_error: str | None = None

    with tempfile.TemporaryDirectory(prefix="yapbook-strip-") as tmpdir:
        stripped_path = Path(tmpdir) / binary_path.name
        try:
            proc = subprocess.run(
                ["strip", "-o", str(stripped_path), str(binary_path)],
                capture_output=True,
                text=True,
                timeout=30.0,
                check=False,
            )
            if proc.returncode == 0 and stripped_path.is_file():
                stripped_bytes = stripped_path.stat().st_size
            else:
                strip_error = proc.stderr.strip() or f"strip exited with {proc.returncode}"
        except (OSError, subprocess.SubprocessError) as exc:
            strip_error = str(exc)

    return {
        "path": str(binary_path),
        "exists": True,
        "unstrippedBytes": unstripped_bytes,
        "unstrippedMib": bytes_to_mib(unstripped_bytes),
        "strippedBytes": stripped_bytes,
        "strippedMib": bytes_to_mib(stripped_bytes),
        "stripError": strip_error,
    }


def collect_static_metrics(toolchains: dict[str, Any]) -> dict[str, Any]:
    """Collect lockfile counts, binary sizes, frontend footprint, and toolchain notes."""
    frameworks_static: dict[str, Any] = {}
    for spec in FRAMEWORKS:
        cargo_pkgs = count_cargo_lock_packages(spec.cargo_lock)
        binary_info = measure_binary_artifact(spec.binary_path)
        entry: dict[str, Any] = {
            "displayName": spec.display_name,
            "cargoLockPath": str(spec.cargo_lock),
            "cargoLockPackages": cargo_pkgs,
            "binary": binary_info,
            "toolchain": spec.cargo_toolchain or "default",
            "toolchainNote": spec.toolchain_note,
        }
        if spec.frontend_dir is not None:
            pnpm_counts = (
                count_pnpm_lock_packages(spec.pnpm_lock)
                if spec.pnpm_lock is not None
                else {"packages": None, "snapshots": None}
            )
            dist_bytes = (
                measure_directory_bytes(spec.frontend_dist_dir)
                if spec.frontend_dist_dir is not None
                else None
            )
            node_modules_bytes = (
                measure_directory_bytes(spec.node_modules_dir)
                if spec.node_modules_dir is not None
                else None
            )
            entry["frontend"] = {
                "pnpmLockPackages": pnpm_counts["packages"],
                "pnpmLockSnapshots": pnpm_counts["snapshots"],
                "distBytes": dist_bytes,
                "distMib": bytes_to_mib(dist_bytes),
                "nodeModulesBytes": node_modules_bytes,
                "nodeModulesMib": bytes_to_mib(node_modules_bytes),
            }
        frameworks_static[spec.name] = entry

    return {
        "toolchains": toolchains,
        "frameworks": frameworks_static,
    }


def read_proc_stat_entry(pid_str: str) -> tuple[int, int, int, int] | None:
    """Parse (pid, ppid, pgrp, sid) from /proc/<pid>/stat safely handling comm parens."""
    try:
        with open(f"/proc/{pid_str}/stat", "rb") as handle:
            data = handle.read()
    except OSError:
        return None
    rparen = data.rfind(b")")
    if rparen < 0:
        return None
    fields = data[rparen + 2 :].split()
    if len(fields) < 4:
        return None
    try:
        pid = int(pid_str)
        ppid = int(fields[1])
        pgrp = int(fields[2])
        sid = int(fields[3])
    except ValueError:
        return None
    return (pid, ppid, pgrp, sid)


def read_proc_status(pid: int) -> tuple[str | None, int | None]:
    """Read process Name and VmRSS (kB) from /proc/<pid>/status."""
    try:
        with open(f"/proc/{pid}/status", "r", encoding="utf-8", errors="replace") as handle:
            text = handle.read()
    except OSError:
        return (None, None)

    proc_name: str | None = None
    vm_rss_kb: int | None = None
    for line in text.splitlines():
        if line.startswith("Name:"):
            proc_name = line.split(":", 1)[1].strip()
        elif line.startswith("VmRSS:"):
            parts = line.split(":", 1)[1].split()
            if parts:
                try:
                    vm_rss_kb = int(parts[0])
                except ValueError:
                    vm_rss_kb = None
        if proc_name is not None and vm_rss_kb is not None:
            break
    return (proc_name, vm_rss_kb)


def sample_process_tree(root_pid: int) -> tuple[int, int, int, set[str]]:
    """Sample RSS across root_pid and all descendant or session-member processes."""
    children_by_ppid: dict[int, list[int]] = {}
    session_pids: set[int] = set()
    root_present = False

    try:
        entries = list(os.scandir("/proc"))
    except OSError:
        return (0, 0, 0, set())

    for entry in entries:
        if not entry.name.isdigit():
            continue
        parsed = read_proc_stat_entry(entry.name)
        if parsed is None:
            continue
        pid, ppid, pgrp, sid = parsed
        if pid == root_pid:
            root_present = True
        children_by_ppid.setdefault(ppid, []).append(pid)
        if pgrp == root_pid or sid == root_pid:
            session_pids.add(pid)

    if not root_present and not session_pids:
        return (0, 0, 0, set())

    tree_pids: set[int] = {root_pid}
    tree_pids.update(session_pids)
    queue: deque[int] = deque(tree_pids)
    while queue:
        current = queue.popleft()
        for child_pid in children_by_ppid.get(current, ()):
            if child_pid not in tree_pids:
                tree_pids.add(child_pid)
                queue.append(child_pid)

    main_rss_kb = 0
    children_rss_kb = 0
    child_names: set[str] = set()

    for pid in tree_pids:
        name, rss_kb = read_proc_status(pid)
        if rss_kb is None:
            continue
        if pid == root_pid:
            main_rss_kb += rss_kb
        else:
            children_rss_kb += rss_kb
            if name:
                child_names.add(name)

    return (main_rss_kb, children_rss_kb, main_rss_kb + children_rss_kb, child_names)


def terminate_process_group(pgid: int) -> None:
    """Terminate and reap-force a subprocess group cleanly using SIGTERM then SIGKILL."""
    try:
        os.killpg(pgid, signal.SIGTERM)
    except ProcessLookupError:
        return
    except OSError:
        pass

    deadline = time.monotonic() + 0.5
    while time.monotonic() < deadline:
        try:
            os.killpg(pgid, 0)
        except ProcessLookupError:
            return
        except OSError:
            break
        time.sleep(0.05)

    try:
        os.killpg(pgid, signal.SIGKILL)
    except ProcessLookupError:
        return
    except OSError:
        pass


def _drain_stream(stream: Any, chunks: list[bytes]) -> None:
    """Read a subprocess byte stream cleanly without waiting to fill a 64 KiB buffer."""
    if stream is None:
        return
    try:
        read_fn = getattr(stream, "read1", stream.read)
        while True:
            data = read_fn(8192)
            if not data:
                break
            chunks.append(data)
    except OSError:
        pass
    finally:
        try:
            stream.close()
        except OSError:
            pass


def run_subprocess_with_proc_sampler(
    cmd: list[str],
    cwd: Path,
    env: dict[str, str],
    timeout_s: float = BENCH_TIMEOUT_S,
    poll_interval_s: float = PROC_POLL_INTERVAL_S,
) -> dict[str, Any]:
    """Run cmd in a dedicated process group while sampling /proc RSS every 10 ms."""
    start_mono = time.monotonic()
    proc = subprocess.Popen(
        cmd,
        cwd=str(cwd),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
    )

    stdout_chunks: list[bytes] = []
    stderr_chunks: list[bytes] = []
    out_thread = threading.Thread(target=_drain_stream, args=(proc.stdout, stdout_chunks), daemon=True)
    err_thread = threading.Thread(target=_drain_stream, args=(proc.stderr, stderr_chunks), daemon=True)
    out_thread.start()
    err_thread.start()

    main_peak_rss_kb = 0
    child_peak_rss_kb = 0
    tree_peak_rss_kb = 0
    child_names: set[str] = set()
    sample_count = 0
    timed_out = False
    returncode: int | None = None

    try:
        next_tick = start_mono
        while True:
            main_rss, child_rss, tree_rss, names = sample_process_tree(proc.pid)
            if main_rss > 0 or child_rss > 0 or tree_rss > 0:
                sample_count += 1
                main_peak_rss_kb = max(main_peak_rss_kb, main_rss)
                child_peak_rss_kb = max(child_peak_rss_kb, child_rss)
                tree_peak_rss_kb = max(tree_peak_rss_kb, tree_rss)
                child_names.update(names)

            returncode = proc.poll()
            if returncode is not None:
                break

            now = time.monotonic()
            if now - start_mono >= timeout_s:
                timed_out = True
                terminate_process_group(proc.pid)
                returncode = proc.wait()
                break

            next_tick += poll_interval_s
            sleep_for = next_tick - time.monotonic()
            if sleep_for > 0:
                time.sleep(sleep_for)
            else:
                next_tick = time.monotonic()
    except BaseException:
        if proc.poll() is None:
            terminate_process_group(proc.pid)
            try:
                proc.wait(timeout=2.0)
            except subprocess.TimeoutExpired:
                pass
        raise
    finally:
        if proc.poll() is None:
            terminate_process_group(proc.pid)
            try:
                proc.wait(timeout=2.0)
            except subprocess.TimeoutExpired:
                pass
        else:
            # Allow buffered stdout/stderr lines to reach reader threads, then reap orphan grandchildren holding pipes open.
            out_thread.join(timeout=0.2)
            terminate_process_group(proc.pid)
        out_thread.join(timeout=1.0)
        err_thread.join(timeout=1.0)

    wall_clock_ms = (time.monotonic() - start_mono) * 1000.0
    stdout_text = b"".join(stdout_chunks).decode("utf-8", errors="replace")
    stderr_text = b"".join(stderr_chunks).decode("utf-8", errors="replace")

    return {
        "returncode": returncode,
        "timedOut": timed_out,
        "stdout": stdout_text,
        "stderr": stderr_text,
        "proc": {
            "mainPeakRssKb": main_peak_rss_kb,
            "childPeakRssKb": child_peak_rss_kb,
            "treePeakRssKb": tree_peak_rss_kb,
            "childNames": sorted(child_names),
            "wallClockMs": round(wall_clock_ms, 3),
            "sampleCount": sample_count,
        },
    }


def parse_bench_stdout(stdout_text: str) -> tuple[str | None, dict[str, Any] | None]:
    """Extract the benchmark marker and decoded JSON payload from process stdout."""
    for line in reversed(stdout_text.splitlines()):
        stripped = line.strip()
        for prefix in BENCH_PREFIXES:
            if stripped.startswith(prefix):
                raw_json = stripped[len(prefix) :].strip()
                try:
                    payload = json.loads(raw_json)
                except json.JSONDecodeError:
                    continue
                if isinstance(payload, dict):
                    return (prefix.rstrip(":"), payload)
    return (None, None)


def extract_normalized_metrics(payload: dict[str, Any], proc_metrics: dict[str, Any]) -> dict[str, float | None]:
    """Normalize common timing, FPS, and RSS fields across all framework benchmark payloads."""
    startup_ms = payload.get("startupMs")
    if startup_ms is None:
        startup_ms = payload.get("startupToReadyMs")

    first_frame_ms = payload.get("firstFrameMs")
    if first_frame_ms is None:
        first_frame_ms = payload.get("headlessFirstFrameMs")
    if first_frame_ms is None:
        first_frame_ms = payload.get("firstPaintMs")

    fps = payload.get("effectiveFps")
    if fps is None:
        fps = payload.get("fps")

    return {
        "startupMs": _as_float(startup_ms),
        "firstFrameMs": _as_float(first_frame_ms),
        "interactiveReadyMs": _as_float(payload.get("interactiveReadyMs")),
        "ipcMs": _as_float(payload.get("ipcMs")),
        "workloadLoadMs": _as_float(payload.get("workloadLoadMs")),
        "parseMs": _as_float(payload.get("parseMs")),
        "analyticsMs": _as_float(payload.get("analyticsMs")),
        "sessionizeMs": _as_float(payload.get("sessionizeMs")),
        "totalCoreMs": _as_float(payload.get("totalCoreMs")),
        "avgFrameMs": _as_float(payload.get("avgFrameMs")),
        "p95FrameMs": _as_float(payload.get("p95FrameMs")),
        "maxFrameMs": _as_float(payload.get("maxFrameMs")),
        "fps": _as_float(fps),
        "idleRssKb": _as_float(payload.get("idleRssKb")),
        "loadedRssKb": _as_float(payload.get("loadedRssKb")),
        "postBenchRssKb": _as_float(payload.get("postBenchRssKb")),
        "mainPeakRssKb": _as_float(proc_metrics.get("mainPeakRssKb")),
        "childPeakRssKb": _as_float(proc_metrics.get("childPeakRssKb")),
        "treePeakRssKb": _as_float(proc_metrics.get("treePeakRssKb")),
        "wallClockMs": _as_float(proc_metrics.get("wallClockMs")),
    }


def _as_float(value: Any) -> float | None:
    """Convert int/float values to float while rejecting booleans and None."""
    if isinstance(value, bool) or value is None:
        return None
    if isinstance(value, (int, float)):
        return float(value)
    return None


def summarize_numeric(values: list[float]) -> dict[str, float | int]:
    """Compute median, min, max, and count across numeric trial values."""
    return {
        "median": round(float(statistics.median(values)), 3),
        "min": round(float(min(values)), 3),
        "max": round(float(max(values)), 3),
        "count": len(values),
    }


def aggregate_framework_trials(trials: list[dict[str, Any]]) -> dict[str, Any]:
    """Aggregate normalized and proc metrics across successful trials."""
    successful = [t for t in trials if t.get("status") == "ok"]
    fallback_count = sum(1 for t in successful if t.get("fallbackToHeadless"))
    all_child_names: set[str] = set()
    for trial in trials:
        proc_info = trial.get("proc") or {}
        for name in proc_info.get("childNames", []):
            all_child_names.add(name)

    metric_buckets: dict[str, list[float]] = {}
    for trial in successful:
        normalized = trial.get("normalized") or {}
        for key, val in normalized.items():
            if val is not None:
                metric_buckets.setdefault(key, []).append(float(val))

    summary: dict[str, Any] = {
        key: summarize_numeric(vals) for key, vals in metric_buckets.items() if vals
    }

    return {
        "trialCount": len(trials),
        "successCount": len(successful),
        "failedCount": len(trials) - len(successful),
        "fallbackToHeadlessCount": fallback_count,
        "childNames": sorted(all_child_names),
        "metrics": summary,
    }


def build_bench_command(spec: FrameworkSpec, bench_mode: str) -> tuple[list[str], dict[str, str]]:
    """Build subprocess command and environment for headless or live benchmark execution."""
    env = os.environ.copy()
    if bench_mode == "headless":
        return ([str(spec.binary_path), "--headless-bench"], env)
    env["YAPBOOK_BENCH_AUTO_EXIT"] = "1"
    return ([str(spec.binary_path), "--bench"], env)


def run_benchmark_mode(
    bench_mode: str,
    trials: int,
    timeout_s: float = BENCH_TIMEOUT_S,
) -> dict[str, Any]:
    """Execute benchmark trials for all eligible frameworks in headless or live mode."""
    target_specs = [
        spec for spec in FRAMEWORKS if bench_mode == "live" or spec.supports_headless
    ]
    results: dict[str, Any] = {}

    for spec in target_specs:
        if not spec.binary_path.is_file():
            results[spec.name] = {
                "displayName": spec.display_name,
                "binaryPath": str(spec.binary_path),
                "status": "missing_binary",
                "summary": aggregate_framework_trials([]),
                "trials": [],
            }
            continue

        cmd, env = build_bench_command(spec, bench_mode)
        trial_records: list[dict[str, Any]] = []

        for trial_idx in range(1, trials + 1):
            run_info = run_subprocess_with_proc_sampler(
                cmd=cmd,
                cwd=spec.project_dir,
                env=env,
                timeout_s=timeout_s,
            )
            marker, payload = parse_bench_stdout(run_info["stdout"])
            fallback_headless = (
                payload is not None and payload.get("mode") == "windowed-fallback-headless"
            )

            error_msg: str | None = None
            if run_info["timedOut"]:
                error_msg = f"timed out after {timeout_s:.1f}s"
            elif run_info["returncode"] != 0:
                stderr_tail = run_info["stderr"].strip().splitlines()[-3:]
                tail_text = " | ".join(stderr_tail) if stderr_tail else "no stderr"
                error_msg = f"exited with code {run_info['returncode']}: {tail_text}"
            elif payload is None:
                error_msg = "missing YAPBOOK benchmark JSON output on stdout"
            elif (payload.get("frameCount") or 0) < 120:
                error_msg = (
                    f"incomplete benchmark frameCount ({payload.get('frameCount') or 0} < 120)"
                )

            status = "ok" if error_msg is None else "error"
            normalized = (
                extract_normalized_metrics(payload, run_info["proc"])
                if payload is not None
                else {}
            )

            trial_records.append(
                {
                    "trial": trial_idx,
                    "status": status,
                    "error": error_msg,
                    "returncode": run_info["returncode"],
                    "timedOut": run_info["timedOut"],
                    "marker": marker,
                    "fallbackToHeadless": fallback_headless,
                    "proc": run_info["proc"],
                    "normalized": normalized,
                    "payload": payload,
                }
            )

        summary = aggregate_framework_trials(trial_records)
        overall_status = (
            "ok"
            if summary["successCount"] == trials
            else ("partial" if summary["successCount"] > 0 else "error")
        )
        results[spec.name] = {
            "displayName": spec.display_name,
            "binaryPath": str(spec.binary_path),
            "command": cmd,
            "status": overall_status,
            "summary": summary,
            "trials": trial_records,
        }

    return results


def is_path_readonly(path: Path) -> bool:
    """Return True if path (or its nearest existing ancestor) is not writable."""
    probe = path
    while not probe.exists() and probe != probe.parent:
        probe = probe.parent
    if not probe.exists():
        return True
    if not os.access(probe, os.W_OK):
        return True
    try:
        st = os.statvfs(probe)
        rdonly_flag = getattr(os, "ST_RDONLY", 1)
        if bool(st.f_flag & rdonly_flag):
            return True
    except OSError:
        return True
    return False


def ensure_persistent_cargo_home(orig_cargo_home: Path) -> Path:
    """Create or reuse a persistent /tmp CARGO_HOME symlinking cached crates, indexes, and git checkouts."""
    cache_root = Path(tempfile.gettempdir()) / f"yapbook-cargo-home-{os.getuid()}"
    cache_root.mkdir(parents=True, exist_ok=True)

    skip_top = {
        "registry",
        "git",
        ".package-cache",
        ".package-cache-mutate",
        ".global-cache",
    }
    if orig_cargo_home.is_dir():
        for entry in orig_cargo_home.iterdir():
            if entry.name in skip_top:
                continue
            dst = cache_root / entry.name
            if not dst.exists() and not dst.is_symlink():
                os.symlink(entry, dst)

    reg_dir = cache_root / "registry"
    reg_src_dir = reg_dir / "src"
    reg_src_dir.mkdir(parents=True, exist_ok=True)

    orig_reg = orig_cargo_home / "registry"
    for sub in ("cache", "index"):
        orig_sub = orig_reg / sub
        dst_sub = reg_dir / sub
        if orig_sub.exists() and not dst_sub.exists() and not dst_sub.is_symlink():
            os.symlink(orig_sub, dst_sub)

    orig_src = orig_reg / "src"
    if orig_src.is_dir():
        for idx_dir in orig_src.iterdir():
            if not idx_dir.is_dir():
                continue
            dst_idx = reg_src_dir / idx_dir.name
            dst_idx.mkdir(parents=True, exist_ok=True)
            for crate_dir in idx_dir.iterdir():
                dst_crate = dst_idx / crate_dir.name
                if not dst_crate.exists() and not dst_crate.is_symlink():
                    os.symlink(crate_dir, dst_crate)

    orig_git = orig_cargo_home / "git"
    if orig_git.is_dir():
        git_dir = cache_root / "git"
        git_dir.mkdir(parents=True, exist_ok=True)
        for sub in ("db", "checkouts"):
            orig_sub = orig_git / sub
            if orig_sub.is_dir():
                dst_sub = git_dir / sub
                dst_sub.mkdir(parents=True, exist_ok=True)
                for child in orig_sub.iterdir():
                    dst_child = dst_sub / child.name
                    if not dst_child.exists() and not dst_child.is_symlink():
                        os.symlink(child, dst_child)

    return cache_root


def is_readonly_cargo_error(stderr_text: str) -> bool:
    """Detect Cargo failures caused by a read-only CARGO_HOME or registry/src."""
    lowered = stderr_text.lower()
    markers = (
        "read-only file system",
        "os error 30",
        "permission denied",
        "failed to lock",
    )
    return any(marker in lowered for marker in markers)


def run_timed_command(cmd: list[str], cwd: Path, env: dict[str, str]) -> dict[str, Any]:
    """Run a build command with a bounded timeout and return timing and status details."""
    t0 = time.monotonic()
    proc = subprocess.run(
        cmd,
        cwd=str(cwd),
        env=env,
        capture_output=True,
        text=True,
        timeout=BUILD_TIMEOUT_S,
        check=False,
    )
    elapsed_ms = (time.monotonic() - t0) * 1000.0
    return {
        "command": cmd,
        "returncode": proc.returncode,
        "elapsedMs": round(elapsed_ms, 3),
        "elapsedS": round(elapsed_ms / 1000.0, 3),
        "stderrTail": proc.stderr.strip().splitlines()[-8:] if proc.returncode != 0 else [],
    }


def run_framework_release_build(
    spec: FrameworkSpec,
    cargo_home_override: Path | None,
    clean_target_dir: Path | None,
) -> dict[str, Any]:
    """Run frontend (if Tauri) and Cargo offline release build for one framework."""
    base_env = os.environ.copy()
    if clean_target_dir is not None:
        base_env["CARGO_TARGET_DIR"] = str(clean_target_dir)

    steps: list[dict[str, Any]] = []
    frontend_ms = 0.0

    if spec.frontend_dir is not None:
        pnpm_cmd = ["pnpm", "--dir", str(spec.frontend_dir), "build"]
        pnpm_res = run_timed_command(pnpm_cmd, cwd=spec.project_dir, env=base_env)
        steps.append({"step": "pnpm-build", **pnpm_res})
        frontend_ms = float(pnpm_res["elapsedMs"])
        if pnpm_res["returncode"] != 0:
            return {
                "status": "error",
                "frontendMs": frontend_ms,
                "cargoMs": None,
                "totalMs": frontend_ms,
                "cargoHomeMode": "none",
                "steps": steps,
            }

    cargo_cmd = ["cargo"]
    if spec.cargo_toolchain:
        cargo_cmd.append(spec.cargo_toolchain)
    cargo_cmd.extend(
        [
            "build",
            "--manifest-path",
            str(spec.cargo_manifest),
            "--offline",
            "--release",
        ]
    )
    if spec.cargo_features:
        cargo_cmd.extend(["--features", ",".join(spec.cargo_features)])

    orig_cargo_home = Path(
        os.environ.get("CARGO_HOME") or os.path.expanduser("~/.cargo")
    ).resolve()
    registry_src_readonly = is_path_readonly(orig_cargo_home / "registry" / "src")

    if cargo_home_override is not None:
        cargo_env = dict(base_env)
        cargo_env["CARGO_HOME"] = str(cargo_home_override)
        cargo_res = run_timed_command(cargo_cmd, cwd=spec.project_dir, env=cargo_env)
        cargo_mode = "explicit"
    elif clean_target_dir is not None and registry_src_readonly:
        persistent_cargo_home = ensure_persistent_cargo_home(orig_cargo_home)
        cargo_env = dict(base_env)
        cargo_env["CARGO_HOME"] = str(persistent_cargo_home)
        cargo_res = run_timed_command(cargo_cmd, cwd=spec.project_dir, env=cargo_env)
        cargo_mode = "temp-symlinked"
    else:
        # Preserve existing CARGO_HOME first so incremental fingerprints stay valid.
        cargo_res = run_timed_command(cargo_cmd, cwd=spec.project_dir, env=base_env)
        cargo_mode = "default"
        if (
            cargo_res["returncode"] != 0
            and registry_src_readonly
            and is_readonly_cargo_error("\n".join(cargo_res["stderrTail"]))
        ):
            persistent_cargo_home = ensure_persistent_cargo_home(orig_cargo_home)
            cargo_env = dict(base_env)
            cargo_env["CARGO_HOME"] = str(persistent_cargo_home)
            cargo_res = run_timed_command(cargo_cmd, cwd=spec.project_dir, env=cargo_env)
            cargo_mode = "temp-symlinked-fallback"

    steps.append({"step": "cargo-build", **cargo_res})
    cargo_ms = float(cargo_res["elapsedMs"])
    total_ms = round(frontend_ms + cargo_ms, 3)

    return {
        "status": "ok" if cargo_res["returncode"] == 0 else "error",
        "frontendMs": round(frontend_ms, 3) if spec.frontend_dir is not None else None,
        "cargoMs": round(cargo_ms, 3),
        "totalMs": total_ms,
        "cargoHomeMode": cargo_mode,
        "steps": steps,
    }


def measure_incremental_builds(cargo_home_override: Path | None) -> dict[str, Any]:
    """Touch each framework's main entry file(s), run offline release build, and restore mtimes."""
    results: dict[str, Any] = {}
    for spec in FRAMEWORKS:
        saved_times: list[tuple[Path, int, int]] = []
        try:
            for entry in spec.entry_files:
                if entry.exists():
                    st = entry.stat()
                    saved_times.append((entry, st.st_atime_ns, st.st_mtime_ns))
                    os.utime(entry, None)

            build_res = run_framework_release_build(
                spec=spec,
                cargo_home_override=cargo_home_override,
                clean_target_dir=None,
            )
            build_res["displayName"] = spec.display_name
            build_res["touchedFiles"] = [str(p) for p, _, _ in saved_times]
            results[spec.name] = build_res
        finally:
            for entry, atime_ns, mtime_ns in saved_times:
                try:
                    os.utime(entry, ns=(atime_ns, mtime_ns))
                except OSError:
                    pass
    return results


def measure_clean_builds(cargo_home_override: Path | None) -> dict[str, Any]:
    """Measure cold release builds inside temporary CARGO_TARGET_DIRs without touching target/."""
    results: dict[str, Any] = {}
    for spec in FRAMEWORKS:
        with tempfile.TemporaryDirectory(prefix=f"yapbook-clean-{spec.name}-") as tmp_target:
            build_res = run_framework_release_build(
                spec=spec,
                cargo_home_override=cargo_home_override,
                clean_target_dir=Path(tmp_target),
            )
        build_res["displayName"] = spec.display_name
        results[spec.name] = build_res
    return results


def _fmt_num(value: Any, decimals: int = 2, suffix: str = "") -> str:
    """Format numeric value for ASCII tables, falling back to N/A."""
    if value is None:
        return "N/A"
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        if decimals == 0:
            return f"{int(round(value))}{suffix}"
        return f"{value:.{decimals}f}{suffix}"
    return str(value)


def _format_table(headers: list[str], rows: list[list[str]]) -> str:
    """Render a clean plain-ASCII table with padded columns."""
    widths = [len(h) for h in headers]
    for row in rows:
        for idx, cell in enumerate(row):
            widths[idx] = max(widths[idx], len(cell))

    def render_row(cells: list[str]) -> str:
        return " | ".join(cell.ljust(widths[idx]) for idx, cell in enumerate(cells))

    sep = "-+-".join("-" * w for w in widths)
    lines = [render_row(headers), sep]
    lines.extend(render_row(row) for row in rows)
    return "\n".join(lines)


def _metric_median(summary: dict[str, Any], key: str) -> float | None:
    """Safely extract median value for metric key from framework summary."""
    metric = (summary.get("metrics") or {}).get(key)
    if isinstance(metric, dict):
        return _as_float(metric.get("median"))
    return None


def print_summary(report: dict[str, Any]) -> None:
    """Print structured plain-text summary tables to stdout."""
    meta = report["metadata"]
    print(
        f"Yapbook Framework Comparison Benchmark "
        f"(mode={meta['mode']}, trials={meta['trials']})"
    )
    print(f"Host: {meta['host']} | Python: {meta['pythonVersion']}")
    toolchains = meta["toolchains"]
    print(
        f"Toolchains: default={toolchains.get('defaultRustc') or 'missing'} | "
        f"nightly={toolchains.get('nightlyRustc') or 'missing'}"
    )

    static_data = report.get("static")
    if static_data:
        print("\n[Static Artifacts & Dependencies]")
        headers = [
            "Framework",
            "Cargo.lock",
            "Unstripped",
            "Stripped",
            "Toolchain",
        ]
        rows: list[list[str]] = []
        for name, item in static_data["frameworks"].items():
            binary = item["binary"]
            rows.append(
                [
                    item["displayName"],
                    _fmt_num(item["cargoLockPackages"], 0, " pkgs"),
                    _fmt_num(binary["unstrippedMib"], 2, " MiB"),
                    _fmt_num(binary["strippedMib"], 2, " MiB"),
                    item["toolchain"],
                ]
            )
        print(_format_table(headers, rows))

        tauri_fe = (static_data["frameworks"].get("tauri") or {}).get("frontend")
        if tauri_fe:
            print(
                "Tauri Frontend Footprint: "
                f"pnpm-lock packages={_fmt_num(tauri_fe['pnpmLockPackages'], 0)}, "
                f"dist={_fmt_num(tauri_fe['distMib'], 3, ' MiB')} "
                f"({_fmt_num(tauri_fe['distBytes'], 0, ' B')}), "
                f"node_modules={_fmt_num(tauri_fe['nodeModulesMib'], 2, ' MiB')} "
                f"({_fmt_num(tauri_fe['nodeModulesBytes'], 0, ' B')})"
            )

    for section_key, section_title in (
        ("headless", "Headless Benchmarks (Median across trials)"),
        ("live", "Live Windowed Benchmarks (Median across trials)"),
    ):
        section = report.get(section_key)
        if not section:
            continue
        print(f"\n[{section_title}]")
        headers = [
            "Framework",
            "OK/N",
            "1stFrame",
            "Core",
            "FPS",
            "AvgFrame",
            "P95Frame",
            "TreePeak",
            "ChildPeak",
            "Wall",
            "Children",
        ]
        rows = []
        for _name, fw in section.items():
            summary = fw["summary"]
            child_names = ", ".join(summary.get("childNames") or []) or "-"
            ok_str = f"{summary['successCount']}/{summary['trialCount']}"
            if summary.get("fallbackToHeadlessCount"):
                ok_str += " (headless-fallback)"
            rows.append(
                [
                    fw["displayName"],
                    ok_str,
                    _fmt_num(_metric_median(summary, "firstFrameMs"), 1, " ms"),
                    _fmt_num(_metric_median(summary, "totalCoreMs"), 1, " ms"),
                    _fmt_num(_metric_median(summary, "fps"), 1),
                    _fmt_num(_metric_median(summary, "avgFrameMs"), 2, " ms"),
                    _fmt_num(_metric_median(summary, "p95FrameMs"), 2, " ms"),
                    _fmt_num(
                        bytes_to_mib(
                            int(_metric_median(summary, "treePeakRssKb") or 0) * 1024
                        )
                        if _metric_median(summary, "treePeakRssKb") is not None
                        else None,
                        1,
                        " MiB",
                    ),
                    _fmt_num(
                        bytes_to_mib(
                            int(_metric_median(summary, "childPeakRssKb") or 0) * 1024
                        )
                        if _metric_median(summary, "childPeakRssKb") is not None
                        else None,
                        1,
                        " MiB",
                    ),
                    _fmt_num(_metric_median(summary, "wallClockMs"), 0, " ms"),
                    child_names,
                ]
            )
        print(_format_table(headers, rows))

    for build_key, build_title in (
        ("incrementalBuilds", "Incremental Release Rebuild Latency"),
        ("cleanBuilds", "Clean Release Build Latency"),
    ):
        build_data = report.get(build_key)
        if not build_data:
            continue
        print(f"\n[{build_title}]")
        headers = ["Framework", "Status", "Frontend", "Cargo", "Total", "CARGO_HOME"]
        rows = []
        for _name, item in build_data.items():
            rows.append(
                [
                    item["displayName"],
                    item["status"],
                    _fmt_num(item.get("frontendMs"), 0, " ms"),
                    _fmt_num(item.get("cargoMs"), 0, " ms"),
                    _fmt_num(item.get("totalMs"), 0, " ms"),
                    item.get("cargoHomeMode", "-"),
                ]
            )
        print(_format_table(headers, rows))


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse CLI options for the Yapbook benchmark runner."""
    parser = argparse.ArgumentParser(
        description="Automated benchmark runner for Yapbook UI framework comparison."
    )
    parser.add_argument(
        "--trials",
        type=int,
        default=3,
        help="Number of trials per benchmark mode (default: 3).",
    )
    parser.add_argument(
        "--mode",
        choices=("all", "static", "headless", "live"),
        default="all",
        help="Benchmark mode to run (default: all).",
    )
    parser.add_argument(
        "--measure-incremental",
        action="store_true",
        help="Measure offline incremental release rebuild latency.",
    )
    parser.add_argument(
        "--measure-clean-builds",
        action="store_true",
        help="Measure cold release builds into a temporary CARGO_TARGET_DIR.",
    )
    parser.add_argument(
        "--cargo-home",
        type=Path,
        default=None,
        help="Explicit CARGO_HOME path for build measurements.",
    )
    parser.add_argument(
        "--output-json",
        type=Path,
        default=DEFAULT_OUTPUT_JSON,
        help=f"Output JSON file path (default: {DEFAULT_OUTPUT_JSON}).",
    )
    args = parser.parse_args(argv)
    if args.trials < 1:
        parser.error("--trials must be >= 1")
    return args


def main(argv: list[str] | None = None) -> int:
    """Run selected Yapbook benchmarks, print summary tables, and write JSON report."""
    args = parse_args(argv)
    cargo_home_override = args.cargo_home.expanduser().resolve() if args.cargo_home else None
    toolchains = collect_toolchain_metadata()

    report: dict[str, Any] = {
        "metadata": {
            "generatedAtUtc": datetime.now(timezone.utc).isoformat(),
            "host": platform.platform(),
            "pythonVersion": platform.python_version(),
            "mode": args.mode,
            "trials": args.trials,
            "timeoutSeconds": BENCH_TIMEOUT_S,
            "pollIntervalMs": int(PROC_POLL_INTERVAL_S * 1000),
            "toolchains": toolchains,
        },
        "static": None,
        "headless": None,
        "live": None,
        "incrementalBuilds": None,
        "cleanBuilds": None,
    }

    if args.mode in ("all", "static"):
        report["static"] = collect_static_metrics(toolchains)
    if args.mode in ("all", "headless"):
        report["headless"] = run_benchmark_mode("headless", args.trials)
    if args.mode in ("all", "live"):
        report["live"] = run_benchmark_mode("live", args.trials)
    if args.measure_incremental:
        report["incrementalBuilds"] = measure_incremental_builds(cargo_home_override)
    if args.measure_clean_builds:
        report["cleanBuilds"] = measure_clean_builds(cargo_home_override)

    output_path = args.output_json.expanduser()
    output_path.parent.mkdir(parents=True, exist_ok=True)
    with output_path.open("w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2)
        handle.write("\n")

    print_summary(report)
    print(f"\nWrote JSON report to {output_path.resolve()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
