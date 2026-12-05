use gpui::{
    App, Bounds, Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PaintQuad, QuitMode, Rgba, ScrollStrategy, SharedString, Stateful,
    TitlebarOptions, UniformListScrollHandle, Window, WindowBounds, WindowOptions, canvas, div,
    point, prelude::*, px, relative, rgb, rgba, size, uniform_list,
};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;
use yapbook_core::{BenchmarkWorkload, ComicPanelSpec, SessionSummary, SpeechBubbleSpec};

mod gpui_platform {
    pub fn application() -> gpui::Application {
        gpui::Application::with_platform(gpui_linux::current_platform(false))
    }

    pub fn headless() -> gpui::Application {
        gpui::Application::with_platform(gpui_linux::current_platform(true))
    }
}

const BENCH_FRAME_COUNT: usize = 120;
const DEFAULT_STAGE_WIDTH: f32 = 540.0;
const DEFAULT_STAGE_HEIGHT: f32 = 268.0;
const BUBBLE_STAGE_PADDING: f32 = 8.0;
const SESSION_ROW_HEIGHT: f32 = 90.0;
const DAY_LABELS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const BG_PAPER: u32 = 0xf6f3ec;
const BG_HEADER: u32 = 0xfbf9f4;
const BG_SURFACE: u32 = 0xffffff;
const BG_MUTED: u32 = 0xefeae0;
const BG_LIST: u32 = 0xfcfaf6;
const BORDER_SUBTLE: u32 = 0xd9d1c3;
const INK_PRIMARY: u32 = 0x1f1c18;
const INK_MUTED: u32 = 0x625b50;
const ACCENT_TERRACOTTA: u32 = 0xb84422;
const ACCENT_STRONG: u32 = 0x933317;
const ACCENT_SOFT: u32 = 0xf9e8e2;
const TEAL_TEXT: u32 = 0x1d5c63;
const TEAL_SOFT: u32 = 0xe3f0f1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunMode {
    Interactive,
    WindowedBench,
    HeadlessBench,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Overview,
    Sessions,
    Comic,
}

