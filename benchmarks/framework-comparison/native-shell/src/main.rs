use gdk::prelude::*;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;
use std::time::Instant;
use yapbook_core::analytics::MemberCount;
use yapbook_core::{
    BenchmarkWorkload, ComicPanelSpec, SessionSummary, SpeechBubbleSpec, load_benchmark_workload,
};

const BENCH_FRAME_COUNT: usize = 120;
const WINDOW_WIDTH: i32 = 1320;
const WINDOW_HEIGHT: i32 = 880;
const DEFAULT_STAGE_WIDTH: f32 = 540.0;
const DEFAULT_STAGE_HEIGHT: f32 = 268.0;
const BUBBLE_STAGE_PADDING: f32 = 8.0;
const DAY_LABELS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const BG_SURFACE: u32 = 0xffffff;
const BG_MUTED: u32 = 0xefeae0;
const INK_PRIMARY: u32 = 0x1f1c18;
const INK_MUTED: u32 = 0x625b50;
const ACCENT_TERRACOTTA: u32 = 0xb84422;
const ACCENT_STRONG: u32 = 0x933317;

const COL_SESSION_TIME: u32 = 0;
const COL_SIGNAL_TEXT: u32 = 1;
const COL_MESSAGES: u32 = 2;
const COL_PARTICIPANTS: u32 = 3;
const COL_PREVIEW: u32 = 4;
const COL_IS_HIGH_SIGNAL: u32 = 5;
const COL_SIGNAL_FG: u32 = 6;
const COL_SIGNAL_BG: u32 = 7;
const COL_SIGNAL_WEIGHT: u32 = 8;

const THEME_CSS: &str = r#"
window, .yap-root {
    background-color: #f6f3ec;
    color: #1f1c18;
}
.yap-header {
    background-color: #fbf9f4;
    border-bottom: 1px solid #d9d1c3;
}
.yap-badge-dark {
    background-color: #1f1c18;
    color: #ffffff;
    font-weight: bold;
    font-size: 11px;
    border-radius: 6px;
    padding: 4px 10px;
}
.yap-title {
    color: #1f1c18;
    font-weight: bold;
    font-size: 17px;
}
.yap-pill {
    background-color: #ffffff;
    border: 1px solid #d9d1c3;
    border-radius: 6px;
    padding: 3px 8px;
}
.yap-pill-key {
    color: #625b50;
    font-size: 11px;
}
.yap-pill-val {
    color: #1f1c18;
    font-weight: bold;
    font-size: 11px;
}
.yap-summary-badge {
    background-color: #e3f0f1;
    color: #1d5c63;
    border: 1px solid #bfd8db;
    border-radius: 6px;
    padding: 4px 10px;
    font-weight: bold;
    font-size: 11px;
}
button.yap-btn {
    background-image: none;
    background-color: #ffffff;
    color: #1f1c18;
    border: 1px solid #d9d1c3;
    border-radius: 6px;
    padding: 5px 12px;
    font-weight: bold;
    font-size: 12px;
    box-shadow: none;
}
button.yap-btn:hover {
    background-color: #efeae0;
}
button.yap-btn-primary {
    background-image: none;
    background-color: #b84422;
    color: #ffffff;
    border: 1px solid #b84422;
    border-radius: 6px;
    padding: 5px 12px;
    font-weight: bold;
    font-size: 12px;
    box-shadow: none;
}
button.yap-btn-primary:hover {
    background-color: #933317;
    border-color: #933317;
}
button.yap-tab-btn {
    background-image: none;
    background-color: #ffffff;
    color: #1f1c18;
    border: 1px solid #d9d1c3;
    border-radius: 6px;
    padding: 6px 14px;
    font-weight: bold;
    font-size: 12px;
    box-shadow: none;
}
button.yap-tab-btn:hover {
    background-color: #efeae0;
}
button.yap-tab-active {
    background-image: none;
    background-color: #1f1c18;
    color: #ffffff;
    border: 1px solid #1f1c18;
    border-radius: 6px;
    padding: 6px 14px;
    font-weight: bold;
    font-size: 12px;
    box-shadow: none;
}
button.yap-filter-active {
    background-image: none;
    background-color: #b84422;
    color: #ffffff;
    border: 1px solid #b84422;
    border-radius: 6px;
    padding: 5px 12px;
    font-weight: bold;
    font-size: 12px;
    box-shadow: none;
}
.yap-card {
    background-color: #ffffff;
    border: 1px solid #d9d1c3;
    border-radius: 8px;
    padding: 12px;
}
.yap-card-label {
    color: #625b50;
    font-size: 11px;
    font-weight: bold;
}
.yap-card-value {
    color: #1f1c18;
    font-size: 21px;
    font-weight: bold;
}
.yap-card-sub {
    color: #625b50;
    font-size: 11px;
}
.yap-section-title {
    color: #1f1c18;
    font-weight: bold;
    font-size: 13px;
}
.yap-muted {
    color: #625b50;
    font-size: 11px;
}
.yap-list-frame {
    background-color: #fcfaf6;
    border: 1px solid #d9d1c3;
    border-radius: 8px;
}
treeview.yap-treeview {
    background-color: #fcfaf6;
    color: #1f1c18;
    font-size: 12px;
}
treeview.yap-treeview:selected {
    background-color: #f9e8e2;
    color: #1f1c18;
}
treeview.yap-treeview header button {
    background-image: none;
    background-color: #fbf9f4;
    color: #625b50;
    border-bottom: 1px solid #d9d1c3;
    font-weight: bold;
    font-size: 11px;
    padding: 6px 10px;
}
.yap-panel-card {
    background-color: #ffffff;
    border: 2px solid #1f1c18;
    border-radius: 8px;
}
.yap-panel-header {
    background-color: #fbf9f4;
    border-bottom: 1px solid #1f1c18;
    padding: 7px 12px;
}
.yap-panel-footer {
    background-color: #fbf9f4;
    border-top: 1px solid #d9d1c3;
    padding: 6px 12px;
    color: #625b50;
    font-size: 11px;
}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunMode {
    Interactive,
    WindowedBench,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Overview,
    Sessions,
    Comic,
}

