import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ComicCanvasTab } from "./components/ComicCanvasTab";
import { OverviewTab } from "./components/OverviewTab";
import { SessionsTab } from "./components/SessionsTab";
import type {
  BenchResultPayload,
  BenchmarkWorkload,
  ComicPanelSpec,
  ViewTab,
} from "./types";
import "./App.css";

const BENCH_FRAME_COUNT = 120;

interface StartupTimings {
  startupMs: number;
  firstPaintMs: number;
  interactiveReadyMs: number;
  ipcMs: number;
  idleRssKb: number;
  loadedRssKb: number;
}

function nextFrame(): Promise<number> {
  return new Promise((resolve) => {
    window.requestAnimationFrame(resolve);
  });
}

async function waitFrames(count: number): Promise<void> {
  for (let i = 0; i < count; i += 1) {
    await nextFrame();
  }
}

function clonePanels(panels: ComicPanelSpec[]): ComicPanelSpec[] {
  return panels.map((panel) => ({
    ...panel,
    bubbles: panel.bubbles.map((bubble) => ({ ...bubble })),
  }));
}

function formatRssMb(rssKb: number | null): string {
  if (rssKb === null || rssKb <= 0) {
    return "--";
  }
  return `${(rssKb / 1024).toFixed(1)} MB (${rssKb.toLocaleString()} KB)`;
}

function formatError(err: unknown): string {
  if (typeof err === "string") {
    return err;
  }
  if (err && typeof err === "object" && "message" in err) {
    const record = err as { kind?: string; message?: string };
    return record.kind ? `${record.kind}: ${record.message}` : String(record.message);
  }
  return String(err);
}

function computeFrameStats(frameDeltas: number[]) {
  if (frameDeltas.length === 0) {
    return { avgFrameMs: 0, p95FrameMs: 0, maxFrameMs: 0, fps: 0 };
  }
  const total = frameDeltas.reduce((acc, delta) => acc + delta, 0);
  const avgFrameMs = total / frameDeltas.length;
  const sorted = [...frameDeltas].sort((a, b) => a - b);
  const p95Index = Math.min(
    sorted.length - 1,
    Math.floor(0.95 * (sorted.length - 1)),
  );
  const p95FrameMs = sorted[p95Index];
  const maxFrameMs = sorted[sorted.length - 1];
  const fps = avgFrameMs > 0 ? 1000 / avgFrameMs : 0;
  return { avgFrameMs, p95FrameMs, maxFrameMs, fps };
}