impl ActiveTab {
    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview & Heatmap",
            Self::Sessions => "Sessions (1K+)",
            Self::Comic => "Comic Canvas",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct BubbleDragState {
    panel_id: u32,
    bubble_id: String,
    start_mouse_x: f32,
    start_mouse_y: f32,
    origin_x: f32,
    origin_y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BenchResult {
    framework: String,
    mode: String,
    source_label: String,
    startup_to_ready_ms: f64,
    first_frame_ms: f64,
    workload_load_ms: f64,
    parse_ms: f64,
    analytics_ms: f64,
    sessionize_ms: f64,
    total_core_ms: f64,
    total_messages: u64,
    total_sessions: usize,
    high_signal_sessions: usize,
    frame_count: usize,
    avg_frame_ms: f64,
    p95_frame_ms: f64,
    max_frame_ms: f64,
    effective_fps: f64,
    vm_rss_kb: u64,
    vm_rss_mb: f64,
    idle_rss_kb: u64,
    loaded_rss_kb: u64,
    post_bench_rss_kb: u64,
    notes: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct FrameStats {
    avg_frame_ms: f64,
    p95_frame_ms: f64,
    max_frame_ms: f64,
    effective_fps: f64,
}

struct YapbookState {
    workload: BenchmarkWorkload,
    panels: Vec<ComicPanelSpec>,
    active_tab: ActiveTab,
    high_signal_only: bool,
    filtered_session_indices: Vec<usize>,
    high_signal_count: usize,
    hovered_heatmap: Option<(usize, usize, u32)>,
    drag_state: Option<BubbleDragState>,
    panel_stage_sizes: Rc<RefCell<HashMap<u32, (f32, f32)>>>,
    startup_to_ready_ms: f64,
    workload_load_ms: f64,
    idle_rss_kb: u64,
    loaded_rss_kb: u64,
    live_rss_kb: u64,
}

impl YapbookState {
    /// Construct view state from a loaded workload and initial RSS snapshots.
    fn new(
        workload: BenchmarkWorkload,
        idle_rss_kb: u64,
        loaded_rss_kb: u64,
        startup_to_ready_ms: f64,
        workload_load_ms: f64,
    ) -> Self {
        let panels = workload.comic_panels.clone();
        let high_signal_count = workload
            .sessions
            .iter()
            .filter(|session| session.is_high_signal)
            .count();
        let filtered_session_indices: Vec<usize> = (0..workload.sessions.len()).collect();

        Self {
            workload,
            panels,
            active_tab: ActiveTab::Overview,
            high_signal_only: false,
            filtered_session_indices,
            high_signal_count,
            hovered_heatmap: None,
            drag_state: None,
            panel_stage_sizes: Rc::new(RefCell::new(HashMap::new())),
            startup_to_ready_ms,
            workload_load_ms,
            idle_rss_kb,
            loaded_rss_kb,
            live_rss_kb: loaded_rss_kb,
        }
    }

    fn set_tab(&mut self, tab: ActiveTab) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.drag_state = None;
        }
    }

    fn set_high_signal_only(&mut self, high_signal_only: bool) {
        if self.high_signal_only == high_signal_only && !self.filtered_session_indices.is_empty() {
            return;
        }
        self.high_signal_only = high_signal_only;
        self.filtered_session_indices = self
            .workload
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(idx, session)| {
                if !high_signal_only || session.is_high_signal {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect();
    }

    fn visible_session_count(&self) -> usize {
        self.filtered_session_indices.len()
    }

    fn session_at(&self, visible_ix: usize) -> Option<&SessionSummary> {
        let real_ix = *self.filtered_session_indices.get(visible_ix)?;
        self.workload.sessions.get(real_ix)
    }

    fn stage_size_for(&self, panel_id: u32) -> (f32, f32) {
        self.panel_stage_sizes
            .borrow()
            .get(&panel_id)
            .copied()
            .unwrap_or((DEFAULT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT))
    }

    fn begin_bubble_drag(
        &mut self,
        panel_id: u32,
        bubble_id: &str,
        pointer_x: f32,
        pointer_y: f32,
    ) -> bool {
        let Some(bubble) = self
            .panels
            .iter()
            .find(|panel| panel.panel_id == panel_id)
            .and_then(|panel| panel.bubbles.iter().find(|b| b.id == bubble_id))
        else {
            return false;
        };
        self.drag_state = Some(BubbleDragState {
            panel_id,
            bubble_id: bubble_id.to_string(),
            start_mouse_x: pointer_x,
            start_mouse_y: pointer_y,
            origin_x: bubble.x,
            origin_y: bubble.y,
        });
        true
    }

    fn move_bubble_drag(&mut self, pointer_x: f32, pointer_y: f32) -> bool {
        let Some(drag) = self.drag_state.clone() else {
            return false;
        };
        let next_x = drag.origin_x + (pointer_x - drag.start_mouse_x);
        let next_y = drag.origin_y + (pointer_y - drag.start_mouse_y);
        self.set_bubble_position(drag.panel_id, &drag.bubble_id, next_x, next_y)
    }

    fn set_bubble_position(
        &mut self,
        panel_id: u32,
        bubble_id: &str,
        target_x: f32,
        target_y: f32,
    ) -> bool {
        let (stage_w, stage_h) = self.stage_size_for(panel_id);
        let Some(panel) = self
            .panels
            .iter_mut()
            .find(|panel| panel.panel_id == panel_id)
        else {
            return false;
        };
        let Some(bubble) = panel.bubbles.iter_mut().find(|b| b.id == bubble_id) else {
            return false;
        };
        let (clamped_x, clamped_y) = clamp_bubble_coords(
            target_x,
            target_y,
            bubble.width,
            bubble.height,
            stage_w,
            stage_h,
        );
        bubble.x = clamped_x;
        bubble.y = clamped_y;
        true
    }

    fn end_bubble_drag(&mut self) -> bool {
        self.drag_state.take().is_some()
    }

    fn reset_bubble_layout(&mut self) {
        self.panels = self.workload.comic_panels.clone();
        self.drag_state = None;
    }

    /// Drive one deterministic benchmark workload step across overview, list scrolling, and canvas drag.
    fn apply_bench_frame(&mut self, frame_idx: usize, scroll_handle: &UniformListScrollHandle) {
        match frame_idx {
            0..=29 => {
                self.set_tab(ActiveTab::Overview);
                let day = frame_idx % 7;
                let hour = (frame_idx * 5) % 24;
                let count = self.workload.analytics.heatmap[day][hour];
                self.hovered_heatmap = Some((day, hour, count));
            }
            30..=74 => {
                self.set_tab(ActiveTab::Sessions);
                if frame_idx == 30 || frame_idx == 42 {
                    self.set_high_signal_only(false);
                } else if frame_idx == 35 {
                    self.set_high_signal_only(true);
                }
                let visible = self.visible_session_count();
                if visible > 0 {
                    let progress = (frame_idx - 30) as f64 / 44.0;
                    let target_ix = ((visible.saturating_sub(1)) as f64 * progress)
                        .round()
                        .clamp(0.0, visible.saturating_sub(1) as f64)
                        as usize;
                    scroll_handle.scroll_to_item_strict(target_ix, ScrollStrategy::Top);
                }
            }
            _ => {
                self.set_tab(ActiveTab::Comic);
                let phase = ((frame_idx - 75) as f32 / 45.0) * std::f32::consts::TAU;
                let target_x = 24.0 + 180.0 * (0.5 + 0.5 * phase.sin());
                let target_y = 26.0 + 130.0 * (0.5 + 0.5 * (phase * 1.5).cos());
                if let Some((panel_id, bubble_id)) = self
                    .panels
                    .first()
                    .and_then(|p| p.bubbles.first().map(|b| (p.panel_id, b.id.clone())))
                {
                    self.set_bubble_position(panel_id, &bubble_id, target_x, target_y);
                }
            }
        }
    }

    fn build_bench_result(
        &self,
        mode: &str,
        first_frame_ms: f64,
        frame_deltas_ms: &[f64],
        notes: String,
    ) -> BenchResult {
        let stats = compute_frame_stats(frame_deltas_ms);
        let post_bench_rss_kb = read_vm_rss_kb().unwrap_or(self.live_rss_kb);
        BenchResult {
            framework: "gpui-ce".to_string(),
            mode: mode.to_string(),
            source_label: self.workload.source_label.clone(),
            startup_to_ready_ms: self.startup_to_ready_ms,
            first_frame_ms,
            workload_load_ms: self.workload_load_ms,
            parse_ms: self.workload.parse_ms,
            analytics_ms: self.workload.analytics_ms,
            sessionize_ms: self.workload.sessionize_ms,
            total_core_ms: self.workload.total_core_ms,
            total_messages: self.workload.analytics.total_messages,
            total_sessions: self.workload.sessions.len(),
            high_signal_sessions: self.high_signal_count,
            frame_count: frame_deltas_ms.len(),
            avg_frame_ms: stats.avg_frame_ms,
            p95_frame_ms: stats.p95_frame_ms,
            max_frame_ms: stats.max_frame_ms,
            effective_fps: stats.effective_fps,
            vm_rss_kb: post_bench_rss_kb,
            vm_rss_mb: post_bench_rss_kb as f64 / 1024.0,
            idle_rss_kb: self.idle_rss_kb,
            loaded_rss_kb: self.loaded_rss_kb,
            post_bench_rss_kb,
            notes,
        }
    }
}

struct BenchRunner {
    process_start: Instant,
    auto_exit: bool,
    active: bool,
    step: usize,
    first_frame_ms: Option<f64>,
    last_tick: Option<Instant>,
    frame_deltas_ms: Vec<f64>,
}

struct YapbookApp {
    state: YapbookState,
    sessions_scroll: UniformListScrollHandle,
    process_start: Instant,
    bench_runner: Option<BenchRunner>,
    last_bench_summary: Option<String>,
}

impl YapbookApp {
    fn new(
        workload: BenchmarkWorkload,
        idle_rss_kb: u64,
        loaded_rss_kb: u64,
        startup_to_ready_ms: f64,
        workload_load_ms: f64,
        process_start: Instant,
    ) -> Self {
        Self {
            state: YapbookState::new(
                workload,
                idle_rss_kb,
                loaded_rss_kb,
                startup_to_ready_ms,
                workload_load_ms,
            ),
            sessions_scroll: UniformListScrollHandle::new(),
            process_start,
            bench_runner: None,
            last_bench_summary: None,
        }
    }

    fn start_benchmark(&mut self, auto_exit: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.bench_runner = Some(BenchRunner {
            process_start: self.process_start,
            auto_exit,
            active: true,
            step: 0,
            first_frame_ms: None,
            last_tick: None,
            frame_deltas_ms: Vec::with_capacity(BENCH_FRAME_COUNT),
        });
        self.schedule_next_bench_frame(window, cx);
    }

    fn schedule_next_bench_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, window, cx| {
            this.on_bench_frame(window, cx);
        });
    }

    fn on_bench_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let Some(runner) = self.bench_runner.as_mut() else {
            return;
        };
        if !runner.active {
            return;
        }

        if runner.first_frame_ms.is_none() {
            runner.first_frame_ms = Some(elapsed_ms(runner.process_start));
        }
        if let Some(prev) = runner.last_tick {
            runner
                .frame_deltas_ms
                .push(now.duration_since(prev).as_secs_f64() * 1000.0);
        }
        runner.last_tick = Some(now);

        if runner.frame_deltas_ms.len() >= BENCH_FRAME_COUNT {
            let first_frame_ms = runner
                .first_frame_ms
                .unwrap_or(self.state.startup_to_ready_ms);
            let deltas = runner.frame_deltas_ms.clone();
            let auto_exit = runner.auto_exit;
            runner.active = false;

            let notes = describe_window_notes(window, cx);
            let result = self
                .state
                .build_bench_result("windowed", first_frame_ms, &deltas, notes);
            self.last_bench_summary = Some(format!(
                "{:.1} FPS | avg {:.2} ms | p95 {:.2} ms | max {:.2} ms",
                result.effective_fps, result.avg_frame_ms, result.p95_frame_ms, result.max_frame_ms
            ));
            self.state.live_rss_kb = result.vm_rss_kb;
            emit_bench_result(&result);
            cx.notify();
            if auto_exit {
                cx.quit();
            }
            return;
        }

        let frame_idx = runner.step;
        runner.step += 1;
        self.state.apply_bench_frame(frame_idx, &self.sessions_scroll);
        cx.notify();
        self.schedule_next_bench_frame(window, cx);
    }