impl ActiveTab {
    fn stack_name(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Sessions => "sessions",
            Self::Comic => "comic",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Sessions => "Sessions",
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

#[derive(Debug, Clone, Copy, PartialEq)]
struct HeatmapGeometry {
    left_margin: f64,
    top_margin: f64,
    cell_w: f64,
    cell_h: f64,
    gap: f64,
    cols: usize,
    rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct BenchStepAction {
    tab: ActiveTab,
    filter_changed: bool,
    scroll_progress: Option<f64>,
    redraw_overview: bool,
    redraw_comic: bool,
}

struct YapbookState {
    workload: BenchmarkWorkload,
    panels: Vec<ComicPanelSpec>,
    active_tab: ActiveTab,
    high_signal_only: bool,
    filtered_session_indices: Vec<usize>,
    high_signal_count: usize,
    peak_heatmap_cell: (usize, usize, u32),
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
        let panels = sanitize_panels(&workload.comic_panels);
        let high_signal_count = workload
            .sessions
            .iter()
            .filter(|session| session.is_high_signal)
            .count();
        let filtered_session_indices: Vec<usize> = (0..workload.sessions.len()).collect();
        let peak_heatmap_cell = find_peak_heatmap_cell(&workload.analytics.heatmap);

        Self {
            workload,
            panels,
            active_tab: ActiveTab::Overview,
            high_signal_only: false,
            filtered_session_indices,
            high_signal_count,
            peak_heatmap_cell,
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

    /// Update the high-signal session filter and return true if the filter state changed.
    fn set_high_signal_only(&mut self, high_signal_only: bool) -> bool {
        if self.high_signal_only == high_signal_only && !self.filtered_session_indices.is_empty() {
            return false;
        }
        let changed = self.high_signal_only != high_signal_only;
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
        changed
    }

    fn visible_session_count(&self) -> usize {
        self.filtered_session_indices.len()
    }

    #[cfg(test)]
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
        self.panels = sanitize_panels(&self.workload.comic_panels);
        self.drag_state = None;
    }

    fn heatmap_callout_text(&self) -> String {
        match self.hovered_heatmap {
            Some((day, hour, count)) => format!(
                "{} {:02}:00 UTC - {} msgs",
                DAY_LABELS[day],
                hour,
                format_count(count as u64)
            ),
            None => {
                let (day, hour, count) = self.peak_heatmap_cell;
                format!(
                    "Peak: {} {:02}:00 UTC ({} msgs/hr)",
                    DAY_LABELS[day],
                    hour,
                    format_count(count as u64)
                )
            }
        }
    }

    /// Drive one deterministic benchmark step across Overview hover, Sessions filter/scroll, and Comic drag.
    fn apply_bench_frame(&mut self, frame_idx: usize) -> BenchStepAction {
        match frame_idx {
            0..=29 => {
                self.set_tab(ActiveTab::Overview);
                let day = frame_idx % 7;
                let hour = (frame_idx * 5) % 24;
                let count = self.workload.analytics.heatmap[day][hour];
                self.hovered_heatmap = Some((day, hour, count));
                BenchStepAction {
                    tab: ActiveTab::Overview,
                    filter_changed: false,
                    scroll_progress: None,
                    redraw_overview: true,
                    redraw_comic: false,
                }
            }
            30..=74 => {
                self.set_tab(ActiveTab::Sessions);
                let filter_changed = if frame_idx == 30 || frame_idx == 42 {
                    self.set_high_signal_only(false)
                } else if frame_idx == 35 {
                    self.set_high_signal_only(true)
                } else {
                    false
                };
                let progress = ((frame_idx - 30) as f64 / 44.0).clamp(0.0, 1.0);
                BenchStepAction {
                    tab: ActiveTab::Sessions,
                    filter_changed,
                    scroll_progress: Some(progress),
                    redraw_overview: false,
                    redraw_comic: false,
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
                BenchStepAction {
                    tab: ActiveTab::Comic,
                    filter_changed: false,
                    scroll_progress: None,
                    redraw_overview: false,
                    redraw_comic: true,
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
            framework: "Native Shell (GTK3)".to_string(),
            mode: mode.to_string(),
            source_label: sanitize_no_emojis(&self.workload.source_label, 128, "benchmark-chat"),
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
    last_frame_time_us: Option<i64>,
    last_instant: Option<Instant>,
    frame_deltas_ms: Vec<f64>,
}

impl BenchRunner {
    fn new(process_start: Instant, auto_exit: bool) -> Self {
        Self {
            process_start,
            auto_exit,
            active: true,
            step: 0,
            first_frame_ms: None,
            last_frame_time_us: None,
            last_instant: None,
            frame_deltas_ms: Vec::with_capacity(BENCH_FRAME_COUNT),
        }
    }
}

#[derive(Clone)]
struct UiHandles {
    state: Rc<RefCell<YapbookState>>,
    stack: gtk::Stack,
    tab_buttons: [(ActiveTab, gtk::Button); 3],
    summary_badge: gtk::Label,
    rss_pill_val: gtk::Label,
    startup_pill_val: gtk::Label,
    heatmap_callout: gtk::Label,
    heatmap_area: gtk::DrawingArea,
    filter_all_btn: gtk::Button,
    filter_high_btn: gtk::Button,
    sessions_count_label: gtk::Label,
    high_signal_filter_flag: Rc<Cell<bool>>,
    filter_model: gtk::TreeModelFilter,
    sessions_scrolled: gtk::ScrolledWindow,
    tree_view: gtk::TreeView,
    panel_areas: Vec<gtk::DrawingArea>,
    bench_button: gtk::Button,
    bench_runner: Rc<RefCell<Option<BenchRunner>>>,
}

impl UiHandles {
    fn sync_tab_buttons(&self, active_tab: ActiveTab) {
        for (tab, btn) in &self.tab_buttons {
            let ctx = btn.style_context();
            if *tab == active_tab {
                ctx.remove_class("yap-tab-btn");
                ctx.add_class("yap-tab-active");
            } else {
                ctx.remove_class("yap-tab-active");
                ctx.add_class("yap-tab-btn");
            }
        }
    }

    fn sync_session_filter_ui(&self, high_signal_only: bool, visible: usize, total: usize) {
        self.high_signal_filter_flag.set(high_signal_only);
        self.filter_model.refilter();
        self.sessions_count_label.set_text(&format!(
            "Showing {} of {} sessions",
            format_count(visible as u64),
            format_count(total as u64),
        ));

        let all_ctx = self.filter_all_btn.style_context();
        let high_ctx = self.filter_high_btn.style_context();
        if high_signal_only {
            all_ctx.remove_class("yap-filter-active");
            all_ctx.add_class("yap-btn");
            high_ctx.remove_class("yap-btn");
            high_ctx.add_class("yap-filter-active");
        } else {
            high_ctx.remove_class("yap-filter-active");
            high_ctx.add_class("yap-btn");
            all_ctx.remove_class("yap-btn");
            all_ctx.add_class("yap-filter-active");
        }
    }

    fn scroll_sessions_to_progress(&self, progress: f64) {
        let adj = self.sessions_scrolled.vadjustment();
        let max_scroll = (adj.upper() - adj.page_size()).max(0.0);
        if max_scroll > 0.0 {
            adj.set_value((progress.clamp(0.0, 1.0) * max_scroll).clamp(0.0, max_scroll));
        } else {
            adj.set_value(0.0);
        }
    }

    fn refresh_rss_ui(&self) {
        if let Some(rss_kb) = read_vm_rss_kb() {
            self.state.borrow_mut().live_rss_kb = rss_kb;
            self.rss_pill_val
                .set_text(&format!("{:.1} MB", rss_kb as f64 / 1024.0));
        }
    }

    fn start_benchmark(&self, window: &gtk::ApplicationWindow, app: &gtk::Application, process_start: Instant, auto_exit: bool) {
        {
            let mut slot = self.bench_runner.borrow_mut();
            if slot.as_ref().is_some_and(|r| r.active) {
                return;
            }
            *slot = Some(BenchRunner::new(process_start, auto_exit));
        }
        self.bench_button.set_label("Running 120-Frame Bench...");

        let handles = self.clone();
        let app_clone = app.clone();
        window.add_tick_callback(move |win, frame_clock| {
            let frame_time_us = frame_clock.frame_time();
            let now = Instant::now();

            let outcome = {
                let mut runner_slot = handles.bench_runner.borrow_mut();
                let Some(runner) = runner_slot.as_mut() else {
                    return glib::ControlFlow::Break;
                };
                if !runner.active {
                    return glib::ControlFlow::Break;
                }

                if runner.first_frame_ms.is_none() {
                    runner.first_frame_ms = Some(elapsed_ms(runner.process_start));
                }
                if let Some(delta_ms) = compute_tick_delta_ms(
                    runner.last_frame_time_us,
                    frame_time_us,
                    runner.last_instant,
                    now,
                ) {
                    runner.frame_deltas_ms.push(delta_ms);
                }
                runner.last_frame_time_us = Some(frame_time_us);
                runner.last_instant = Some(now);

                if runner.frame_deltas_ms.len() >= BENCH_FRAME_COUNT {
                    let first_frame_ms = runner.first_frame_ms.unwrap_or(0.0);
                    let deltas = runner.frame_deltas_ms.clone();
                    let should_quit = runner.auto_exit;
                    runner.active = false;
                    Err((first_frame_ms, deltas, should_quit))
                } else {
                    let frame_idx = runner.step.min(BENCH_FRAME_COUNT - 1);
                    runner.step += 1;
                    Ok(frame_idx)
                }
            };

            match outcome {
                Ok(frame_idx) => {
                    let (action, callout, high_signal_only, visible, total) = {
                        let mut st = handles.state.borrow_mut();
                        let action = st.apply_bench_frame(frame_idx);
                        (
                            action,
                            st.heatmap_callout_text(),
                            st.high_signal_only,
                            st.visible_session_count(),
                            st.workload.sessions.len(),
                        )
                    };

                    if handles.stack.visible_child_name().as_deref() != Some(action.tab.stack_name()) {
                        handles.stack.set_visible_child_name(action.tab.stack_name());
                    }
                    handles.sync_tab_buttons(action.tab);

                    if action.redraw_overview {
                        handles.heatmap_callout.set_text(&callout);
                        handles.heatmap_area.queue_draw();
                    }
                    if action.filter_changed {
                        handles.sync_session_filter_ui(high_signal_only, visible, total);
                    }
                    if let Some(progress) = action.scroll_progress {
                        handles.scroll_sessions_to_progress(progress);
                        handles.tree_view.queue_draw();
                    }
                    if action.redraw_comic {
                        if let Some(area) = handles.panel_areas.first() {
                            area.queue_draw();
                        }
                    }
                    win.queue_draw();
                    glib::ControlFlow::Continue
                }
                Err((first_frame_ms, deltas, should_quit)) => {
                    let notes = describe_gtk_notes(win);
                    let result = {
                        let mut st = handles.state.borrow_mut();
                        let res = st.build_bench_result("windowed", first_frame_ms, &deltas, notes);
                        st.live_rss_kb = res.vm_rss_kb;
                        res
                    };

                    handles.rss_pill_val.set_text(&format!("{:.1} MB", result.vm_rss_mb));
                    handles.summary_badge.set_text(&format!(
                        "{:.1} FPS | avg {:.2} ms | p95 {:.2} ms | max {:.2} ms | VmRSS {:.1} MB",
                        result.effective_fps,
                        result.avg_frame_ms,
                        result.p95_frame_ms,
                        result.max_frame_ms,
                        result.vm_rss_mb
                    ));
                    handles.bench_button.set_label("Run 120-Frame Bench");
                    emit_bench_result(&result);

                    if should_quit {
                        app_clone.quit();
                    }
                    glib::ControlFlow::Break
                }
            }
        });
        window.queue_draw();
    }
}

/// Sanitize display strings to strip emojis/pictographs and collapse newlines.
fn is_emoji_or_pictograph(c: char) -> bool {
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

fn sanitize_no_emojis(input: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = input
        .chars()
        .filter(|&c| !is_emoji_or_pictograph(c))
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

fn sanitize_panels(panels: &[ComicPanelSpec]) -> Vec<ComicPanelSpec> {
    panels
        .iter()
        .map(|panel| ComicPanelSpec {
            panel_id: panel.panel_id,
            title: sanitize_no_emojis(&panel.title, 80, "Panel"),
            scene_note: sanitize_no_emojis(&panel.scene_note, 160, "Storyboard scene"),
            bg_hex: panel.bg_hex,
            bubbles: panel
                .bubbles
                .iter()
                .map(|b| SpeechBubbleSpec {
                    id: b.id.clone(),
                    speaker: sanitize_no_emojis(&b.speaker, 32, "Speaker"),
                    text: sanitize_no_emojis(&b.text, 160, "..."),
                    x: b.x,
                    y: b.y,
                    width: b.width,
                    height: b.height,
                    style: sanitize_no_emojis(&b.style, 24, "speech"),
                })
                .collect(),
        })
        .collect()
}

fn find_peak_heatmap_cell(heatmap: &[[u32; 24]; 7]) -> (usize, usize, u32) {
    let mut best = (0usize, 0usize, 0u32);
    for (day, row) in heatmap.iter().enumerate() {
        for (hour, &count) in row.iter().enumerate() {
            if count > best.2 {
                best = (day, hour, count);
            }
        }
    }
    best
}

fn compute_bar_ratios(members: &[MemberCount], total_messages: u64) -> Vec<(f64, f64)> {
    let max_count = members.first().map_or(1, |m| m.count).max(1) as f64;
    let total = total_messages.max(1) as f64;
    members
        .iter()
        .map(|m| {
            let ratio = (m.count as f64 / max_count).clamp(0.02, 1.0);
            let share_pct = (m.count as f64 / total) * 100.0;
            (ratio, share_pct)
        })
        .collect()
}

fn compute_heatmap_geometry(width: f64, height: f64) -> HeatmapGeometry {
    let left_margin = 40.0;
    let top_margin = 20.0;
    let right_pad = 6.0;
    let bottom_pad = 4.0;
    let gap = 3.0;
    let cols = 24usize;
    let rows = 7usize;
    let avail_w = (width - left_margin - right_pad - gap * (cols - 1) as f64).max(cols as f64);
    let avail_h = (height - top_margin - bottom_pad - gap * (rows - 1) as f64).max(rows as f64);
    let cell_w = avail_w / cols as f64;
    let cell_h = (avail_h / rows as f64).clamp(14.0, 38.0);
    HeatmapGeometry {
        left_margin,
        top_margin,
        cell_w,
        cell_h,
        gap,
        cols,
        rows,
    }
}

fn heatmap_cell_rect(geom: &HeatmapGeometry, day: usize, hour: usize) -> (f64, f64, f64, f64) {
    let x = geom.left_margin + hour as f64 * (geom.cell_w + geom.gap);
    let y = geom.top_margin + day as f64 * (geom.cell_h + geom.gap);
    (x, y, geom.cell_w, geom.cell_h)
}

fn heatmap_cell_at_point(x: f64, y: f64, width: f64, height: f64) -> Option<(usize, usize)> {
    let geom = compute_heatmap_geometry(width, height);
    if x < geom.left_margin || y < geom.top_margin {
        return None;
    }
    let step_x = geom.cell_w + geom.gap;
    let step_y = geom.cell_h + geom.gap;
    let col_f = (x - geom.left_margin) / step_x;
    let row_f = (y - geom.top_margin) / step_y;
    if col_f < 0.0 || row_f < 0.0 {
        return None;
    }
    let hour = col_f.floor() as usize;
    let day = row_f.floor() as usize;
    if day >= geom.rows || hour >= geom.cols {
        return None;
    }
    let (rx, ry, rw, rh) = heatmap_cell_rect(&geom, day, hour);
    if x >= rx && x <= rx + rw && y >= ry && y <= ry + rh {
        Some((day, hour))
    } else {
        None
    }
}

fn rgb_u32_to_f64(hex: u32) -> (f64, f64, f64) {
    let r = ((hex >> 16) & 0xff) as f64 / 255.0;
    let g = ((hex >> 8) & 0xff) as f64 / 255.0;
    let b = (hex & 0xff) as f64 / 255.0;
    (r, g, b)
}

fn heatmap_cell_rgba(value: u32, max_cell: u32) -> (f64, f64, f64, f64) {
    if value == 0 || max_cell == 0 {
        let (r, g, b) = rgb_u32_to_f64(0xf1ece2);
        return (r, g, b, 1.0);
    }
    let ratio = (value as f64 / max_cell as f64).clamp(0.0, 1.0);
    let alpha = (0.18 + ratio * 0.82).clamp(0.18, 1.0);
    let (r, g, b) = rgb_u32_to_f64(ACCENT_TERRACOTTA);
    (r, g, b, alpha)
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

/// Hit-test bubbles in reverse paint order so topmost overlapping bubble wins.
fn hit_test_bubble(bubbles: &[SpeechBubbleSpec], x: f32, y: f32) -> Option<String> {
    bubbles.iter().rev().find_map(|b| {
        if x >= b.x && x <= b.x + b.width && y >= b.y && y <= b.y + b.height {
            Some(b.id.clone())
        } else {
            None
        }
    })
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
        return "Unknown UTC".to_string();
    }
    let days = epoch_secs.div_euclid(86_400);
    let secs_of_day = epoch_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;

    // Howard Hinnant civil-from-days conversion (proleptic Gregorian, UTC).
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

fn format_participants_summary(participants: &[String]) -> String {
    if participants.is_empty() {
        return "No participants".to_string();
    }
    let shown: Vec<String> = participants
        .iter()
        .take(3)
        .map(|p| sanitize_no_emojis(p, 18, "Member"))
        .collect();
    let extra = participants.len().saturating_sub(3);
    if extra > 0 {
        format!("{} (+{extra})", shown.join(", "))
    } else {
        shown.join(", ")
    }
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

fn compute_tick_delta_ms(
    prev_us: Option<i64>,
    curr_us: i64,
    prev_instant: Option<Instant>,
    now: Instant,
) -> Option<f64> {
    let prev_inst = prev_instant?;
    if let Some(p_us) = prev_us {
        if p_us > 0 && curr_us > p_us {
            return Some((curr_us - p_us) as f64 / 1000.0);
        }
    }
    Some(now.duration_since(prev_inst).as_secs_f64() * 1000.0)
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
        if arg.as_ref() == "--bench" {
            saw_bench = true;
        }
    }
    if saw_bench || auto_exit_env {
        RunMode::WindowedBench
    } else {
        RunMode::Interactive
    }
}

fn describe_gtk_notes(window: &gtk::ApplicationWindow) -> String {
    let display = WidgetExt::display(window);
    let backend = display.name();
    format!(
        "gtk={}.{}.{}; backend={backend}; wayland={}; x11={}",
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version(),
        std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "unset".to_string()),
        std::env::var("DISPLAY").unwrap_or_else(|_| "unset".to_string()),
    )
}

fn emit_bench_result(result: &BenchResult) {
    let json = serde_json::to_string(result).expect("failed to serialize GTK3 bench result");
    println!("YAPBOOK_BENCH_RESULT:{json}");
    let _ = std::io::stdout().flush();
}

fn cairo_rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, radius: f64) {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let right = x + w;
    let bottom = y + h;
    cr.new_sub_path();
    cr.arc(right - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(right - r, bottom - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        bottom - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

#[allow(clippy::too_many_arguments)]
fn draw_pango_text(
    widget: &impl IsA<gtk::Widget>,
    cr: &cairo::Context,
    x: f64,
    y: f64,
    text: &str,
    font_size_pt: f64,
    weight: pango::Weight,
    color_rgb: u32,
    max_width_px: Option<f64>,
    max_height_px: Option<f64>,
    wrap: bool,
    align: pango::Alignment,
) {
    let layout = widget.create_pango_layout(Some(text));
    let mut desc = pango::FontDescription::new();
    desc.set_family("Sans");
    desc.set_size((font_size_pt * pango::SCALE as f64).round() as i32);
    desc.set_weight(weight);
    layout.set_font_description(Some(&desc));
    layout.set_alignment(align);
    if let Some(w) = max_width_px {
        layout.set_width((w.max(1.0) * pango::SCALE as f64).round() as i32);
        if wrap {
            layout.set_wrap(pango::WrapMode::WordChar);
        }
        layout.set_ellipsize(pango::EllipsizeMode::End);
    }
    if let Some(h) = max_height_px {
        layout.set_height((h.max(1.0) * pango::SCALE as f64).round() as i32);
    }

    let attrs = pango::AttrList::new();
    let r = (((color_rgb >> 16) & 0xff) as u16) * 257;
    let g = (((color_rgb >> 8) & 0xff) as u16) * 257;
    let b = ((color_rgb & 0xff) as u16) * 257;
    attrs.insert(pango::AttrColor::new_foreground(r, g, b));
    layout.set_attributes(Some(&attrs));

    let style_ctx = widget.style_context();
    gtk::render_layout(&style_ctx, cr, x, y, &layout);
}

fn draw_participants_chart(
    area: &gtk::DrawingArea,
    cr: &cairo::Context,
    state: &YapbookState,
) {
    let width = area.allocated_width() as f64;
    let height = area.allocated_height() as f64;
    if width <= 20.0 || height <= 20.0 {
        return;
    }

    let (sr, sg, sb) = rgb_u32_to_f64(BG_SURFACE);
    cr.set_source_rgb(sr, sg, sb);
    let _ = cr.paint();

    let analytics = &state.workload.analytics;
    let top_members: Vec<MemberCount> = analytics.messages_per_member.iter().take(10).cloned().collect();
    if top_members.is_empty() {
        draw_pango_text(
            area,
            cr,
            12.0,
            16.0,
            "No participant data",
            9.5,
            pango::Weight::Normal,
            INK_MUTED,
            Some(width - 24.0),
            None,
            false,
            pango::Alignment::Left,
        );
        return;
    }

    let ratios = compute_bar_ratios(&top_members, analytics.total_messages);
    let n = top_members.len();
    let row_h = ((height - 8.0) / n as f64).clamp(26.0, 44.0);
    let left_w = (width * 0.56).max(60.0);
    let right_w = (width * 0.40).max(60.0);
    let bar_w = (width - 8.0).max(20.0);

    let (track_r, track_g, track_b) = rgb_u32_to_f64(BG_MUTED);
    let (fill_r, fill_g, fill_b) = rgb_u32_to_f64(ACCENT_TERRACOTTA);

    for (idx, (member, (ratio, share_pct))) in top_members.iter().zip(ratios.iter()).enumerate() {
        let y0 = 4.0 + idx as f64 * row_h;
        let name = format!(
            "{}. {}",
            idx + 1,
            sanitize_no_emojis(&member.name, 22, "Member")
        );
        let metric = format!("{} ({share_pct:.1}%)", format_count(member.count));

        draw_pango_text(
            area,
            cr,
            4.0,
            y0,
            &name,
            8.8,
            pango::Weight::Semibold,
            INK_PRIMARY,
            Some(left_w),
            None,
            false,
            pango::Alignment::Left,
        );
        draw_pango_text(
            area,
            cr,
            width - right_w - 4.0,
            y0 + 0.5,
            &metric,
            8.3,
            pango::Weight::Normal,
            INK_MUTED,
            Some(right_w),
            None,
            false,
            pango::Alignment::Right,
        );

        let bar_y = y0 + 18.0;
        let bar_h = 8.0;
        cairo_rounded_rect(cr, 4.0, bar_y, bar_w, bar_h, 4.0);
        cr.set_source_rgb(track_r, track_g, track_b);
        let _ = cr.fill();

        let active_w = (bar_w * *ratio).max(4.0);
        cairo_rounded_rect(cr, 4.0, bar_y, active_w, bar_h, 4.0);
        cr.set_source_rgb(fill_r, fill_g, fill_b);
        let _ = cr.fill();
    }
}

fn draw_heatmap_grid(area: &gtk::DrawingArea, cr: &cairo::Context, state: &YapbookState) {
    let width = area.allocated_width() as f64;
    let height = area.allocated_height() as f64;
    if width <= 40.0 || height <= 40.0 {
        return;
    }

    let (sr, sg, sb) = rgb_u32_to_f64(BG_SURFACE);
    cr.set_source_rgb(sr, sg, sb);
    let _ = cr.paint();

    let geom = compute_heatmap_geometry(width, height);
    let analytics = &state.workload.analytics;

    for hour in 0..geom.cols {
        let hx = geom.left_margin + hour as f64 * (geom.cell_w + geom.gap);
        draw_pango_text(
            area,
            cr,
            hx,
            2.0,
            &format!("{hour:02}"),
            7.5,
            pango::Weight::Normal,
            INK_MUTED,
            Some(geom.cell_w),
            None,
            false,
            pango::Alignment::Center,
        );
    }

    let (ink_r, ink_g, ink_b) = rgb_u32_to_f64(INK_PRIMARY);
    for (day, label) in DAY_LABELS.iter().enumerate() {
        let dy = geom.top_margin + day as f64 * (geom.cell_h + geom.gap) + (geom.cell_h - 14.0) * 0.5;
        draw_pango_text(
            area,
            cr,
            2.0,
            dy.max(geom.top_margin),
            label,
            8.2,
            pango::Weight::Semibold,
            INK_MUTED,
            Some(geom.left_margin - 6.0),
            None,
            false,
            pango::Alignment::Left,
        );

        for hour in 0..geom.cols {
            let count = analytics.heatmap[day][hour];
            let (rx, ry, rw, rh) = heatmap_cell_rect(&geom, day, hour);
            let (cr_r, cr_g, cr_b, cr_a) = heatmap_cell_rgba(count, analytics.max_heatmap_cell);
            cairo_rounded_rect(cr, rx, ry, rw, rh, 3.0);
            cr.set_source_rgba(cr_r, cr_g, cr_b, cr_a);
            let _ = cr.fill_preserve();

            let is_hovered = state
                .hovered_heatmap
                .is_some_and(|(hd, hh, _)| hd == day && hh == hour);
            if is_hovered {
                cr.set_source_rgb(ink_r, ink_g, ink_b);
                cr.set_line_width(2.0);
            } else {
                cr.set_source_rgba(ink_r, ink_g, ink_b, 0.10);
                cr.set_line_width(1.0);
            }
            let _ = cr.stroke();
        }
    }
}

fn draw_heatmap_legend(area: &gtk::DrawingArea, cr: &cairo::Context, max_cell: u32) {
    let width = area.allocated_width() as f64;
    let height = area.allocated_height() as f64;
    if width <= 40.0 || height <= 10.0 {
        return;
    }
    let (sr, sg, sb) = rgb_u32_to_f64(BG_SURFACE);
    cr.set_source_rgb(sr, sg, sb);
    let _ = cr.paint();

    let (ink_r, ink_g, ink_b) = rgb_u32_to_f64(INK_PRIMARY);
    let max_label = format!("{} msgs/hr", format_count(max_cell as u64));
    let right_text_w = 105.0;
    let swatches_w = 5.0 * 18.0 + 4.0 * 4.0;
    let left_text_w = 46.0;
    let start_x = (width - (left_text_w + swatches_w + right_text_w + 16.0)).max(4.0);
    let y_mid = (height - 12.0) * 0.5;

    draw_pango_text(
        area,
        cr,
        start_x,
        y_mid - 1.0,
        "0 msgs",
        8.0,
        pango::Weight::Normal,
        INK_MUTED,
        Some(left_text_w),
        None,
        false,
        pango::Alignment::Right,
    );

    let swatch_x0 = start_x + left_text_w + 8.0;
    for (idx, step) in [0.0_f64, 0.25, 0.5, 0.75, 1.0].into_iter().enumerate() {
        let sample = (max_cell.max(1) as f64 * step).round() as u32;
        let (r, g, b, a) = heatmap_cell_rgba(sample, max_cell.max(1));
        let sx = swatch_x0 + idx as f64 * 22.0;
        cairo_rounded_rect(cr, sx, y_mid + 1.0, 18.0, 10.0, 2.0);
        cr.set_source_rgba(r, g, b, a);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(ink_r, ink_g, ink_b, 0.2);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    }

    draw_pango_text(
        area,
        cr,
        swatch_x0 + swatches_w + 8.0,
        y_mid - 1.0,
        &max_label,
        8.0,
        pango::Weight::Normal,
        INK_MUTED,
        Some(right_text_w),
        None,
        false,
        pango::Alignment::Left,
    );
}

fn draw_comic_panel_stage(
    area: &gtk::DrawingArea,
    cr: &cairo::Context,
    panel: &ComicPanelSpec,
    drag_state: Option<&BubbleDragState>,
) {
    let width = area.allocated_width() as f64;
    let height = area.allocated_height() as f64;
    if width <= 20.0 || height <= 20.0 {
        return;
    }

    let (bg_r, bg_g, bg_b) = rgb_u32_to_f64(panel.bg_hex);
    cr.set_source_rgb(bg_r, bg_g, bg_b);
    let _ = cr.paint();

    let (ink_r, ink_g, ink_b) = rgb_u32_to_f64(INK_PRIMARY);
    let (acc_r, acc_g, acc_b) = rgb_u32_to_f64(ACCENT_TERRACOTTA);

    // Subtle halftone dot backdrop matching GPUI panel stage.
    cr.set_source_rgba(ink_r, ink_g, ink_b, 0.09);
    let mut y = 12.0;
    while y < height {
        let mut x = 12.0;
        while x < width {
            cr.rectangle(x, y, 2.0, 2.0);
            x += 22.0;
        }
        y += 22.0;
    }
    let _ = cr.fill();

    // Draw non-dragged bubbles first, then the actively dragged bubble on top.
    let mut ordered: Vec<&SpeechBubbleSpec> = Vec::with_capacity(panel.bubbles.len());
    let mut active_bubble: Option<&SpeechBubbleSpec> = None;
    for b in &panel.bubbles {
        let is_dragged =
            drag_state.is_some_and(|d| d.panel_id == panel.panel_id && d.bubble_id == b.id);
        if is_dragged {
            active_bubble = Some(b);
        } else {
            ordered.push(b);
        }
    }
    if let Some(b) = active_bubble {
        ordered.push(b);
    }

    for bubble in ordered {
        let is_dragged =
            drag_state.is_some_and(|d| d.panel_id == panel.panel_id && d.bubble_id == bubble.id);
        let bx = bubble.x as f64;
        let by = bubble.y as f64;
        let bw = bubble.width as f64;
        let bh = bubble.height as f64;

        let (fill_hex, radius) = match bubble.style.as_str() {
            "shout" => (0xfff6df, 10.0),
            "caption" => (0xfdf2cf, 4.0),
            "thought" => (0xeef5fb, 16.0),
            _ => (0xffffff, 12.0),
        };
        let (fr, fg, fb) = rgb_u32_to_f64(fill_hex);

        // Drop shadow.
        cairo_rounded_rect(cr, bx + 2.0, by + 3.0, bw, bh, radius);
        cr.set_source_rgba(0.0, 0.0, 0.0, if is_dragged { 0.22 } else { 0.13 });
        let _ = cr.fill();

        // Bubble fill.
        cairo_rounded_rect(cr, bx, by, bw, bh, radius);
        cr.set_source_rgb(fr, fg, fb);
        let _ = cr.fill_preserve();

        // Bubble outline.
        let _ = cr.save();
        if bubble.style == "thought" {
            cr.set_dash(&[5.0, 4.0], 0.0);
        }
        if is_dragged {
            cr.set_source_rgb(acc_r, acc_g, acc_b);
            cr.set_line_width(2.2);
        } else {
            cr.set_source_rgb(ink_r, ink_g, ink_b);
            cr.set_line_width(1.8);
        }
        let _ = cr.stroke();
        let _ = cr.restore();

        // Clip bubble text inside the frame.
        let _ = cr.save();
        cairo_rounded_rect(cr, bx + 2.0, by + 2.0, (bw - 4.0).max(1.0), (bh - 4.0).max(1.0), radius);
        cr.clip();

        let inner_w = (bw - 16.0).max(20.0);
        draw_pango_text(
            area,
            cr,
            bx + 8.0,
            by + 6.0,
            &bubble.speaker,
            8.2,
            pango::Weight::Bold,
            ACCENT_STRONG,
            Some(inner_w * 0.72),
            None,
            false,
            pango::Alignment::Left,
        );
        draw_pango_text(
            area,
            cr,
            bx + 8.0 + inner_w * 0.72,
            by + 6.5,
            &bubble.style,
            7.5,
            pango::Weight::Normal,
            INK_MUTED,
            Some(inner_w * 0.28),
            None,
            false,
            pango::Alignment::Right,
        );
        draw_pango_text(
            area,
            cr,
            bx + 8.0,
            by + 23.0,
            &bubble.text,
            8.3,
            pango::Weight::Normal,
            INK_PRIMARY,
            Some(inner_w),
            Some((bh - 28.0).max(14.0)),
            true,
            pango::Alignment::Left,
        );

        let _ = cr.restore();
    }
}

fn install_css_theme(window: &gtk::ApplicationWindow) {
    let provider = gtk::CssProvider::new();
    if let Err(err) = provider.load_from_data(THEME_CSS.as_bytes()) {
        eprintln!("warning: failed to load GTK3 CSS theme: {err}");
        return;
    }
    if let Some(screen) = gtk::prelude::GtkWindowExt::screen(window) {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn build_telemetry_pill(key: &str, value: &str) -> (gtk::Box, gtk::Label) {
    let pill = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    pill.style_context().add_class("yap-pill");

    let key_lbl = gtk::Label::new(Some(key));
    key_lbl.style_context().add_class("yap-pill-key");
    let val_lbl = gtk::Label::new(Some(value));
    val_lbl.style_context().add_class("yap-pill-val");

    pill.pack_start(&key_lbl, false, false, 0);
    pill.pack_start(&val_lbl, false, false, 0);
    (pill, val_lbl)
}

fn build_kpi_card(title: &str, value: &str, subtitle: &str) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
    card.style_context().add_class("yap-card");
    card.set_hexpand(true);

    let title_lbl = gtk::Label::new(Some(title));
    title_lbl.style_context().add_class("yap-card-label");
    title_lbl.set_xalign(0.0);

    let val_lbl = gtk::Label::new(Some(value));
    val_lbl.style_context().add_class("yap-card-value");
    val_lbl.set_xalign(0.0);
    val_lbl.set_ellipsize(pango::EllipsizeMode::End);

    let sub_lbl = gtk::Label::new(Some(subtitle));
    sub_lbl.style_context().add_class("yap-card-sub");
    sub_lbl.set_xalign(0.0);
    sub_lbl.set_ellipsize(pango::EllipsizeMode::End);

    card.pack_start(&title_lbl, false, false, 0);
    card.pack_start(&val_lbl, false, false, 0);
    card.pack_start(&sub_lbl, false, false, 0);
    card
}

fn populate_sessions_store(store: &gtk::ListStore, sessions: &[SessionSummary]) {
    for session in sessions {
        let session_time = format!(
            "Session #{} | {}",
            session.id,
            format_utc_timestamp(session.start_time)
        );
        let (signal_text, signal_fg, signal_bg, signal_weight) = if session.is_high_signal {
            ("High Signal", "#933317", "#f9e8e2", 700i32)
        } else {
            ("Standard", "#625b50", "#efeae0", 500i32)
        };
        let messages_col = format!(
            "{} msgs | {:.1}m | Score {:.1}",
            session.message_count, session.duration_mins, session.richness_score
        );
        let participants_col = format_participants_summary(&session.participants);
        let preview_col = sanitize_no_emojis(&session.preview, 110, "(empty message)");

        store.insert_with_values(
            None,
            &[
                (COL_SESSION_TIME, &session_time),
                (COL_SIGNAL_TEXT, &signal_text),
                (COL_MESSAGES, &messages_col),
                (COL_PARTICIPANTS, &participants_col),
                (COL_PREVIEW, &preview_col),
                (COL_IS_HIGH_SIGNAL, &session.is_high_signal),
                (COL_SIGNAL_FG, &signal_fg),
                (COL_SIGNAL_BG, &signal_bg),
                (COL_SIGNAL_WEIGHT, &signal_weight),
            ],
        );
    }
}

fn add_fixed_text_column(
    tree_view: &gtk::TreeView,
    title: &str,
    model_col: i32,
    fixed_width: i32,
    expand: bool,
    fg_col: Option<i32>,
    bg_col: Option<i32>,
    weight_col: Option<i32>,
) {
    let col = gtk::TreeViewColumn::new();
    col.set_title(title);
    col.set_sizing(gtk::TreeViewColumnSizing::Fixed);
    col.set_fixed_width(fixed_width);
    col.set_resizable(true);
    col.set_expand(expand);

    let cell = gtk::CellRendererText::new();
    cell.set_ellipsize(pango::EllipsizeMode::End);
    cell.set_xpad(10);
    cell.set_ypad(8);
    gtk::prelude::TreeViewColumnExt::pack_start(&col, &cell, true);
    gtk::prelude::TreeViewColumnExt::add_attribute(&col, &cell, "text", model_col);
    if let Some(fg) = fg_col {
        gtk::prelude::TreeViewColumnExt::add_attribute(&col, &cell, "foreground", fg);
    }
    if let Some(bg) = bg_col {
        gtk::prelude::TreeViewColumnExt::add_attribute(&col, &cell, "cell-background", bg);
    }
    if let Some(w) = weight_col {
        gtk::prelude::TreeViewColumnExt::add_attribute(&col, &cell, "weight", w);
    }
    tree_view.append_column(&col);
}

fn build_and_run_ui(
    app: &gtk::Application,
    workload: BenchmarkWorkload,
    idle_rss_kb: u64,
    loaded_rss_kb: u64,
    workload_load_ms: f64,
    process_start: Instant,
    auto_bench: bool,
) {
    let state = Rc::new(RefCell::new(YapbookState::new(
        workload,
        idle_rss_kb,
        loaded_rss_kb,
        0.0,
        workload_load_ms,
    )));

    let window = gtk::ApplicationWindow::new(app);
    window.set_title("Yapbook Benchmark - Native Shell (GTK3)");
    window.set_default_size(WINDOW_WIDTH, WINDOW_HEIGHT);
    window.set_size_request(960, 640);
    install_css_theme(&window);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.style_context().add_class("yap-root");

    // Header region.
    let header = gtk::Box::new(gtk::Orientation::Vertical, 8);
    header.style_context().add_class("yap-header");
    header.set_margin_start(0);
    header.set_margin_end(0);
    header.set_border_width(12);

    let brand_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let badge = gtk::Label::new(Some(&format!(
        "GTK {}.{}.{}",
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version()
    )));
    badge.style_context().add_class("yap-badge-dark");

    let title_lbl = gtk::Label::new(Some("Yapbook Benchmark - Native Shell (GTK3)"));
    title_lbl.style_context().add_class("yap-title");

    let refresh_rss_btn = gtk::Button::with_label("Refresh RSS");
    refresh_rss_btn.style_context().add_class("yap-btn");

    let bench_btn = gtk::Button::with_label("Run 120-Frame Bench");
    bench_btn.style_context().add_class("yap-btn-primary");

    brand_row.pack_start(&badge, false, false, 0);
    brand_row.pack_start(&title_lbl, false, false, 4);
    brand_row.pack_end(&bench_btn, false, false, 0);
    brand_row.pack_end(&refresh_rss_btn, false, false, 0);

    // Telemetry strip.
    let stats_strip = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let (source_label, total_messages, total_sessions, high_signal_count, parse_ms, analytics_ms, sessionize_ms, total_core_ms, rss_kb, analytics_snapshot) = {
        let st = state.borrow();
        (
            sanitize_no_emojis(&st.workload.source_label, 64, "benchmark-chat"),
            st.workload.analytics.total_messages,
            st.workload.sessions.len(),
            st.high_signal_count,
            st.workload.parse_ms,
            st.workload.analytics_ms,
            st.workload.sessionize_ms,
            st.workload.total_core_ms,
            st.live_rss_kb,
            st.workload.analytics.clone(),
        )
    };

    let (p_source, source_pill_val) = build_telemetry_pill("Source", &source_label);
    source_pill_val.set_ellipsize(pango::EllipsizeMode::End);
    source_pill_val.set_max_width_chars(24);
    let (p_msgs, _) = build_telemetry_pill("Messages", &format_count(total_messages));
    let (p_sess, _) = build_telemetry_pill("Sessions", &format_count(total_sessions as u64));
    let (p_hs, _) = build_telemetry_pill("High Signal", &format_count(high_signal_count as u64));
    let (p_parse, _) = build_telemetry_pill("parse_ms", &format!("{parse_ms:.2} ms"));
    let (p_ana, _) = build_telemetry_pill("analytics_ms", &format!("{analytics_ms:.2} ms"));
    let (p_ses_ms, _) = build_telemetry_pill("sessionize_ms", &format!("{sessionize_ms:.2} ms"));
    let (p_startup, startup_pill_val) = build_telemetry_pill("Startup", "0.00 ms");
    let (p_rss, rss_pill_val) = build_telemetry_pill("VmRSS", &format!("{:.1} MB", rss_kb as f64 / 1024.0));

    for pill in [
        &p_source,
        &p_msgs,
        &p_sess,
        &p_hs,
        &p_parse,
        &p_ana,
        &p_ses_ms,
        &p_startup,
        &p_rss,
    ] {
        stats_strip.pack_start(pill, false, false, 0);
    }

    // Navigation row + live workload summary badge.
    let nav_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let btn_overview = gtk::Button::with_label(ActiveTab::Overview.label());
    btn_overview.style_context().add_class("yap-tab-active");
    let btn_sessions = gtk::Button::with_label(ActiveTab::Sessions.label());
    btn_sessions.style_context().add_class("yap-tab-btn");
    let btn_comic = gtk::Button::with_label(ActiveTab::Comic.label());
    btn_comic.style_context().add_class("yap-tab-btn");

    let summary_badge = gtk::Label::new(Some(&format!(
        "{source_label} | {} msgs | {} sessions ({high_signal_count} high-signal) | Core {total_core_ms:.2} ms",
        format_count(total_messages),
        format_count(total_sessions as u64),
    )));
    summary_badge.style_context().add_class("yap-summary-badge");
    summary_badge.set_ellipsize(pango::EllipsizeMode::End);
    summary_badge.set_max_width_chars(56);

    nav_row.pack_start(&btn_overview, false, false, 0);
    nav_row.pack_start(&btn_sessions, false, false, 0);
    nav_row.pack_start(&btn_comic, false, false, 0);
    nav_row.pack_end(&summary_badge, false, false, 0);

    header.pack_start(&brand_row, false, false, 0);
    header.pack_start(&stats_strip, false, false, 0);
    header.pack_start(&nav_row, false, false, 0);

    // Content stack.
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::None);
    stack.set_hhomogeneous(false);
    stack.set_vhomogeneous(false);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    // Tab 1: Overview.
    let overview_scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    overview_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    let overview_box = gtk::Box::new(gtk::Orientation::Vertical, 14);
    overview_box.set_border_width(16);

    let kpi_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    kpi_row.set_homogeneous(true);
    let high_pct = if total_sessions > 0 {
        (high_signal_count as f64 / total_sessions as f64) * 100.0
    } else {
        0.0
    };
    let (peak_day, peak_hour, peak_count) = state.borrow().peak_heatmap_cell;

    kpi_row.pack_start(
        &build_kpi_card(
            "Total Messages",
            &format_count(analytics_snapshot.total_messages),
            &format!(
                "{} sys | {} links | {} media | {} deleted",
                format_count(analytics_snapshot.total_system_messages),
                format_count(analytics_snapshot.link_count),
                format_count(analytics_snapshot.media_omitted_count),
                format_count(analytics_snapshot.deleted_count),
            ),
        ),
        true,
        true,
        0,
    );
    kpi_row.pack_start(
        &build_kpi_card(
            "Sessions",
            &format_count(total_sessions as u64),
            &format!(
                "{} high-signal ({high_pct:.1}%) | Core {total_core_ms:.2} ms",
                format_count(high_signal_count as u64),
            ),
        ),
        true,
        true,
        0,
    );
    kpi_row.pack_start(
        &build_kpi_card(
            "Participants",
            &format_count(analytics_snapshot.unique_members as u64),
            &format!(
                "{} active days across {} daily buckets",
                analytics_snapshot.active_days,
                analytics_snapshot.daily_counts.len(),
            ),
        ),
        true,
        true,
        0,
    );
    kpi_row.pack_start(
        &build_kpi_card(
            "Peak Hour",
            &format!("{} {:02}:00 UTC", DAY_LABELS[peak_day], peak_hour),
            &format!("Peak {} msgs/hr", format_count(peak_count as u64)),
        ),
        true,
        true,
        0,
    );

    let lower_row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let members_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    members_card.style_context().add_class("yap-card");
    members_card.set_size_request(390, -1);

    let members_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let members_title = gtk::Label::new(Some("Top 10 Participants"));
    members_title.style_context().add_class("yap-section-title");
    let members_meta = gtk::Label::new(Some(&format!(
        "Showing {} of {}",
        analytics_snapshot.messages_per_member.len().min(10),
        analytics_snapshot.unique_members
    )));
    members_meta.style_context().add_class("yap-muted");
    members_header.pack_start(&members_title, false, false, 0);
    members_header.pack_end(&members_meta, false, false, 0);

    let bars_area = gtk::DrawingArea::new();
    bars_area.set_size_request(360, 340);
    bars_area.set_vexpand(true);
    {
        let st_draw = state.clone();
        bars_area.connect_draw(move |area, cr| {
            let st = st_draw.borrow();
            draw_participants_chart(area, cr, &st);
            glib::Propagation::Proceed
        });
    }
    members_card.pack_start(&members_header, false, false, 0);
    members_card.pack_start(&bars_area, true, true, 0);

    let heatmap_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    heatmap_card.style_context().add_class("yap-card");
    heatmap_card.set_hexpand(true);

    let heatmap_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let heatmap_title = gtk::Label::new(Some("Activity Heatmap (UTC Day x Hour)"));
    heatmap_title.style_context().add_class("yap-section-title");
    let heatmap_callout = gtk::Label::new(Some(&state.borrow().heatmap_callout_text()));
    heatmap_callout.style_context().add_class("yap-muted");
    heatmap_callout.set_xalign(1.0);
    heatmap_callout.set_ellipsize(pango::EllipsizeMode::End);
    heatmap_header.pack_start(&heatmap_title, false, false, 0);
    heatmap_header.pack_end(&heatmap_callout, false, false, 0);

    let heatmap_area = gtk::DrawingArea::new();
    heatmap_area.set_size_request(620, 290);
    heatmap_area.set_hexpand(true);
    heatmap_area.set_vexpand(true);
    heatmap_area.add_events(gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::LEAVE_NOTIFY_MASK);
    {
        let st_draw = state.clone();
        heatmap_area.connect_draw(move |area, cr| {
            let st = st_draw.borrow();
            draw_heatmap_grid(area, cr, &st);
            glib::Propagation::Proceed
        });
    }
    {
        let st_motion = state.clone();
        let callout_lbl = heatmap_callout.clone();
        heatmap_area.connect_motion_notify_event(move |area, event| {
            let (px, py) = event.position();
            let w = area.allocated_width() as f64;
            let h = area.allocated_height() as f64;
            let hit = heatmap_cell_at_point(px, py, w, h);
            let (changed, text) = {
                let mut st = st_motion.borrow_mut();
                let next = hit.map(|(day, hour)| (day, hour, st.workload.analytics.heatmap[day][hour]));
                let changed = st.hovered_heatmap != next;
                st.hovered_heatmap = next;
                (changed, st.heatmap_callout_text())
            };
            if changed {
                callout_lbl.set_text(&text);
                area.queue_draw();
            }
            glib::Propagation::Proceed
        });
    }
    {
        let st_leave = state.clone();
        let callout_lbl = heatmap_callout.clone();
        heatmap_area.connect_leave_notify_event(move |area, _event| {
            let (changed, text) = {
                let mut st = st_leave.borrow_mut();
                let changed = st.hovered_heatmap.take().is_some();
                (changed, st.heatmap_callout_text())
            };
            if changed {
                callout_lbl.set_text(&text);
                area.queue_draw();
            }
            glib::Propagation::Proceed
        });
    }

    let legend_area = gtk::DrawingArea::new();
    legend_area.set_size_request(-1, 22);
    {
        let max_cell = analytics_snapshot.max_heatmap_cell;
        legend_area.connect_draw(move |area, cr| {
            draw_heatmap_legend(area, cr, max_cell);
            glib::Propagation::Proceed
        });
    }

    heatmap_card.pack_start(&heatmap_header, false, false, 0);
    heatmap_card.pack_start(&heatmap_area, true, true, 0);
    heatmap_card.pack_start(&legend_area, false, false, 0);

    lower_row.pack_start(&members_card, false, false, 0);
    lower_row.pack_start(&heatmap_card, true, true, 0);

    overview_box.pack_start(&kpi_row, false, false, 0);
    overview_box.pack_start(&lower_row, true, true, 0);
    overview_scroll.add(&overview_box);
    stack.add_named(&overview_scroll, ActiveTab::Overview.stack_name());

    // Tab 2: Sessions (virtualized ListStore + TreeModelFilter + TreeView).
    let sessions_tab = gtk::Box::new(gtk::Orientation::Vertical, 12);
    sessions_tab.set_border_width(16);

    let sessions_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    sessions_card.style_context().add_class("yap-card");
    sessions_card.set_hexpand(true);
    sessions_card.set_vexpand(true);

    let sessions_toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let filter_all_btn = gtk::Button::with_label("All Sessions");
    filter_all_btn.style_context().add_class("yap-filter-active");
    let filter_high_btn = gtk::Button::with_label("High Signal Only");
    filter_high_btn.style_context().add_class("yap-btn");

    let sessions_count_label = gtk::Label::new(Some(&format!(
        "Showing {} of {} sessions",
        format_count(total_sessions as u64),
        format_count(total_sessions as u64)
    )));
    sessions_count_label.style_context().add_class("yap-muted");

    sessions_toolbar.pack_start(&filter_all_btn, false, false, 0);
    sessions_toolbar.pack_start(&filter_high_btn, false, false, 0);
    sessions_toolbar.pack_end(&sessions_count_label, false, false, 0);

    let list_store = gtk::ListStore::new(&[
        glib::Type::STRING, // 0: session/time
        glib::Type::STRING, // 1: signal badge text
        glib::Type::STRING, // 2: messages/duration/score
        glib::Type::STRING, // 3: participants
        glib::Type::STRING, // 4: preview
        glib::Type::BOOL,   // 5: is_high_signal
        glib::Type::STRING, // 6: signal fg
        glib::Type::STRING, // 7: signal bg
        glib::Type::I32,    // 8: signal weight
    ]);
    populate_sessions_store(&list_store, &state.borrow().workload.sessions);

    let high_signal_filter_flag = Rc::new(Cell::new(false));
    let filter_model = gtk::TreeModelFilter::new(&list_store, None);
    {
        let flag = high_signal_filter_flag.clone();
        filter_model.set_visible_func(move |model, iter| {
            if !flag.get() {
                return true;
            }
            model
                .value(iter, COL_IS_HIGH_SIGNAL as i32)
                .get::<bool>()
                .unwrap_or(false)
        });
    }

    let tree_view = gtk::TreeView::with_model(&filter_model);
    tree_view.style_context().add_class("yap-treeview");
    tree_view.set_fixed_height_mode(true);
    tree_view.set_headers_visible(true);
    tree_view.set_enable_search(false);
    tree_view.set_hexpand(true);
    tree_view.set_vexpand(true);

    add_fixed_text_column(&tree_view, "Session / UTC Time", COL_SESSION_TIME as i32, 250, false, None, None, None);
    add_fixed_text_column(
        &tree_view,
        "Signal",
        COL_SIGNAL_TEXT as i32,
        112,
        false,
        Some(COL_SIGNAL_FG as i32),
        Some(COL_SIGNAL_BG as i32),
        Some(COL_SIGNAL_WEIGHT as i32),
    );
    add_fixed_text_column(&tree_view, "Volume / Score", COL_MESSAGES as i32, 215, false, None, None, None);
    add_fixed_text_column(&tree_view, "Participants", COL_PARTICIPANTS as i32, 235, false, None, None, None);
    add_fixed_text_column(&tree_view, "Preview", COL_PREVIEW as i32, 400, true, None, None, None);

    let sessions_scrolled = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    sessions_scrolled.style_context().add_class("yap-list-frame");
    sessions_scrolled.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    sessions_scrolled.set_hexpand(true);
    sessions_scrolled.set_vexpand(true);
    sessions_scrolled.add(&tree_view);

    sessions_card.pack_start(&sessions_toolbar, false, false, 0);
    sessions_card.pack_start(&sessions_scrolled, true, true, 0);
    sessions_tab.pack_start(&sessions_card, true, true, 0);
    stack.add_named(&sessions_tab, ActiveTab::Sessions.stack_name());

    // Tab 3: Comic Canvas (2x2 Grid of DrawingArea stages).
    let comic_scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    comic_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    let comic_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
    comic_box.set_border_width(16);

    let comic_toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let comic_title_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let comic_title = gtk::Label::new(Some("4-Panel Storyboard Canvas"));
    comic_title.style_context().add_class("yap-section-title");
    comic_title.set_xalign(0.0);
    let comic_sub = gtk::Label::new(Some(
        "Drag any speech bubble within its panel frame to adjust layout.",
    ));
    comic_sub.style_context().add_class("yap-muted");
    comic_sub.set_xalign(0.0);
    comic_title_box.pack_start(&comic_title, false, false, 0);
    comic_title_box.pack_start(&comic_sub, false, false, 0);

    let reset_layout_btn = gtk::Button::with_label("Reset Layout");
    reset_layout_btn.style_context().add_class("yap-btn");

    comic_toolbar.pack_start(&comic_title_box, false, false, 0);
    comic_toolbar.pack_end(&reset_layout_btn, false, false, 0);

    let comic_grid = gtk::Grid::new();
    comic_grid.set_row_homogeneous(true);
    comic_grid.set_column_homogeneous(true);
    comic_grid.set_row_spacing(12);
    comic_grid.set_column_spacing(12);
    comic_grid.set_hexpand(true);
    comic_grid.set_vexpand(true);

    let mut panel_areas = Vec::with_capacity(4);
    let panels_snapshot = state.borrow().panels.clone();
    for (idx, panel) in panels_snapshot.iter().enumerate() {
        let panel_id = panel.panel_id;
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.style_context().add_class("yap-panel-card");
        card.set_hexpand(true);
        card.set_vexpand(true);

        let p_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        p_header.style_context().add_class("yap-panel-header");
        let p_title = gtk::Label::new(Some(&format!("Panel {}: {}", panel.panel_id, panel.title)));
        p_title.style_context().add_class("yap-section-title");
        let p_count = gtk::Label::new(Some(&format!("{} bubbles", panel.bubbles.len())));
        p_count.style_context().add_class("yap-muted");
        p_header.pack_start(&p_title, false, false, 0);
        p_header.pack_end(&p_count, false, false, 0);

        let stage = gtk::DrawingArea::new();
        stage.set_size_request(460, DEFAULT_STAGE_HEIGHT as i32);
        stage.set_hexpand(true);
        stage.set_vexpand(true);
        stage.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::POINTER_MOTION_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK,
        );

        {
            let st_draw = state.clone();
            stage.connect_draw(move |area, cr| {
                let w = area.allocated_width() as f32;
                let h = area.allocated_height() as f32;
                let st = st_draw.borrow();
                if w > 20.0 && h > 20.0 {
                    st.panel_stage_sizes.borrow_mut().insert(panel_id, (w, h));
                }
                if let Some(p) = st.panels.iter().find(|p| p.panel_id == panel_id) {
                    draw_comic_panel_stage(area, cr, p, st.drag_state.as_ref());
                }
                glib::Propagation::Proceed
            });
        }
        {
            let st_press = state.clone();
            stage.connect_button_press_event(move |area, event| {
                if event.button() != 1 {
                    return glib::Propagation::Proceed;
                }
                let (px, py) = event.position();
                let (px, py) = (px as f32, py as f32);
                let hit_id = {
                    let st = st_press.borrow();
                    st.panels
                        .iter()
                        .find(|p| p.panel_id == panel_id)
                        .and_then(|p| hit_test_bubble(&p.bubbles, px, py))
                };
                if let Some(bubble_id) = hit_id {
                    let began = st_press
                        .borrow_mut()
                        .begin_bubble_drag(panel_id, &bubble_id, px, py);
                    if began {
                        area.queue_draw();
                        return glib::Propagation::Stop;
                    }
                }
                glib::Propagation::Proceed
            });
        }
        {
            let st_motion = state.clone();
            stage.connect_motion_notify_event(move |area, event| {
                let (px, py) = event.position();
                let moved = {
                    let mut st = st_motion.borrow_mut();
                    if st
                        .drag_state
                        .as_ref()
                        .is_some_and(|d| d.panel_id == panel_id)
                    {
                        st.move_bubble_drag(px as f32, py as f32)
                    } else {
                        false
                    }
                };
                if moved {
                    area.queue_draw();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        {
            let st_release = state.clone();
            stage.connect_button_release_event(move |area, event| {
                if event.button() != 1 {
                    return glib::Propagation::Proceed;
                }
                let ended = {
                    let mut st = st_release.borrow_mut();
                    if st
                        .drag_state
                        .as_ref()
                        .is_some_and(|d| d.panel_id == panel_id)
                    {
                        st.end_bubble_drag()
                    } else {
                        false
                    }
                };
                if ended {
                    area.queue_draw();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }

        let p_footer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        p_footer.style_context().add_class("yap-panel-footer");
        let note_lbl = gtk::Label::new(Some(&panel.scene_note));
        note_lbl.set_xalign(0.0);
        note_lbl.set_ellipsize(pango::EllipsizeMode::End);
        p_footer.pack_start(&note_lbl, true, true, 0);

        card.pack_start(&p_header, false, false, 0);
        card.pack_start(&stage, true, true, 0);
        card.pack_start(&p_footer, false, false, 0);

        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        comic_grid.attach(&card, col, row, 1, 1);
        panel_areas.push(stage);
    }

    comic_box.pack_start(&comic_toolbar, false, false, 0);
    comic_box.pack_start(&comic_grid, true, true, 0);
    comic_scroll.add(&comic_box);
    stack.add_named(&comic_scroll, ActiveTab::Comic.stack_name());

    root.pack_start(&header, false, false, 0);
    root.pack_start(&stack, true, true, 0);
    window.add(&root);

    let ui = UiHandles {
        state: state.clone(),
        stack: stack.clone(),
        tab_buttons: [
            (ActiveTab::Overview, btn_overview.clone()),
            (ActiveTab::Sessions, btn_sessions.clone()),
            (ActiveTab::Comic, btn_comic.clone()),
        ],
        summary_badge,
        rss_pill_val,
        startup_pill_val,
        heatmap_callout,
        heatmap_area,
        filter_all_btn: filter_all_btn.clone(),
        filter_high_btn: filter_high_btn.clone(),
        sessions_count_label,
        high_signal_filter_flag,
        filter_model,
        sessions_scrolled,
        tree_view,
        panel_areas: panel_areas.clone(),
        bench_button: bench_btn.clone(),
        bench_runner: Rc::new(RefCell::new(None)),
    };

    // Wire interactive tab switching.
    for (tab, btn) in &ui.tab_buttons {
        let target_tab = *tab;
        let handles = ui.clone();
        btn.connect_clicked(move |_| {
            handles.state.borrow_mut().set_tab(target_tab);
            handles.stack.set_visible_child_name(target_tab.stack_name());
            handles.sync_tab_buttons(target_tab);
        });
    }

    // Wire Sessions filter buttons.
    {
        let handles = ui.clone();
        filter_all_btn.connect_clicked(move |_| {
            let (visible, total) = {
                let mut st = handles.state.borrow_mut();
                st.set_high_signal_only(false);
                (st.visible_session_count(), st.workload.sessions.len())
            };
            handles.sync_session_filter_ui(false, visible, total);
            handles.scroll_sessions_to_progress(0.0);
        });
    }
    {
        let handles = ui.clone();
        filter_high_btn.connect_clicked(move |_| {
            let (visible, total) = {
                let mut st = handles.state.borrow_mut();
                st.set_high_signal_only(true);
                (st.visible_session_count(), st.workload.sessions.len())
            };
            handles.sync_session_filter_ui(true, visible, total);
            handles.scroll_sessions_to_progress(0.0);
        });
    }

    // Wire Reset Layout button.
    {
        let handles = ui.clone();
        reset_layout_btn.connect_clicked(move |_| {
            handles.state.borrow_mut().reset_bubble_layout();
            for area in &handles.panel_areas {
                area.queue_draw();
            }
        });
    }

    // Wire Refresh RSS button.
    {
        let handles = ui.clone();
        refresh_rss_btn.connect_clicked(move |_| {
            handles.refresh_rss_ui();
        });
    }

    // Wire Run 120-Frame Bench button.
    {
        let handles = ui.clone();
        let win_weak = window.downgrade();
        let app_weak = app.downgrade();
        bench_btn.connect_clicked(move |_| {
            if let (Some(win), Some(app_ref)) = (win_weak.upgrade(), app_weak.upgrade()) {
                handles.start_benchmark(&win, &app_ref, process_start, false);
            }
        });
    }

    window.show_all();
    let startup_to_ready_ms = elapsed_ms(process_start);
    {
        let mut st = ui.state.borrow_mut();
        st.startup_to_ready_ms = startup_to_ready_ms;
        if let Some(rss) = read_vm_rss_kb() {
            st.live_rss_kb = rss;
        }
    }
    ui.startup_pill_val
        .set_text(&format!("{startup_to_ready_ms:.2} ms"));
    ui.refresh_rss_ui();

    if auto_bench {
        ui.start_benchmark(&window, app, process_start, true);
    }
}

fn main() -> glib::ExitCode {
    let process_start = Instant::now();
    let auto_bench = parse_run_mode_from(
        std::env::args().skip(1),
        env_flag_enabled("YAPBOOK_BENCH_AUTO_EXIT"),
    ) == RunMode::WindowedBench;

    let idle_rss_kb = read_vm_rss_kb().unwrap_or(0);
    let t_load = Instant::now();
    let workload =
        load_benchmark_workload(None).expect("failed to load yapbook benchmark workload");
    let workload_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    let loaded_rss_kb = read_vm_rss_kb().unwrap_or(idle_rss_kb);

    let app = gtk::Application::new(
        Some("com.yapbook.NativeBench"),
        gio::ApplicationFlags::NON_UNIQUE,
    );

    let workload_slot = Rc::new(RefCell::new(Some(workload)));
    app.connect_activate(move |app| {
        if let Some(loaded_workload) = workload_slot.borrow_mut().take() {
            build_and_run_ui(
                app,
                loaded_workload,
                idle_rss_kb,
                loaded_rss_kb,
                workload_load_ms,
                process_start,
                auto_bench,
            );
        } else if let Some(win) = app.active_window() {
            win.present();
        }
    });

    // Pass empty argv to GApplication so custom flags like --bench are never rejected.
    app.run_with_args::<&str>(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_test_state() -> YapbookState {
        let workload =
            load_benchmark_workload(None).expect("load yapbook benchmark workload");
        let load_ms = workload.total_core_ms;
        YapbookState::new(workload, 10_000, 20_000, 12.5, load_ms)
    }

    #[test]
    fn test_workload_loading_and_bench_result_schema() {
        let state = load_test_state();
        assert!(state.workload.analytics.total_messages > 100_000);
        assert!(state.workload.sessions.len() > 1_000);
        assert!(state.high_signal_count > 0);
        assert!(state.high_signal_count < state.workload.sessions.len());
        assert_eq!(state.panels.len(), 4);
        assert_eq!(state.workload.analytics.heatmap.len(), 7);
        assert_eq!(state.workload.analytics.heatmap[0].len(), 24);

        let result = state.build_bench_result(
            "windowed",
            18.4,
            &[16.5, 16.7, 16.8],
            "gtk=3.24; backend=wayland".to_string(),
        );
        assert_eq!(result.framework, "Native Shell (GTK3)");
        assert_eq!(result.frame_count, 3);
        assert!((result.workload_load_ms - state.workload_load_ms).abs() < 1e-6);

        let json = serde_json::to_string(&result).expect("serialize bench result");
        assert!(json.contains("\"framework\":\"Native Shell (GTK3)\""));
        assert!(json.contains("\"startupToReadyMs\""));
        assert!(json.contains("\"firstFrameMs\""));
        assert!(json.contains("\"workloadLoadMs\""));
        assert!(json.contains("\"parseMs\""));
        assert!(json.contains("\"analyticsMs\""));
        assert!(json.contains("\"sessionizeMs\""));
        assert!(json.contains("\"totalCoreMs\""));
        assert!(json.contains("\"effectiveFps\""));
        assert!(json.contains("\"postBenchRssKb\""));
        assert!(json.contains("\"vmRssMb\""));
    }

    #[test]
    fn test_bench_sequence_tab_filter_and_bubble_transitions() {
        let mut state = load_test_state();
        let total = state.visible_session_count();
        assert_eq!(total, state.workload.sessions.len());

        // Frames 0..=29: Overview heatmap hover
        let act0 = state.apply_bench_frame(5);
        assert_eq!(act0.tab, ActiveTab::Overview);
        assert!(act0.redraw_overview);
        assert!(!act0.filter_changed);
        assert_eq!(
            state.hovered_heatmap.map(|(d, h, _)| (d, h)),
            Some((5 % 7, (5 * 5) % 24))
        );

        // Frame 30: Switch to Sessions, All
        let act30 = state.apply_bench_frame(30);
        assert_eq!(act30.tab, ActiveTab::Sessions);
        assert!(!state.high_signal_only);
        assert_eq!(act30.scroll_progress, Some(0.0));

        // Frame 35: Toggle High Signal Only
        let act35 = state.apply_bench_frame(35);
        assert_eq!(act35.tab, ActiveTab::Sessions);
        assert!(act35.filter_changed);
        assert!(state.high_signal_only);
        assert_eq!(state.visible_session_count(), state.high_signal_count);
        for ix in 0..state.visible_session_count() {
            let sess = state.session_at(ix).expect("valid filtered index");
            assert!(sess.is_high_signal);
        }

        // Frame 42: Toggle back to All Sessions
        let act42 = state.apply_bench_frame(42);
        assert_eq!(act42.tab, ActiveTab::Sessions);
        assert!(act42.filter_changed);
        assert!(!state.high_signal_only);
        assert_eq!(state.visible_session_count(), total);

        // Frame 74: End of Sessions scroll
        let act74 = state.apply_bench_frame(74);
        assert_eq!(act74.tab, ActiveTab::Sessions);
        assert_eq!(act74.scroll_progress, Some(1.0));

        // Frames 75..=119: Comic Canvas drag of p1-b1 while p2-b1 stays fixed
        let initial_p1_b1 = (state.panels[0].bubbles[0].x, state.panels[0].bubbles[0].y);
        let initial_p2_b1 = (state.panels[1].bubbles[0].x, state.panels[1].bubbles[0].y);
        let act90 = state.apply_bench_frame(90);
        assert_eq!(act90.tab, ActiveTab::Comic);
        assert!(act90.redraw_comic);
        assert_ne!(
            (state.panels[0].bubbles[0].x, state.panels[0].bubbles[0].y),
            initial_p1_b1
        );
        assert_eq!(
            (state.panels[1].bubbles[0].x, state.panels[1].bubbles[0].y),
            initial_p2_b1
        );
    }

    #[test]
    fn test_bubble_hit_testing_drag_and_clamping() {
        let mut state = load_test_state();
        let panel = state.panels[0].clone();
        let bubble = panel.bubbles[0].clone();
        state
            .panel_stage_sizes
            .borrow_mut()
            .insert(panel.panel_id, (500.0, 260.0));

        // Hit-test inside bubble bounds and outside bounds.
        assert_eq!(
            hit_test_bubble(&panel.bubbles, bubble.x + 5.0, bubble.y + 5.0).as_deref(),
            Some(bubble.id.as_str())
        );
        assert_eq!(hit_test_bubble(&panel.bubbles, 1.0, 1.0), None);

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
    fn test_heatmap_geometry_hit_test_and_peak_calculation() {
        let width = 760.0;
        let height = 300.0;
        let geom = compute_heatmap_geometry(width, height);
        assert_eq!(geom.rows, 7);
        assert_eq!(geom.cols, 24);

        let (rx, ry, rw, rh) = heatmap_cell_rect(&geom, 3, 14);
        assert_eq!(
            heatmap_cell_at_point(rx + rw * 0.5, ry + rh * 0.5, width, height),
            Some((3, 14))
        );
        assert_eq!(heatmap_cell_at_point(4.0, 4.0, width, height), None);

        let mut grid = [[0u32; 24]; 7];
        grid[2][9] = 17;
        grid[5][21] = 88;
        assert_eq!(find_peak_heatmap_cell(&grid), (5, 21, 88));

        assert_eq!(heatmap_cell_rgba(0, 88), (241.0 / 255.0, 236.0 / 255.0, 226.0 / 255.0, 1.0));
        let (_, _, _, max_alpha) = heatmap_cell_rgba(88, 88);
        assert!((max_alpha - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_sanitize_no_emojis_and_formatting() {
        assert_eq!(
            sanitize_no_emojis("Hello \u{1F600}\u{2728}\nworld", 30, "fallback"),
            "Hello world"
        );
        assert_eq!(
            sanitize_no_emojis("\u{1F680}\u{1F525}", 30, "fallback"),
            "fallback"
        );
        assert_eq!(
            sanitize_no_emojis("Long message that exceeds limit", 14, "fallback"),
            "Long messag..."
        );
        assert_eq!(format_count(1_234_567), "1,234,567");
        assert_eq!(format_utc_timestamp(1_728_291_600), "2024-10-07 09:00 UTC");
    }

    #[test]
    fn test_vm_rss_parsing_frame_stats_and_cli_mode() {
        let sample = "Name:\tyapbook-native\nVmRSS:\t  42180 kB\nThreads:\t2\n";
        assert_eq!(parse_vm_rss_kb(sample), Some(42_180));
        assert!(read_vm_rss_kb().is_some_and(|kb| kb > 0));

        let deltas = vec![10.0, 12.0, 14.0, 16.0, 20.0];
        let stats = compute_frame_stats(&deltas);
        assert!((stats.avg_frame_ms - 14.4).abs() < 1e-6);
        assert!((stats.max_frame_ms - 20.0).abs() < 1e-6);
        assert!(stats.p95_frame_ms >= 16.0 && stats.p95_frame_ms <= 20.0);
        assert!((stats.effective_fps - (1000.0 / 14.4)).abs() < 1e-6);

        assert_eq!(
            parse_run_mode_from(["--bench"], false),
            RunMode::WindowedBench
        );
        assert_eq!(
            parse_run_mode_from::<[&str; 0], &str>([], true),
            RunMode::WindowedBench
        );
        assert_eq!(
            parse_run_mode_from::<[&str; 0], &str>([], false),
            RunMode::Interactive
        );

        let t0 = Instant::now();
        assert_eq!(compute_tick_delta_ms(None, 10_000, None, t0), None);
        assert_eq!(
            compute_tick_delta_ms(Some(1_000_000), 1_016_667, Some(t0), t0),
            Some(16.667)
        );
    }

    #[test]
    fn test_bar_ratios_participants_summary_and_panel_sanitization() {
        let members = vec![
            MemberCount {
                name: "Alice".to_string(),
                count: 100,
            },
            MemberCount {
                name: "Bob".to_string(),
                count: 1,
            },
        ];
        let ratios = compute_bar_ratios(&members, 200);
        assert_eq!(ratios.len(), 2);
        assert!((ratios[0].0 - 1.0).abs() < 1e-6);
        assert!((ratios[0].1 - 50.0).abs() < 1e-6);
        // Very small share clamps to minimum visible bar ratio 0.02.
        assert!((ratios[1].0 - 0.02).abs() < 1e-6);

        let five = vec![
            "A".to_string(),
            "B".to_string(),
            "C".to_string(),
            "D".to_string(),
            "E".to_string(),
        ];
        assert_eq!(format_participants_summary(&five), "A, B, C (+2)");

        let dirty = vec![ComicPanelSpec {
            panel_id: 1,
            title: "Panel \u{1F600}".to_string(),
            scene_note: "Note \u{2728}".to_string(),
            bg_hex: 0xf4efe6,
            bubbles: vec![SpeechBubbleSpec {
                id: "b1".to_string(),
                speaker: "Host \u{1F680}".to_string(),
                text: "Line\nbreak \u{1F525}".to_string(),
                x: 10.0,
                y: 10.0,
                width: 120.0,
                height: 60.0,
                style: "speech".to_string(),
            }],
        }];
        let clean = sanitize_panels(&dirty);
        assert_eq!(clean[0].title, "Panel");
        assert_eq!(clean[0].scene_note, "Note");
        assert_eq!(clean[0].bubbles[0].speaker, "Host");
        assert_eq!(clean[0].bubbles[0].text, "Line break");
    }
}