function App() {
  const [workload, setWorkload] = useState<BenchmarkWorkload | null>(null);
  const [panels, setPanels] = useState<ComicPanelSpec[]>([]);
  const [activeTab, setActiveTab] = useState<ViewTab>("overview");
  const [highSignalOnly, setHighSignalOnly] = useState(false);
  const [benchHoveredHeatmap, setBenchHoveredHeatmap] = useState<{
    dayIndex: number;
    hour: number;
  } | null>(null);
  const [rssKb, setRssKb] = useState<number | null>(null);
  const [ipcMs, setIpcMs] = useState<number | null>(null);
  const [startupTimings, setStartupTimings] = useState<StartupTimings | null>(null);
  const [benchReport, setBenchReport] = useState<BenchResultPayload | null>(null);
  const [benchRunning, setBenchRunning] = useState(false);
  const [loading, setLoading] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [statusNote, setStatusNote] = useState("Initializing Tauri IPC bridge...");

  const sessionsScrollRef = useRef<HTMLDivElement | null>(null);
  const comicStageRefs = useRef<Record<number, HTMLDivElement | null>>({});
  const initGuardRef = useRef(false);
  const benchGuardRef = useRef(false);

  const highSignalCount = useMemo(() => {
    if (!workload) {
      return 0;
    }
    return workload.sessions.reduce(
      (count, session) => count + (session.isHighSignal ? 1 : 0),
      0,
    );
  }, [workload]);

  const moveBubble = useCallback(
    (panelId: number, bubbleId: string, x: number, y: number) => {
      setPanels((prevPanels) =>
        prevPanels.map((panel) => {
          if (panel.panelId !== panelId) {
            return panel;
          }
          return {
            ...panel,
            bubbles: panel.bubbles.map((bubble) =>
              bubble.id === bubbleId ? { ...bubble, x, y } : bubble,
            ),
          };
        }),
      );
    },
    [],
  );

  const resetBubbleLayout = useCallback(() => {
    if (workload) {
      setPanels(clonePanels(workload.comicPanels));
    }
  }, [workload]);

  const refreshRss = useCallback(async () => {
    try {
      const liveRss = await invoke<number>("read_process_rss_kb");
      setRssKb(liveRss);
      return liveRss;
    } catch {
      return rssKb ?? 0;
    }
  }, [rssKb]);

  const runBenchmarkSequence = useCallback(
    async (targetWorkload: BenchmarkWorkload, timings: StartupTimings) => {
      if (benchGuardRef.current) {
        return;
      }
      benchGuardRef.current = true;
      setBenchRunning(true);
      setStatusNote("Running 120-frame parity benchmark across Overview, Sessions, and Comic...");

      try {
        setActiveTab("overview");
        setHighSignalOnly(false);
        setBenchHoveredHeatmap(null);
        setPanels(clonePanels(targetWorkload.comicPanels));
        await waitFrames(1);

        const targetPanel = targetWorkload.comicPanels[0];
        const targetPanelId = targetPanel?.panelId ?? 1;
        const targetBubble = targetPanel?.bubbles[0];
        const targetBubbleId = targetBubble?.id ?? "p1-b1";
        const targetBubbleWidth = targetBubble?.width ?? 220;
        const targetBubbleHeight = targetBubble?.height ?? 74;

        const frameDeltas: number[] = [];
        let prevTs = await nextFrame();

        for (let frame = 0; frame < BENCH_FRAME_COUNT; frame += 1) {
          if (frame < 30) {
            if (frame === 0) {
              setActiveTab("overview");
            }
            setBenchHoveredHeatmap({
              dayIndex: frame % 7,
              hour: (frame * 5) % 24,
            });
          } else if (frame < 75) {
            if (frame === 30) {
              setBenchHoveredHeatmap(null);
              setActiveTab("sessions");
              setHighSignalOnly(false);
            } else if (frame === 35) {
              setHighSignalOnly(true);
            } else if (frame === 42) {
              setHighSignalOnly(false);
            }

            const scrollEl = sessionsScrollRef.current;
            if (scrollEl) {
              const maxScroll = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
              const progress = (frame - 30) / 44;
              scrollEl.scrollTop = Math.round(maxScroll * progress);
            }
          } else {
            if (frame === 75) {
              setActiveTab("comic");
            }
            const phase = ((frame - 75) / 45) * Math.PI * 2;
            const rawX = 24 + 180 * (0.5 + 0.5 * Math.sin(phase));
            const rawY = 26 + 130 * (0.5 + 0.5 * Math.cos(phase * 1.5));
            const stageEl = comicStageRefs.current[targetPanelId];
            const stageWidth = stageEl?.clientWidth ?? 540;
            const stageHeight = stageEl?.clientHeight ?? 285;
            const maxX = Math.max(8, stageWidth - targetBubbleWidth - 8);
            const maxY = Math.max(8, stageHeight - targetBubbleHeight - 8);
            const nextX = Math.min(Math.max(rawX, 8), maxX);
            const nextY = Math.min(Math.max(rawY, 8), maxY);
            moveBubble(targetPanelId, targetBubbleId, nextX, nextY);
          }

          const nowTs = await nextFrame();
          frameDeltas.push(nowTs - prevTs);
          prevTs = nowTs;
        }

        setBenchHoveredHeatmap(null);

        const { avgFrameMs, p95FrameMs, maxFrameMs, fps } = computeFrameStats(frameDeltas);
        const postBenchRssKb = await invoke<number>("read_process_rss_kb");
        setRssKb(postBenchRssKb);

        const highSignalTotal = targetWorkload.sessions.reduce(
          (count, session) => count + (session.isHighSignal ? 1 : 0),
          0,
        );

        const report: BenchResultPayload = {
          framework: "tauri-v2-react",
          sourceLabel: targetWorkload.sourceLabel,
          startupMs: timings.startupMs,
          firstPaintMs: timings.firstPaintMs,
          interactiveReadyMs: timings.interactiveReadyMs,
          ipcMs: timings.ipcMs,
          workloadLoadMs: targetWorkload.totalCoreMs,
          parseMs: targetWorkload.parseMs,
          analyticsMs: targetWorkload.analyticsMs,
          sessionizeMs: targetWorkload.sessionizeMs,
          totalCoreMs: targetWorkload.totalCoreMs,
          totalMessages: targetWorkload.analytics.totalMessages,
          totalSessions: targetWorkload.sessions.length,
          highSignalSessions: highSignalTotal,
          frameCount: BENCH_FRAME_COUNT,
          avgFrameMs,
          p95FrameMs,
          maxFrameMs,
          fps,
          idleRssKb: timings.idleRssKb,
          loadedRssKb: timings.loadedRssKb,
          postBenchRssKb,
        };

        setBenchReport(report);
        setStatusNote(
          `Benchmark complete: ${fps.toFixed(1)} FPS (avg ${avgFrameMs.toFixed(2)} ms, p95 ${p95FrameMs.toFixed(2)} ms)`,
        );
        await invoke("report_bench_result", { result: report });
      } catch (err) {
        setErrorMsg(`Benchmark failed: ${formatError(err)}`);
        setStatusNote("Benchmark failed");
      } finally {
        setBenchHoveredHeatmap(null);
        benchGuardRef.current = false;
        setBenchRunning(false);
      }
    },
    [moveBubble],
  );

  const loadWorkloadFromCore = useCallback(async () => {
    setLoading(true);
    setErrorMsg(null);
    setStatusNote("Loading workload via yapbook-core...");

    try {
      const idleRssKb = await invoke<number>("read_process_rss_kb");
      const t0 = performance.now();
      const loaded = await invoke<BenchmarkWorkload>("load_workload");
      const roundtripMs = performance.now() - t0;

      setWorkload(loaded);
      setPanels(clonePanels(loaded.comicPanels));
      setHighSignalOnly(false);
      setIpcMs(roundtripMs);
      setLoading(false);
      setStatusNote(`Loaded ${loaded.sourceLabel}`);

      await waitFrames(1);
      const [interactiveReadyMs, loadedRssKb] = await Promise.all([
        invoke<number>("process_uptime_ms"),
        invoke<number>("read_process_rss_kb"),
      ]);

      const currentTimings: StartupTimings = {
        startupMs: startupTimings?.startupMs ?? performance.now(),
        firstPaintMs: startupTimings?.firstPaintMs ?? performance.now(),
        interactiveReadyMs,
        ipcMs: roundtripMs,
        idleRssKb,
        loadedRssKb,
      };

      setRssKb(loadedRssKb);
      setStartupTimings(currentTimings);
    } catch (err) {
      setErrorMsg(`Workload load error: ${formatError(err)}`);
      setStatusNote("Failed to load workload");
    } finally {
      setLoading(false);
    }
  }, [startupTimings]);

  useEffect(() => {
    if (initGuardRef.current) {
      return;
    }
    initGuardRef.current = true;

    async function bootstrap() {
      try {
        await nextFrame();
        const firstPaintMs = performance.now();

        const [, idleRssKb, rustStartupMs, rustBenchMode] = await Promise.all([
          invoke<string>("ping"),
          invoke<number>("read_process_rss_kb"),
          invoke<number>("process_uptime_ms"),
          invoke<boolean>("is_bench_mode"),
        ]);

        const urlBenchMode =
          new URLSearchParams(window.location.search).get("bench") === "1";
        const autoBench = urlBenchMode || rustBenchMode;

        setStatusNote("Hydrating benchmark workload over IPC...");
        const tIpcStart = performance.now();
        const loaded = await invoke<BenchmarkWorkload>("load_workload");
        const measuredIpcMs = performance.now() - tIpcStart;

        setWorkload(loaded);
        setPanels(clonePanels(loaded.comicPanels));
        setIpcMs(measuredIpcMs);
        setLoading(false);
        setStatusNote(`Ready (${loaded.sourceLabel})`);

        // Wait one frame so the Overview dashboard is committed and painted before sampling RSS and interactive readiness.
        await waitFrames(1);
        const [interactiveReadyMs, loadedRssKb] = await Promise.all([
          invoke<number>("process_uptime_ms"),
          invoke<number>("read_process_rss_kb"),
        ]);

        const timings: StartupTimings = {
          startupMs: rustStartupMs,
          firstPaintMs,
          interactiveReadyMs,
          ipcMs: measuredIpcMs,
          idleRssKb,
          loadedRssKb,
        };

        setRssKb(loadedRssKb);
        setStartupTimings(timings);

        if (autoBench) {
          await waitFrames(1);
          await runBenchmarkSequence(loaded, timings);
        }
      } catch (err) {
        setErrorMsg(`Initialization error: ${formatError(err)}`);
        setStatusNote("Initialization failed");
        setLoading(false);
      }
    }

    void bootstrap();
  }, [runBenchmarkSequence]);

  return (
    <div className="app-shell">
      <header className="top-header">
        <div className="header-brand-row">
          <div className="brand-block">
            <span className="framework-badge">Tauri v2 + React 19</span>
            <h1>Yapbook Benchmark Harness</h1>
          </div>

          <div className="header-actions">
            <button
              type="button"
              className="secondary-btn"
              onClick={() => void refreshRss()}
              disabled={benchRunning}
            >
              Refresh RSS
            </button>
            <button
              type="button"
              className="secondary-btn"
              onClick={() => void loadWorkloadFromCore()}
              disabled={loading || benchRunning}
            >
              Reload Workload
            </button>
            <button
              type="button"
              className="primary-btn"
              disabled={!workload || !startupTimings || benchRunning}
              onClick={() => {
                if (workload && startupTimings) {
                  void runBenchmarkSequence(workload, startupTimings);
                }
              }}
            >
              {benchRunning ? "Running 120-Frame Bench..." : "Run 120-Frame Bench"}
            </button>
          </div>
        </div>

        <div className="telemetry-strip">
          <div className="telemetry-pill">
            <span className="pill-label">Source</span>
            <span className="pill-value">
              {workload ? workload.sourceLabel : "Loading..."}
            </span>
          </div>
          <div className="telemetry-pill">
            <span className="pill-label">Lines</span>
            <span className="pill-value">
              {workload ? workload.parseStats.totalLines.toLocaleString() : "--"}
            </span>
          </div>
          <div className="telemetry-pill">
            <span className="pill-label">parse_ms</span>
            <span className="pill-value">
              {workload ? `${workload.parseMs.toFixed(2)} ms` : "--"}
            </span>
          </div>
          <div className="telemetry-pill">
            <span className="pill-label">analytics_ms</span>
            <span className="pill-value">
              {workload ? `${workload.analyticsMs.toFixed(2)} ms` : "--"}
            </span>
          </div>
          <div className="telemetry-pill">
            <span className="pill-label">sessionize_ms</span>
            <span className="pill-value">
              {workload ? `${workload.sessionizeMs.toFixed(2)} ms` : "--"}
            </span>
          </div>
          <div className="telemetry-pill">
            <span className="pill-label">ipc_ms</span>
            <span className="pill-value">
              {ipcMs !== null ? `${ipcMs.toFixed(2)} ms` : "--"}
            </span>
          </div>
          <div className="telemetry-pill">
            <span className="pill-label">Live RSS</span>
            <span className="pill-value">{formatRssMb(rssKb)}</span>
          </div>
        </div>

        <div className="nav-status-row">
          <nav className="tab-nav" aria-label="Benchmark views">
            <button
              type="button"
              className={`tab-btn ${activeTab === "overview" ? "is-active" : ""}`}
              onClick={() => setActiveTab("overview")}
            >
              Overview &amp; Heatmap
            </button>
            <button
              type="button"
              className={`tab-btn ${activeTab === "sessions" ? "is-active" : ""}`}
              onClick={() => setActiveTab("sessions")}
            >
              Sessions ({workload ? workload.sessions.length.toLocaleString() : "1K+"})
            </button>
            <button
              type="button"
              className={`tab-btn ${activeTab === "comic" ? "is-active" : ""}`}
              onClick={() => setActiveTab("comic")}
            >
              Comic Canvas
            </button>
          </nav>

          <div className="status-banner">
            <span className="status-text">{statusNote}</span>
            {benchReport && (
              <span className="bench-summary-chip">
                {benchReport.fps.toFixed(1)} FPS | avg {benchReport.avgFrameMs.toFixed(2)} ms |
                p95 {benchReport.p95FrameMs.toFixed(2)} ms | max{" "}
                {benchReport.maxFrameMs.toFixed(2)} ms
              </span>
            )}
          </div>
        </div>
      </header>

      <main className="main-content">
        {errorMsg && (
          <div className="error-banner" role="alert">
            {errorMsg}
          </div>
        )}

        {loading && !workload && (
          <div className="loading-card">
            Running Rust core parser, analytics, and sessionizer pipeline...
          </div>
        )}

        {workload && activeTab === "overview" && (
          <OverviewTab
            analytics={workload.analytics}
            sessions={workload.sessions}
            totalCoreMs={workload.totalCoreMs}
            highSignalCount={highSignalCount}
            benchHoveredCell={benchHoveredHeatmap}
          />
        )}

        {workload && activeTab === "sessions" && (
          <SessionsTab
            sessions={workload.sessions}
            scrollRef={sessionsScrollRef}
            highSignalOnly={highSignalOnly}
            onHighSignalOnlyChange={setHighSignalOnly}
          />
        )}

        {workload && activeTab === "comic" && (
          <ComicCanvasTab
            panels={panels}
            onMoveBubble={moveBubble}
            onResetLayout={resetBubbleLayout}
            stageRefs={comicStageRefs}
          />
        )}
      </main>
    </div>
  );
}

export default App;