    fn render_top_bar(&self, cx: &mut Context<Self>) -> Div {
        let bench_running = self.bench_runner.as_ref().is_some_and(|b| b.active);
        let workload = &self.state.workload;
        let rss_mb = self.state.live_rss_kb as f64 / 1024.0;

        let brand_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(INK_PRIMARY))
                            .text_color(rgb(BG_SURFACE))
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .child("GPUI-CE 0.3"),
                    )
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(INK_PRIMARY))
                            .child("Yapbook Benchmark - GPUI-CE"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(action_button(
                        "refresh-rss",
                        "Refresh RSS",
                        false,
                        cx.listener(|this, _ev, _window, cx| {
                            if let Some(rss) = read_vm_rss_kb() {
                                this.state.live_rss_kb = rss;
                                cx.notify();
                            }
                        }),
                    ))
                    .child(action_button(
                        "run-bench",
                        if bench_running {
                            "Running 120-Frame Bench..."
                        } else {
                            "Run 120-Frame Bench"
                        },
                        true,
                        cx.listener(|this, _ev, window, cx| {
                            if !this.bench_runner.as_ref().is_some_and(|b| b.active) {
                                this.start_benchmark(false, window, cx);
                            }
                        }),
                    )),
            );

        let stats_strip = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(telemetry_pill("Source", &workload.source_label))
            .child(telemetry_pill(
                "Messages",
                &format_count(workload.analytics.total_messages),
            ))
            .child(telemetry_pill(
                "Sessions",
                &format_count(workload.sessions.len() as u64),
            ))
            .child(telemetry_pill(
                "High Signal",
                &format_count(self.state.high_signal_count as u64),
            ))
            .child(telemetry_pill(
                "parse_ms",
                &format!("{:.2} ms", workload.parse_ms),
            ))
            .child(telemetry_pill(
                "analytics_ms",
                &format!("{:.2} ms", workload.analytics_ms),
            ))
            .child(telemetry_pill(
                "sessionize_ms",
                &format!("{:.2} ms", workload.sessionize_ms),
            ))
            .child(telemetry_pill(
                "Startup",
                &format!("{:.2} ms", self.state.startup_to_ready_ms),
            ))
            .child(telemetry_pill("VmRSS", &format!("{rss_mb:.1} MB")));

        let tabs = [ActiveTab::Overview, ActiveTab::Sessions, ActiveTab::Comic];
        let nav_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .children(tabs.into_iter().enumerate().map(|(ix, tab)| {
                        let active = self.state.active_tab == tab;
                        tab_button(
                            ("nav-tab", ix),
                            tab.label(),
                            active,
                            cx.listener(move |this, _ev, _window, cx| {
                                this.state.set_tab(tab);
                                cx.notify();
                            }),
                        )
                        .debug_selector(move || match tab {
                            ActiveTab::Overview => "tab-overview".to_string(),
                            ActiveTab::Sessions => "tab-sessions".to_string(),
                            ActiveTab::Comic => "tab-comic".to_string(),
                        })
                    })),
            )
            .when_some(self.last_bench_summary.clone(), |row, summary| {
                row.child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(TEAL_SOFT))
                        .text_color(rgb(TEAL_TEXT))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(summary),
                )
            });

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .flex_shrink_0()
            .px_5()
            .py_3()
            .bg(rgb(BG_HEADER))
            .border_b_1()
            .border_color(rgb(BORDER_SUBTLE))
            .child(brand_row)
            .child(stats_strip)
            .child(nav_row)
    }

    fn render_overview_tab(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let analytics = &self.state.workload.analytics;
        let total_sessions = self.state.workload.sessions.len();
        let high_signal = self.state.high_signal_count;
        let high_signal_pct = if total_sessions > 0 {
            (high_signal as f64 / total_sessions as f64) * 100.0
        } else {
            0.0
        };

        let summary_cards = div()
            .grid()
            .grid_cols(4)
            .gap_3()
            .child(metric_card(
                "Total Messages",
                &format_count(analytics.total_messages),
                &format!(
                    "{} system | {} links | {} media | {} deleted",
                    format_count(analytics.total_system_messages),
                    format_count(analytics.link_count),
                    format_count(analytics.media_omitted_count),
                    format_count(analytics.deleted_count),
                ),
            ))
            .child(metric_card(
                "Active Days",
                &format_count(analytics.active_days as u64),
                &format!(
                    "{} unique members across {} daily buckets",
                    analytics.unique_members,
                    analytics.daily_counts.len()
                ),
            ))
            .child(metric_card(
                "Sessions",
                &format_count(total_sessions as u64),
                &format!(
                    "30m gap segmentation | Core {:.2} ms",
                    self.state.workload.total_core_ms
                ),
            ))
            .child(metric_card(
                "High-Signal Sessions",
                &format_count(high_signal as u64),
                &format!(
                    "{high_signal_pct:.1}% pass gate | Peak {} msgs/hr",
                    analytics.max_heatmap_cell
                ),
            ));

        let top_members: Vec<_> = analytics.messages_per_member.iter().take(10).collect();
        let max_member_count = top_members.first().map_or(1, |m| m.count).max(1);

        let members_panel = div()
            .w(px(360.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2p5()
            .p_4()
            .rounded_lg()
            .bg(rgb(BG_SURFACE))
            .border_1()
            .border_color(rgb(BORDER_SUBTLE))
            .child(panel_header(
                "Top 10 Members",
                &format!("Showing {} of {}", top_members.len(), analytics.unique_members),
            ))
            .children(top_members.into_iter().map(|member| {
                let ratio = (member.count as f32 / max_member_count as f32).clamp(0.02, 1.0);
                let share = if analytics.total_messages > 0 {
                    (member.count as f64 / analytics.total_messages as f64) * 100.0
                } else {
                    0.0
                };
                let display_name = sanitize_display_text(&member.name, 26, "Member");
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .text_xs()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(display_name),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_color(rgb(INK_MUTED))
                                    .child(format!("{} ({share:.1}%)", format_count(member.count))),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(8.))
                            .rounded_full()
                            .bg(rgb(BG_MUTED))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio))
                                    .rounded_full()
                                    .bg(rgb(ACCENT_TERRACOTTA)),
                            ),
                    )
            }));

        let heatmap_meta = match self.state.hovered_heatmap {
            Some((day, hour, count)) => format!(
                "{} {:02}:00 UTC - {} msgs",
                DAY_LABELS[day],
                hour,
                format_count(count as u64)
            ),
            None => format!(
                "Peak cell: {} msgs/hr",
                format_count(analytics.max_heatmap_cell as u64)
            ),
        };

        let hour_headers = div()
            .grid()
            .grid_cols(24)
            .gap(px(3.))
            .children((0..24).map(|hour| {
                div()
                    .text_center()
                    .text_xs()
                    .text_color(rgb(INK_MUTED))
                    .child(format!("{hour:02}"))
            }));

        let day_column = div()
            .w(px(36.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(3.))
            .children(DAY_LABELS.iter().map(|label| {
                div()
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_MUTED))
                    .child(*label)
            }));

        let mut heatmap_cells = Vec::with_capacity(7 * 24);
        for (day_ix, row) in analytics.heatmap.iter().enumerate() {
            for (hour_ix, &count) in row.iter().enumerate() {
                let cell_color = heatmap_cell_color(count, analytics.max_heatmap_cell);
                let cell = div()
                    .id(("hm", day_ix * 24 + hour_ix))
                    .h(px(26.))
                    .rounded_xs()
                    .border_1()
                    .border_color(rgba(0x1f1c1814))
                    .bg(cell_color)
                    .hover(|style| style.border_color(rgb(INK_PRIMARY)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            this.state.hovered_heatmap = Some((day_ix, hour_ix, count));
                        } else if this.state.hovered_heatmap == Some((day_ix, hour_ix, count)) {
                            this.state.hovered_heatmap = None;
                        }
                        cx.notify();
                    }));
                heatmap_cells.push(cell);
            }
        }

        let heatmap_grid = div()
            .grid()
            .grid_cols(24)
            .gap(px(3.))
            .children(heatmap_cells);

        let heatmap_panel = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(rgb(BG_SURFACE))
            .border_1()
            .border_color(rgb(BORDER_SUBTLE))
            .child(panel_header("Activity Heatmap (UTC Day x Hour)", &heatmap_meta))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(div().h(px(16.)))
                            .child(day_column),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(hour_headers)
                            .child(heatmap_grid),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .text_xs()
                    .text_color(rgb(INK_MUTED))
                    .child("0 msgs")
                    .children([0.0_f32, 0.25, 0.5, 0.75, 1.0].into_iter().map(|step| {
                        let sample = (analytics.max_heatmap_cell as f32 * step).round() as u32;
                        div()
                            .w(px(18.))
                            .h(px(10.))
                            .rounded_xs()
                            .border_1()
                            .border_color(rgb(BORDER_SUBTLE))
                            .bg(heatmap_cell_color(sample, analytics.max_heatmap_cell.max(1)))
                    }))
                    .child(format!(
                        "{} msgs/hr",
                        format_count(analytics.max_heatmap_cell as u64)
                    )),
            );

        div()
            .id("overview-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(summary_cards)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap_4()
                            .child(members_panel)
                            .child(heatmap_panel),
                    ),
            )
    }

    fn render_sessions_tab(&self, cx: &mut Context<Self>) -> Div {
        let total_count = self.state.workload.sessions.len();
        let visible_count = self.state.visible_session_count();
        let high_signal_only = self.state.high_signal_only;

        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(tab_button(
                        "filter-all",
                        "All",
                        !high_signal_only,
                        cx.listener(|this, _ev, _window, cx| {
                            this.state.set_high_signal_only(false);
                            this.sessions_scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                            cx.notify();
                        }),
                    ))
                    .child(tab_button(
                        "filter-high-signal",
                        "High Signal Only",
                        high_signal_only,
                        cx.listener(|this, _ev, _window, cx| {
                            this.state.set_high_signal_only(true);
                            this.sessions_scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                            cx.notify();
                        }),
                    )
                    .debug_selector(|| "filter-high-signal".to_string())),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_MUTED))
                    .child(format!(
                        "Showing {} of {} sessions",
                        format_count(visible_count as u64),
                        format_count(total_count as u64)
                    )),
            );

        let list_element = uniform_list(
            "sessions-uniform-list",
            visible_count,
            cx.processor(|this, range: Range<usize>, _window, _cx| {
                range
                    .filter_map(|visible_ix| {
                        let session = this.state.session_at(visible_ix)?;
                        Some(render_session_row(visible_ix, session))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.sessions_scroll)
        .size_full();

        div()
            .flex_1()
            .min_h_0()
            .p_5()
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_lg()
                    .bg(rgb(BG_SURFACE))
                    .border_1()
                    .border_color(rgb(BORDER_SUBTLE))
                    .child(toolbar)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .rounded_lg()
                            .border_1()
                            .border_color(rgb(BORDER_SUBTLE))
                            .bg(rgb(BG_LIST))
                            .p_2()
                            .overflow_hidden()
                            .child(list_element),
                    ),
            )
    }

    fn render_comic_tab(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .child("4-Panel Storyboard Canvas"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(INK_MUTED))
                            .child("Drag any speech bubble within its panel frame to adjust layout."),
                    ),
            )
            .child(action_button(
                "reset-bubbles",
                "Reset Bubble Layout",
                false,
                cx.listener(|this, _ev, _window, cx| {
                    this.state.reset_bubble_layout();
                    cx.notify();
                }),
            ));

        let panels_grid = div()
            .grid()
            .grid_cols(2)
            .gap_4()
            .children(self.state.panels.iter().map(|panel| {
                self.render_comic_panel(panel, cx)
            }));

        div()
            .id("comic-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(toolbar)
                    .child(panels_grid),
            )
    }

    fn render_comic_panel(&self, panel: &ComicPanelSpec, cx: &mut Context<Self>) -> Div {
        let panel_id = panel.panel_id;
        let stage_sizes = self.state.panel_stage_sizes.clone();

        let backdrop = canvas(
            move |bounds, _window, _cx| {
                stage_sizes.borrow_mut().insert(
                    panel_id,
                    (f32::from(bounds.size.width), f32::from(bounds.size.height)),
                );
            },
            move |bounds, _, window, _| {
                let step = 22.0_f32;
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                let mut y = 12.0_f32;
                while y < h {
                    let mut x = 12.0_f32;
                    while x < w {
                        window.paint_quad(
                            PaintQuad::new(Bounds::new(
                                point(px(ox + x), px(oy + y)),
                                size(px(2.), px(2.)),
                            ))
                            .background(rgba(0x1f1c1818))
                            .corner_radii(px(1.)),
                        );
                        x += step;
                    }
                    y += step;
                }
            },
        )
        .size_full();

        let bubbles = panel.bubbles.iter().enumerate().map(|(b_idx, bubble)| {
            self.render_speech_bubble(panel_id, b_idx, bubble, cx)
        });

        div()
            .flex()
            .flex_col()
            .rounded_lg()
            .border_2()
            .border_color(rgb(INK_PRIMARY))
            .bg(rgb(BG_SURFACE))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .bg(rgb(BG_HEADER))
                    .border_b_1()
                    .border_color(rgb(INK_PRIMARY))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Panel {}: {}", panel.panel_id, panel.title)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(INK_MUTED))
                            .child(format!("{} bubbles", panel.bubbles.len())),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(DEFAULT_STAGE_HEIGHT))
                    .bg(rgb(panel.bg_hex))
                    .overflow_hidden()
                    .child(backdrop)
                    .children(bubbles),
            )
            .child(
                div()
                    .px_3()
                    .py_2()
                    .bg(rgb(BG_HEADER))
                    .border_t_1()
                    .border_color(rgb(BORDER_SUBTLE))
                    .text_xs()
                    .text_color(rgb(INK_MUTED))
                    .child(panel.scene_note.clone()),
            )
    }

    fn render_speech_bubble(
        &self,
        panel_id: u32,
        bubble_index: usize,
        bubble: &SpeechBubbleSpec,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_dragging = self.state.drag_state.as_ref().is_some_and(|drag| {
            drag.panel_id == panel_id && drag.bubble_id == bubble.id
        });
        let bubble_id = bubble.id.clone();

        let base_bg = match bubble.style.as_str() {
            "shout" => rgb(0xfff6df),
            "caption" => rgb(0xfdf2cf),
            _ => rgb(0xffffff),
        };

        let mut card = div()
            .id(("bubble", panel_id as usize * 16 + bubble_index))
            .absolute()
            .left(px(bubble.x))
            .top(px(bubble.y))
            .w(px(bubble.width))
            .h(px(bubble.height))
            .p_2()
            .bg(base_bg)
            .border_2()
            .border_color(if is_dragging {
                rgb(ACCENT_TERRACOTTA)
            } else {
                rgb(INK_PRIMARY)
            })
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap_0p5()
            .shadow_sm();

        card = match bubble.style.as_str() {
            "thought" => card.border_dashed().rounded_2xl(),
            "caption" => card.rounded_sm(),
            _ => card.rounded_xl(),
        };

        if is_dragging {
            card = card.cursor_grabbing().shadow_md();
        } else {
            card = card.cursor_grab();
        }

        let debug_id = format!("bubble-{}", bubble.id);
        card.debug_selector(move || debug_id)
            .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                let px_x = f32::from(event.position.x);
                let px_y = f32::from(event.position.y);
                if this
                    .state
                    .begin_bubble_drag(panel_id, &bubble_id, px_x, px_y)
                {
                    cx.stop_propagation();
                    cx.notify();
                }
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ACCENT_STRONG))
                        .truncate()
                        .child(bubble.speaker.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(INK_MUTED))
                        .child(bubble.style.clone()),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(INK_PRIMARY))
                .line_clamp(2)
                .child(bubble.text.clone()),
        )
    }
}

impl Render for YapbookApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.state.active_tab {
            ActiveTab::Overview => self.render_overview_tab(cx).into_any_element(),
            ActiveTab::Sessions => self.render_sessions_tab(cx).into_any_element(),
            ActiveTab::Comic => self.render_comic_tab(cx).into_any_element(),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG_PAPER))
            .text_color(rgb(INK_PRIMARY))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                if this.state.drag_state.is_some() {
                    if event.dragging() {
                        if this
                            .state
                            .move_bubble_drag(f32::from(event.position.x), f32::from(event.position.y))
                        {
                            cx.notify();
                        }
                    } else if this.state.end_bubble_drag() {
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                    if this.state.end_bubble_drag() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                    if this.state.end_bubble_drag() {
                        cx.notify();
                    }
                }),
            )
            .child(self.render_top_bar(cx))
            .child(body)
    }
}

fn action_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, border, text, hover_bg) = if primary {
        (ACCENT_TERRACOTTA, ACCENT_TERRACOTTA, BG_SURFACE, ACCENT_STRONG)
    } else {
        (BG_SURFACE, BORDER_SUBTLE, INK_PRIMARY, BG_MUTED)
    };
    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_md()
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(bg))
        .text_color(rgb(text))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .child(label)
        .on_click(on_click)
}

fn tab_button(
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, border, text, hover_bg) = if active {
        (INK_PRIMARY, INK_PRIMARY, BG_SURFACE, INK_PRIMARY)
    } else {
        (BG_SURFACE, BORDER_SUBTLE, INK_PRIMARY, BG_MUTED)
    };
    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_md()
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(bg))
        .text_color(rgb(text))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .child(label)
        .on_click(on_click)
}

fn telemetry_pill(label: &str, value: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2p5()
        .py_1()
        .rounded_md()
        .bg(rgb(BG_SURFACE))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .text_xs()
        .child(
            div()
                .text_color(rgb(INK_MUTED))
                .child(SharedString::from(label.to_string())),
        )
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(INK_PRIMARY))
                .child(SharedString::from(value.to_string())),
        )
}

fn metric_card(label: &str, value: &str, sub: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_3p5()
        .rounded_lg()
        .bg(rgb(BG_SURFACE))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(INK_MUTED))
                .child(SharedString::from(label.to_string())),
        )
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(INK_PRIMARY))
                .child(SharedString::from(value.to_string())),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(INK_MUTED))
                .child(SharedString::from(sub.to_string())),
        )
}

fn panel_header(title: &str, meta: &str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(INK_PRIMARY))
                .child(SharedString::from(title.to_string())),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(INK_MUTED))
                .child(SharedString::from(meta.to_string())),
        )
}

fn render_session_row(visible_ix: usize, session: &SessionSummary) -> Stateful<Div> {
    let signal_badge = if session.is_high_signal {
        div()
            .px_2()
            .py_0p5()
            .rounded_sm()
            .bg(rgb(ACCENT_SOFT))
            .text_color(rgb(ACCENT_STRONG))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .child("High Signal")
    } else {
        div()
            .px_2()
            .py_0p5()
            .rounded_sm()
            .bg(rgb(BG_MUTED))
            .text_color(rgb(INK_MUTED))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .child("Standard")
    };

    let preview = sanitize_display_text(&session.preview, 110, "(empty message)");
    let participant_chips = session.participants.iter().take(4).map(|name| {
        div()
            .px_2()
            .py_0p5()
            .rounded_full()
            .bg(rgb(BG_MUTED))
            .text_xs()
            .text_color(rgb(INK_PRIMARY))
            .child(sanitize_display_text(name, 20, "Member"))
    });
    let extra_participants = session.participants.len().saturating_sub(4);

    div()
        .id(("session-row", visible_ix))
        .w_full()
        .h(px(SESSION_ROW_HEIGHT))
        .pb_2()
        .child(
            div()
                .size_full()
                .flex()
                .flex_col()
                .justify_between()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(rgb(BG_SURFACE))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .child(format!("Session #{}", session.id)),
                                )
                                .child(signal_badge)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(INK_MUTED))
                                        .child(format_utc_timestamp(session.start_time)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .text_xs()
                                .text_color(rgb(INK_MUTED))
                                .child(format!("{} msgs", session.message_count))
                                .child(format!("{:.1} min", session.duration_mins))
                                .child(format!("{} participants", session.participants.len()))
                                .child(format!("Score {:.1}", session.richness_score)),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_xs()
                        .text_color(rgb(INK_PRIMARY))
                        .child(preview),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .overflow_hidden()
                        .children(participant_chips)
                        .when(extra_participants > 0, |row| {
                            row.child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(rgb(BG_MUTED))
                                    .text_xs()
                                    .text_color(rgb(INK_MUTED))
                                    .child(format!("+{extra_participants} more")),
                            )
                        }),
                ),
        )
}

/// Clamp bubble origin `(x, y)` within its panel stage dimensions.
fn clamp_bubble_coords(
    x: f32,
    y: f32,
    bubble_w: f32,
    bubble_h: f32,
    stage_w: f32,
    stage_h: f32,
) -> (f32, f32) {
    let max_x = (stage_w - bubble_w - BUBBLE_STAGE_PADDING).max(BUBBLE_STAGE_PADDING);
    let max_y = (stage_h - bubble_h - BUBBLE_STAGE_PADDING).max(BUBBLE_STAGE_PADDING);
    (
        x.clamp(BUBBLE_STAGE_PADDING, max_x),
        y.clamp(BUBBLE_STAGE_PADDING, max_y),
    )
}

fn heatmap_cell_color(value: u32, max_cell: u32) -> Rgba {
    if value == 0 || max_cell == 0 {
        return rgb(0xf1ece2);
    }
    let ratio = (value as f32 / max_cell as f32).clamp(0.0, 1.0);
    let alpha_u8 = ((0.18 + ratio * 0.82) * 255.0).round().clamp(0.0, 255.0) as u32;
    rgba((ACCENT_TERRACOTTA << 8) | alpha_u8)
}

fn is_pictograph(c: char) -> bool {
    matches!(
        c,
        '\u{1F000}'..='\u{1FAFF}'
            | '\u{2300}'..='\u{23FF}'
            | '\u{2600}'..='\u{27BF}'
            | '\u{2B00}'..='\u{2BFF}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{200D}'
            | '\u{20E3}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

fn sanitize_display_text(input: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = input
        .chars()
        .filter(|&c| !is_pictograph(c))
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return fallback.to_string();
    }
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let cut = max_chars.saturating_sub(3);
    let end_byte = collapsed
        .char_indices()
        .nth(cut)
        .map_or(collapsed.len(), |(idx, _)| idx);
    let mut out = collapsed[..end_byte].trim_end().to_string();
    out.push_str("...");
    out
}

fn format_count(value: u64) -> String {
    let raw = value.to_string();
    let mut out = String::with_capacity(raw.len() + raw.len() / 3);
    for (idx, ch) in raw.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn format_utc_timestamp(epoch_secs: i64) -> String {
    if epoch_secs <= 0 {
        return "Unknown".to_string();
    }
    let days = epoch_secs.div_euclid(86_400);
    let secs_of_day = epoch_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;

    // Howard Hinnant's civil-from-days conversion (proleptic Gregorian, UTC).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

fn parse_vm_rss_kb(status_contents: &str) -> Option<u64> {
    for line in status_contents.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let value = rest.split_whitespace().next()?;
            return value.parse::<u64>().ok();
        }
    }
    None
}

fn read_vm_rss_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_vm_rss_kb(&status)
}

fn compute_frame_stats(frame_deltas_ms: &[f64]) -> FrameStats {
    if frame_deltas_ms.is_empty() {
        return FrameStats {
            avg_frame_ms: 0.0,
            p95_frame_ms: 0.0,
            max_frame_ms: 0.0,
            effective_fps: 0.0,
        };
    }
    let total: f64 = frame_deltas_ms.iter().sum();
    let avg_frame_ms = total / frame_deltas_ms.len() as f64;
    let mut sorted = frame_deltas_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let p95_idx = ((sorted.len() - 1) as f64 * 0.95).floor() as usize;
    let p95_frame_ms = sorted[p95_idx.min(sorted.len() - 1)];
    let max_frame_ms = sorted[sorted.len() - 1];
    let effective_fps = if avg_frame_ms > 0.0 {
        1000.0 / avg_frame_ms
    } else {
        0.0
    };
    FrameStats {
        avg_frame_ms,
        p95_frame_ms,
        max_frame_ms,
        effective_fps,
    }
}

fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn env_flag_enabled(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

fn parse_run_mode_from<I, S>(args: I, auto_exit_env: bool) -> RunMode
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut saw_bench = false;
    for arg in args {
        match arg.as_ref() {
            "--headless-bench" => return RunMode::HeadlessBench,
            "--bench" => saw_bench = true,
            _ => {}
        }
    }
    if saw_bench || auto_exit_env {
        RunMode::WindowedBench
    } else {
        RunMode::Interactive
    }
}

fn describe_window_notes(window: &Window, cx: &App) -> String {
    let compositor = cx.compositor_name();
    match window.gpu_specs() {
        Some(specs) => format!(
            "compositor={compositor}; gpu={}; driver={} ({}); software={}",
            specs.device_name, specs.driver_name, specs.driver_info, specs.is_software_emulated
        ),
        None => format!("compositor={compositor}; gpu_specs=unavailable"),
    }
}

fn emit_bench_result(result: &BenchResult) {
    let json = serde_json::to_string(result).expect("failed to serialize GPUI bench result");
    println!("YAPBOOK_BENCH_RESULT:{json}");
    let _ = std::io::stdout().flush();
}

fn run_windowed(process_start: Instant, idle_rss_kb: u64, auto_bench: bool) {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            let t_load = Instant::now();
            let workload = yapbook_core::load_benchmark_workload(None)
                .expect("failed to load yapbook benchmark workload");
            let workload_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
            let loaded_rss_kb = read_vm_rss_kb().unwrap_or(idle_rss_kb);
            let bounds = Bounds::centered(None, size(px(1320.), px(880.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Yapbook Benchmark - GPUI-CE".into()),
                    ..Default::default()
                }),
                inactive_frame_interval: None,
                ..Default::default()
            };

            let handle = cx
                .open_window(options, |_window, cx| {
                    cx.new(|_cx| {
                        YapbookApp::new(
                            workload,
                            idle_rss_kb,
                            loaded_rss_kb,
                            0.0,
                            workload_load_ms,
                            process_start,
                        )
                    })
                })
                .expect("failed to open GPUI window");

            let startup_to_ready_ms = elapsed_ms(process_start);
            let _ = handle.update(cx, |app, _window, cx| {
                app.state.startup_to_ready_ms = startup_to_ready_ms;
                cx.notify();
            });
            cx.activate(true);

            if auto_bench {
                if cx.compositor_name() == "headless" {
                    let result = handle
                        .read_with(cx, |app, _| {
                            app.state.build_bench_result(
                                "windowed-fallback-headless",
                                startup_to_ready_ms,
                                &[],
                                "No Wayland or X11 display server available; GPUI fell back to headless mode where compositor frame callbacks do not fire.".to_string(),
                            )
                        })
                        .expect("failed to read state");
                    emit_bench_result(&result);
                    cx.spawn(async move |cx| {
                        let _ = cx.update(|cx| cx.quit());
                    })
                    .detach();
                    return;
                }

                let _ = handle.update(cx, |app, window, cx| {
                    app.start_benchmark(true, window, cx);
                });
            }
        });
}

fn run_headless_bench(process_start: Instant, idle_rss_kb: u64) {
    gpui_platform::headless()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            let t_load = Instant::now();
            let workload = yapbook_core::load_benchmark_workload(None)
                .expect("failed to load yapbook benchmark workload");
            let workload_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
            let loaded_rss_kb = read_vm_rss_kb().unwrap_or(idle_rss_kb);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(0.), px(0.)),
                    size(px(1320.), px(880.)),
                ))),
                focus: false,
                show: false,
                ..Default::default()
            };

            let handle = cx
                .open_window(options, |_window, cx| {
                    cx.new(|_cx| {
                        YapbookApp::new(
                            workload,
                            idle_rss_kb,
                            loaded_rss_kb,
                            0.0,
                            workload_load_ms,
                            process_start,
                        )
                    })
                })
                .expect("failed to open headless GPUI window");

            let startup_to_ready_ms = elapsed_ms(process_start);
            let _ = handle.update(cx, |app, _window, _cx| {
                app.state.startup_to_ready_ms = startup_to_ready_ms;
            });

            let mut frame_deltas_ms = Vec::with_capacity(BENCH_FRAME_COUNT);
            let mut first_frame_ms = None;

            for frame_idx in 0..BENCH_FRAME_COUNT {
                let frame_start = Instant::now();
                let _ = handle.update(cx, |app, _window, cx| {
                    app.state.apply_bench_frame(frame_idx, &app.sessions_scroll);
                    cx.notify();
                });
                let _ = cx.update_window(handle.into(), |_, window, cx| {
                    let clear = window.draw(cx);
                    clear.clear(cx);
                });
                let delta_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
                if first_frame_ms.is_none() {
                    first_frame_ms = Some(elapsed_ms(process_start));
                }
                frame_deltas_ms.push(delta_ms);
            }

            let notes = "gpui_platform::headless() runs HeadlessWindow and HeadlessAtlas without compositor or GPU frame output (on_request_frame drops callbacks unless test-support/bench-support WgpuHeadlessRenderer is used); timings measure CPU layout, Parley text shaping, and scene construction via window.draw(cx).".to_string();
            let result = handle
                .read_with(cx, |app, _| {
                    app.state.build_bench_result(
                        "headless",
                        first_frame_ms.unwrap_or(startup_to_ready_ms),
                        &frame_deltas_ms,
                        notes,
                    )
                })
                .expect("failed to build headless benchmark result");

            emit_bench_result(&result);
            cx.spawn(async move |cx| {
                let _ = cx.update(|cx| cx.quit());
            })
            .detach();
        });
}

fn main() {
    let process_start = Instant::now();
    let idle_rss_kb = read_vm_rss_kb().unwrap_or(0);
    let mode = parse_run_mode_from(
        std::env::args().skip(1),
        env_flag_enabled("YAPBOOK_BENCH_AUTO_EXIT"),
    );

    match mode {
        RunMode::Interactive => run_windowed(process_start, idle_rss_kb, false),
        RunMode::WindowedBench => run_windowed(process_start, idle_rss_kb, true),
        RunMode::HeadlessBench => run_headless_bench(process_start, idle_rss_kb),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_test_state() -> YapbookState {
        let workload = yapbook_core::load_benchmark_workload(None)
            .expect("load yapbook benchmark workload");
        let load_ms = workload.total_core_ms;
        YapbookState::new(workload, 10_000, 20_000, 12.5, load_ms)
    }

    #[test]
    fn test_workload_loading_and_heatmap_shape() {
        let state = load_test_state();
        assert!(state.workload.analytics.total_messages > 100_000);
        assert!(state.workload.sessions.len() > 1_000);
        assert!(state.high_signal_count > 0);
        assert!(state.high_signal_count < state.workload.sessions.len());
        assert_eq!(state.panels.len(), 4);
        assert_eq!(state.workload.analytics.heatmap.len(), 7);
        assert_eq!(state.workload.analytics.heatmap[0].len(), 24);
        let result = state.build_bench_result("headless", 14.0, &[8.0, 9.0], "test".to_string());
        assert!((result.workload_load_ms - state.workload_load_ms).abs() < 1e-6);
        let json = serde_json::to_string(&result).expect("serialize bench result");
        assert!(json.contains("\"workloadLoadMs\""));
    }

    #[test]
    fn test_tab_and_session_filter_transitions() {
        let mut state = load_test_state();
        let total = state.visible_session_count();
        assert_eq!(total, state.workload.sessions.len());

        state.set_tab(ActiveTab::Sessions);
        assert_eq!(state.active_tab, ActiveTab::Sessions);

        state.set_high_signal_only(true);
        assert!(state.high_signal_only);
        assert_eq!(state.visible_session_count(), state.high_signal_count);
        for ix in 0..state.visible_session_count() {
            let sess = state.session_at(ix).expect("valid filtered index");
            assert!(sess.is_high_signal);
        }

        state.set_high_signal_only(false);
        assert!(!state.high_signal_only);
        assert_eq!(state.visible_session_count(), total);

        state.set_tab(ActiveTab::Comic);
        assert_eq!(state.active_tab, ActiveTab::Comic);

        let scroll = UniformListScrollHandle::new();
        state.apply_bench_frame(5, &scroll);
        assert_eq!(state.active_tab, ActiveTab::Overview);
        assert_eq!(
            state.hovered_heatmap.map(|(d, h, _)| (d, h)),
            Some((5 % 7, (5 * 5) % 24))
        );

        state.apply_bench_frame(30, &scroll);
        assert_eq!(state.active_tab, ActiveTab::Sessions);
        assert!(!state.high_signal_only);

        state.apply_bench_frame(35, &scroll);
        assert!(state.high_signal_only);

        state.apply_bench_frame(42, &scroll);
        assert!(!state.high_signal_only);
    }

    #[test]
    fn test_bubble_drag_and_clamping() {
        let mut state = load_test_state();
        let panel = state.panels[0].clone();
        let bubble = panel.bubbles[0].clone();
        state
            .panel_stage_sizes
            .borrow_mut()
            .insert(panel.panel_id, (500.0, 260.0));

        assert!(state.begin_bubble_drag(panel.panel_id, &bubble.id, 100.0, 100.0));
        assert!(state.move_bubble_drag(10_000.0, 10_000.0));

        let moved = state.panels[0]
            .bubbles
            .iter()
            .find(|b| b.id == bubble.id)
            .expect("bubble exists");
        let expected_max_x = 500.0 - bubble.width - BUBBLE_STAGE_PADDING;
        let expected_max_y = 260.0 - bubble.height - BUBBLE_STAGE_PADDING;
        assert!((moved.x - expected_max_x).abs() < 1e-4);
        assert!((moved.y - expected_max_y).abs() < 1e-4);

        assert!(state.move_bubble_drag(-5_000.0, -5_000.0));
        let clamped_min = state.panels[0]
            .bubbles
            .iter()
            .find(|b| b.id == bubble.id)
            .expect("bubble exists");
        assert!((clamped_min.x - BUBBLE_STAGE_PADDING).abs() < 1e-4);
        assert!((clamped_min.y - BUBBLE_STAGE_PADDING).abs() < 1e-4);

        assert!(state.end_bubble_drag());
        assert!(state.drag_state.is_none());

        state.reset_bubble_layout();
        let reset = state.panels[0]
            .bubbles
            .iter()
            .find(|b| b.id == bubble.id)
            .expect("bubble exists");
        assert!((reset.x - bubble.x).abs() < 1e-4);
        assert!((reset.y - bubble.y).abs() < 1e-4);
    }

    #[test]
    fn test_vm_rss_parsing_and_frame_stats() {
        let sample = "Name:\tgpui\nVmRSS:\t  84216 kB\nThreads:\t4\n";
        assert_eq!(parse_vm_rss_kb(sample), Some(84_216));
        assert!(read_vm_rss_kb().is_some_and(|kb| kb > 0));

        let deltas = vec![10.0, 12.0, 14.0, 16.0, 20.0];
        let stats = compute_frame_stats(&deltas);
        assert!((stats.avg_frame_ms - 14.4).abs() < 1e-6);
        assert!((stats.max_frame_ms - 20.0).abs() < 1e-6);
        assert!(stats.p95_frame_ms >= 16.0 && stats.p95_frame_ms <= 20.0);
        assert!((stats.effective_fps - (1000.0 / 14.4)).abs() < 1e-6);
    }

    #[test]
    fn test_run_mode_and_timestamp_formatting() {
        assert_eq!(
            parse_run_mode_from(["--bench"], false),
            RunMode::WindowedBench
        );
        assert_eq!(
            parse_run_mode_from(["--headless-bench"], true),
            RunMode::HeadlessBench
        );
        assert_eq!(
            parse_run_mode_from::<[&str; 0], &str>([], true),
            RunMode::WindowedBench
        );
        assert_eq!(
            parse_run_mode_from::<[&str; 0], &str>([], false),
            RunMode::Interactive
        );
        assert_eq!(format_utc_timestamp(1_728_291_600), "2024-10-07 09:00 UTC");
        assert_eq!(format_count(1_234_567), "1,234,567");
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn test_gpui_view_tabs_uniform_list_and_bubble_drag() {
        let workload = yapbook_core::load_benchmark_workload(None)
            .expect("load yapbook benchmark workload");
        let mut app = gpui::TestApp::new();
        let mut window = app.open_window(|_window, _cx| {
            let load_ms = workload.total_core_ms;
            YapbookApp::new(workload, 10_000, 20_000, 15.0, load_ms, Instant::now())
        });
        window.draw();

        // Switch to Sessions tab and scroll uniform_list.
        window.update(|app, _window, cx| {
            app.state.set_tab(ActiveTab::Sessions);
            app.sessions_scroll
                .scroll_to_item_strict(500, ScrollStrategy::Top);
            cx.notify();
        });
        window.draw();
        window.read(|app, _| {
            assert_eq!(app.state.active_tab, ActiveTab::Sessions);
            assert!(app.sessions_scroll.is_scrollable());
        });

        // Switch to Comic tab and simulate pointer drag on the first bubble.
        window.update(|app, _window, cx| {
            app.state.set_tab(ActiveTab::Comic);
            cx.notify();
        });
        window.draw();

        let (initial_x, initial_y, stage_size) = window.read(|app, _| {
            let panel = &app.state.panels[0];
            let bubble = &panel.bubbles[0];
            let stage_size = app.state.stage_size_for(panel.panel_id);
            (bubble.x, bubble.y, stage_size)
        });
        assert!(stage_size.0 > 100.0 && stage_size.1 > 100.0);

        window.update(|app, _window, cx| {
            let panel_id = app.state.panels[0].panel_id;
            let bubble_id = app.state.panels[0].bubbles[0].id.clone();
            assert!(app.state.begin_bubble_drag(panel_id, &bubble_id, 50.0, 50.0));
            assert!(app.state.move_bubble_drag(110.0, 90.0));
            assert!(app.state.end_bubble_drag());
            cx.notify();
        });
        window.draw();

        window.read(|app, _| {
            let moved = &app.state.panels[0].bubbles[0];
            assert!(moved.x > initial_x);
            assert!(moved.y > initial_y);
        });
    }

    #[cfg(feature = "test-support")]
    #[gpui::test]
    fn test_gpui_pointer_click_and_drag_dispatch(cx: &mut gpui::TestAppContext) {
        let workload = yapbook_core::load_benchmark_workload(None)
            .expect("load yapbook benchmark workload");
        let (view, cx) = cx.add_window_view(|_window, _cx| {
            let load_ms = workload.total_core_ms;
            YapbookApp::new(workload, 10_000, 20_000, 15.0, load_ms, Instant::now())
        });
        cx.run_until_parked();

        // Click Sessions tab via simulated mouse click.
        let sessions_tab = cx
            .debug_bounds("tab-sessions")
            .expect("tab-sessions debug bounds");
        cx.simulate_click(sessions_tab.center(), gpui::Modifiers::default());
        cx.update(|window, app| window.draw(app).clear(app));
        view.read_with(cx, |app, _| {
            assert_eq!(app.state.active_tab, ActiveTab::Sessions);
        });

        // Click High Signal Only toggle button.
        let filter_btn = cx
            .debug_bounds("filter-high-signal")
            .expect("filter-high-signal debug bounds");
        cx.simulate_click(filter_btn.center(), gpui::Modifiers::default());
        cx.update(|window, app| window.draw(app).clear(app));
        view.read_with(cx, |app, _| {
            assert!(app.state.high_signal_only);
            assert_eq!(
                app.state.visible_session_count(),
                app.state.high_signal_count
            );
        });

        // Click Comic Canvas tab and drag bubble p1-b1 with real mouse down/move/up events.
        let comic_tab = cx
            .debug_bounds("tab-comic")
            .expect("tab-comic debug bounds");
        cx.simulate_click(comic_tab.center(), gpui::Modifiers::default());
        cx.update(|window, app| window.draw(app).clear(app));

        let initial_pos = view.read_with(cx, |app, _| {
            let b = &app.state.panels[0].bubbles[0];
            (b.x, b.y)
        });
        let bubble_bounds = cx
            .debug_bounds("bubble-p1-b1")
            .expect("bubble-p1-b1 debug bounds");
        let start = bubble_bounds.center();
        let target = point(start.x + px(48.0), start.y + px(36.0));

        cx.simulate_mouse_down(start, MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_move(target, Some(MouseButton::Left), gpui::Modifiers::default());
        cx.simulate_mouse_up(target, MouseButton::Left, gpui::Modifiers::default());
        cx.update(|window, app| window.draw(app).clear(app));

        view.read_with(cx, |app, _| {
            let moved = &app.state.panels[0].bubbles[0];
            assert!((moved.x - (initial_pos.0 + 48.0)).abs() < 1.0);
            assert!((moved.y - (initial_pos.1 + 36.0)).abs() < 1.0);
        });
    }
}
