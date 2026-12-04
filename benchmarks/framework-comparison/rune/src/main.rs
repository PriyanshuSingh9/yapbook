#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::cell::RefCell;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rune::color::srgb_decode;
use rune::tok::TextStyle;
use rune::{
    Align, App, AppSpec, Color, Cursor, Cx, Drag, El, Env, FrameOutcome, GridTrack, GrowthSpec,
    LiveText, Phase, Runtime, ScrollSpec, Tx, col, el, memo, row, text,
};
use serde::Serialize;
use yapbook_core::{
    BenchmarkWorkload, ComicPanelSpec, SessionSummary, SpeechBubbleSpec, load_benchmark_workload,
};

const WINDOW_SIZE: (f32, f32) = (1280.0, 840.0);
const MIN_WINDOW_SIZE: (f32, f32) = (900.0, 640.0);
const BENCH_FRAMES: usize = 120;
const SESSION_ROW_HEIGHT: f32 = 88.0;
const PANEL_STAGE_HEIGHT: f32 = 268.0;
const DEFAULT_STAGE_SIZE: [f32; 2] = [590.0, PANEL_STAGE_HEIGHT];
const BUBBLE_PAD: f32 = 8.0;

const DAY_LABELS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const HOVER_TINT: Color = Color { r: 0.08, g: 0.05, b: 0.02, a: 0.06 };
const PRESS_TINT: Color = Color { r: 0.08, g: 0.05, b: 0.02, a: 0.12 };

const FONT_TITLE: TextStyle = TextStyle::new(18.0, 700.0);
const FONT_SECTION: TextStyle = TextStyle::new(14.0, 600.0);
const FONT_METRIC: TextStyle = TextStyle::new(22.0, 700.0).features("'tnum' 1");
const FONT_BODY: TextStyle = TextStyle::new(13.0, 400.0);
const FONT_LABEL: TextStyle = TextStyle::new(12.0, 500.0);
const FONT_MONO: TextStyle = TextStyle::new(11.5, 500.0).mono().features("'tnum' 1");
const FONT_SMALL: TextStyle = TextStyle::new(11.0, 500.0);

#[derive(Clone, Copy)]
struct Palette {
    bg: Color,
    surface: Color,
    surface_muted: Color,
    border: Color,
    border_strong: Color,
    ink: Color,
    ink_muted: Color,
    accent: Color,
    accent_soft: Color,
    signal_bg: Color,
    signal_fg: Color,
    std_bg: Color,
    std_fg: Color,
}

impl Palette {
    fn editorial() -> Self {
        Self {
            bg: rgb(0xF7F4EE, 1.0),
            surface: rgb(0xFFFFFF, 1.0),
            surface_muted: rgb(0xEFEAE0, 1.0),
            border: rgb(0xDFD8CC, 1.0),
            border_strong: rgb(0xC8BEB0, 1.0),
            ink: rgb(0x1F1B16, 1.0),
            ink_muted: rgb(0x635B51, 1.0),
            accent: rgb(0xB84422, 1.0),
            accent_soft: rgb(0xF5E2DA, 1.0),
            signal_bg: rgb(0xE3F2E8, 1.0),
            signal_fg: rgb(0x1C6B3A, 1.0),
            std_bg: rgb(0xEDE8DF, 1.0),
            std_fg: rgb(0x5F574D, 1.0),
        }
    }
}

fn rgb(hex: u32, a: f32) -> Color {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    Color {
        r: srgb_decode(r),
        g: srgb_decode(g),
        b: srgb_decode(b),
        a,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Overview,
    Sessions,
    Comic,
}

#[derive(Clone, Copy, Debug, Default)]
struct FrameTimingStats {
    avg_frame_ms: f64,
    p95_frame_ms: f64,
    max_frame_ms: f64,
    effective_fps: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LiveBenchResult {
    framework: &'static str,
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
    avg_update_ms: f64,
    avg_encode_ms: f64,
    avg_work_ms: f64,
    idle_rss_kb: u64,
    loaded_rss_kb: u64,
    post_bench_rss_kb: u64,
    vm_rss_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HeadlessBenchResult {
    framework: &'static str,
    source_label: String,
    workload_load_ms: f64,
    headless_first_frame_ms: f64,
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
    idle_rss_kb: u64,
    loaded_rss_kb: u64,
    post_bench_rss_kb: u64,
    vm_rss_mb: f64,
}

struct LiveBenchRecorder {
    process_start: Instant,
    workload_load_ms: f64,
    idle_rss_kb: u64,
    loaded_rss_kb: u64,
    ready_ms: Option<f64>,
    first_frame_ms: Option<f64>,
    prev_drawn_at: Option<rune::time::Instant>,
    frame_deltas_ms: Vec<f64>,
    update_ms: Vec<f64>,
    encode_ms: Vec<f64>,
    emitted: bool,
}

impl LiveBenchRecorder {
    fn new(process_start: Instant, workload_load_ms: f64, idle_rss_kb: u64, loaded_rss_kb: u64) -> Self {
        Self {
            process_start,
            workload_load_ms,
            idle_rss_kb,
            loaded_rss_kb,
            ready_ms: None,
            first_frame_ms: None,
            prev_drawn_at: None,
            frame_deltas_ms: Vec::with_capacity(BENCH_FRAMES),
            update_ms: Vec::with_capacity(BENCH_FRAMES),
            encode_ms: Vec::with_capacity(BENCH_FRAMES),
            emitted: false,
        }
    }

    fn record_drawn(&mut self, at: rune::time::Instant, update_ms: Option<f64>, encode_ms: Option<f64>) {
        if self.first_frame_ms.is_none() {
            self.first_frame_ms = Some(self.process_start.elapsed().as_secs_f64() * 1000.0);
            self.prev_drawn_at = Some(at);
            return;
        }
        if self.frame_deltas_ms.len() >= BENCH_FRAMES {
            return;
        }
        if let Some(prev) = self.prev_drawn_at {
            let delta = at.saturating_duration_since(prev).as_secs_f64() * 1000.0;
            self.frame_deltas_ms.push(delta);
        }
        self.prev_drawn_at = Some(at);
        self.update_ms.push(update_ms.unwrap_or(0.0));
        self.encode_ms.push(encode_ms.unwrap_or(0.0));
    }

    fn is_complete(&self) -> bool {
        self.frame_deltas_ms.len() >= BENCH_FRAMES
    }

    fn drawn_count(&self) -> usize {
        self.frame_deltas_ms.len()
    }

    fn elapsed(&self) -> Duration {
        self.process_start.elapsed()
    }
}

thread_local! {
    static LIVE_BENCH: RefCell<Option<LiveBenchRecorder>> = const { RefCell::new(None) };
}

struct AppState {
    workload: BenchmarkWorkload,
    high_signal_count: usize,
    active_tab: Tab,
    high_signal_only: bool,
    filtered_indices: Vec<usize>,
    filter_version: u64,
    hovered_heatmap: Option<(usize, usize)>,
    heatmap_default_label: String,
    heatmap_readout: LiveText,
    panels: Vec<ComicPanelSpec>,
    panel_bounds: Vec<[f32; 2]>,
    dragging_bubble: Option<String>,
    rss_kb: u64,
    bench_active: bool,
    bench_step: usize,
}

impl AppState {
    fn new(workload: BenchmarkWorkload, initial_rss_kb: u64, bench_active: bool) -> Self {
        let high_signal_count = workload
            .sessions
            .iter()
            .filter(|s| s.is_high_signal)
            .count();
        let filtered_indices: Vec<usize> = (0..workload.sessions.len()).collect();
        let panels = workload.comic_panels.clone();
        let panel_bounds = vec![DEFAULT_STAGE_SIZE; panels.len()];
        let heatmap_default_label = format!(
            "Peak cell: {} msgs/hr",
            format_u64(workload.analytics.max_heatmap_cell as u64)
        );
        let heatmap_readout = LiveText::new(heatmap_default_label.clone());
        Self {
            workload,
            high_signal_count,
            active_tab: Tab::Overview,
            high_signal_only: false,
            filtered_indices,
            filter_version: 0,
            hovered_heatmap: None,
            heatmap_default_label,
            heatmap_readout,
            panels,
            panel_bounds,
            dragging_bubble: None,
            rss_kb: initial_rss_kb,
            bench_active,
            bench_step: 0,
        }
    }

    fn set_tab(&mut self, tab: Tab) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.dragging_bubble = None;
            self.refresh_rss();
        }
    }

    fn set_high_signal_only(&mut self, high_signal_only: bool) {
        if self.high_signal_only == high_signal_only {
            return;
        }
        self.high_signal_only = high_signal_only;
        self.filtered_indices.clear();
        for (idx, session) in self.workload.sessions.iter().enumerate() {
            if !high_signal_only || session.is_high_signal {
                self.filtered_indices.push(idx);
            }
        }
        self.filter_version = self.filter_version.wrapping_add(1);
    }

    fn bubble_at(&self, panel_idx: usize, bubble_idx: usize) -> Option<&SpeechBubbleSpec> {
        self.panels.get(panel_idx)?.bubbles.get(bubble_idx)
    }

    fn move_bubble_clamped(&mut self, panel_idx: usize, bubble_idx: usize, raw_x: f32, raw_y: f32) {
        let bounds = self
            .panel_bounds
            .get(panel_idx)
            .copied()
            .unwrap_or(DEFAULT_STAGE_SIZE);
        let Some(panel) = self.panels.get_mut(panel_idx) else {
            return;
        };
        let Some(bubble) = panel.bubbles.get_mut(bubble_idx) else {
            return;
        };
        let max_x = (bounds[0] - bubble.width - BUBBLE_PAD).max(BUBBLE_PAD);
        let max_y = (bounds[1] - bubble.height - BUBBLE_PAD).max(BUBBLE_PAD);
        bubble.x = raw_x.clamp(BUBBLE_PAD, max_x);
        bubble.y = raw_y.clamp(BUBBLE_PAD, max_y);
    }

    fn reset_bubbles(&mut self) {
        self.panels = self.workload.comic_panels.clone();
        self.dragging_bubble = None;
    }

    fn refresh_rss(&mut self) {
        if let Some(kb) = read_vm_rss_kb() {
            self.rss_kb = kb;
        }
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

fn format_u64(n: u64) -> String {
    let raw = n.to_string();
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(bytes.len() + bytes.len() / 3);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (bytes.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn format_utc_timestamp(epoch_secs: i64) -> String {
    if epoch_secs <= 0 {
        return "Unknown UTC".to_string();
    }
    let days = epoch_secs.div_euclid(86_400);
    let secs_of_day = epoch_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;

    // Howard Hinnant's civil-from-days algorithm in pure integer arithmetic.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02} UTC")
}

fn compute_frame_stats(samples_ms: &[f64]) -> FrameTimingStats {
    if samples_ms.is_empty() {
        return FrameTimingStats::default();
    }
    let sum: f64 = samples_ms.iter().copied().sum();
    let avg_frame_ms = sum / samples_ms.len() as f64;
    let mut sorted = samples_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let p95_idx = ((sorted.len() - 1) as f64 * 0.95).floor() as usize;
    let p95_frame_ms = sorted[p95_idx];
    let max_frame_ms = *sorted.last().unwrap_or(&0.0);
    let effective_fps = if avg_frame_ms > 0.0 {
        1000.0 / avg_frame_ms
    } else {
        0.0
    };
    FrameTimingStats {
        avg_frame_ms,
        p95_frame_ms,
        max_frame_ms,
        effective_fps,
    }
}

fn mean_ms(samples: &[f64]) -> f64 {
    if samples.is_empty() {
        0.0
    } else {
        samples.iter().copied().sum::<f64>() / samples.len() as f64
    }
}

fn heatmap_cell_color(count: u32, max_cell: u32, p: Palette) -> Color {
    if count == 0 || max_cell == 0 {
        return p.surface_muted;
    }
    let ratio = (count as f32 / max_cell as f32).clamp(0.0, 1.0);
    let low = rgb(0xF6D9CE, 1.0);
    low.mix_premul(p.accent, 0.15 + 0.85 * ratio)
}

fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let p = Palette::editorial();
    let body = match s.active_tab {
        Tab::Overview => overview_tab(s, p),
        Tab::Sessions => sessions_tab(s, p),
        Tab::Comic => comic_tab(s, p),
    };
    col()
        .key("root")
        .w_full()
        .h_full()
        .fill(p.bg)
        .child(top_bar(s, p))
        .child(body)
}

fn top_bar(s: &AppState, p: Palette) -> El {
    let w = &s.workload;
    let stats_line = format!(
        "{} | {} msgs | {} sessions ({} high-signal) | core {:.2} ms (parse {:.2}, analytics {:.2}, sessions {:.2}) | VmRSS {:.1} MB",
        w.source_label,
        format_u64(w.analytics.total_messages),
        format_u64(w.sessions.len() as u64),
        format_u64(s.high_signal_count as u64),
        w.total_core_ms,
        w.parse_ms,
        w.analytics_ms,
        w.sessionize_ms,
        s.rss_kb as f64 / 1024.0,
    );

    let tabs = row()
        .key("nav-tabs")
        .gap(8.0)
        .center_y()
        .child(tab_button(
            "tab-overview",
            "Overview & Heatmap",
            s.active_tab == Tab::Overview,
            Tab::Overview,
            p,
        ))
        .child(tab_button(
            "tab-sessions",
            "Sessions (1K+)",
            s.active_tab == Tab::Sessions,
            Tab::Sessions,
            p,
        ))
        .child(tab_button(
            "tab-comic",
            "Comic Canvas",
            s.active_tab == Tab::Comic,
            Tab::Comic,
            p,
        ));

    row()
        .key("top-bar")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(16.0)
        .justify_between()
        .center_y()
        .fill(p.surface)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            col()
                .gap(3.0)
                .shrink()
                .child(text("Yapbook Benchmark - Rune").font(FONT_TITLE).color(p.ink))
                .child(
                    text(stats_line)
                        .font(FONT_MONO)
                        .color(p.ink_muted)
                        .truncate(),
                ),
        )
        .child(tabs)
}

fn tab_button(key: &'static str, label: &'static str, active: bool, target: Tab, p: Palette) -> El {
    let fill = if active { p.accent } else { p.surface_muted };
    let text_color = if active { Color::WHITE } else { p.ink };
    let border_color = if active { p.accent } else { p.border_strong };

    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(34.0)
        .px(14.0)
        .center()
        .radius(8.0)
        .fill(fill)
        .border(1.0, border_color)
        .hover(HOVER_TINT)
        .press(PRESS_TINT)
        .cursor(Cursor::Pointer)
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
            tx.instant();
            s.set_tab(target);
        })
        .child(text(label).font(FONT_LABEL).color(text_color))
}

fn overview_tab(s: &AppState, p: Palette) -> El {
    let a = &s.workload.analytics;
    let total_sessions = s.workload.sessions.len();
    let high_pct = if total_sessions > 0 {
        (s.high_signal_count as f64 / total_sessions as f64) * 100.0
    } else {
        0.0
    };

    let cards = row()
        .key("summary-cards")
        .w_full()
        .gap(12.0)
        .child(metric_card(
            "card-messages",
            "Total Messages",
            format_u64(a.total_messages),
            format!(
                "{} sys | {} links | {} media | {} deleted",
                format_u64(a.total_system_messages),
                format_u64(a.link_count),
                format_u64(a.media_omitted_count),
                format_u64(a.deleted_count),
            ),
            p,
        ))
        .child(metric_card(
            "card-days",
            "Active Days",
            format_u64(a.active_days as u64),
            format!(
                "{} members across {} daily buckets",
                format_u64(a.unique_members as u64),
                format_u64(a.daily_counts.len() as u64),
            ),
            p,
        ))
        .child(metric_card(
            "card-sessions",
            "Sessions",
            format_u64(total_sessions as u64),
            format!("30m gap | Core {:.2} ms", s.workload.total_core_ms),
            p,
        ))
        .child(metric_card(
            "card-high-signal",
            "High-Signal Sessions",
            format_u64(s.high_signal_count as u64),
            format!("{high_pct:.1}% pass gate | Peak {} msgs/hr", a.max_heatmap_cell),
            p,
        ));

    let lower = row()
        .key("overview-panels")
        .w_full()
        .gap(14.0)
        .items_stretch()
        .child(members_panel(s, p))
        .child(heatmap_panel(s, p));

    col()
        .key("overview-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .key("overview-content")
                .w_full()
                .padding(16.0)
                .gap(14.0)
                .child(cards)
                .child(lower),
        )
}

fn metric_card(
    key: &'static str,
    title: &'static str,
    value: String,
    subtitle: String,
    p: Palette,
) -> El {
    col()
        .key(key)
        .grow(1.0)
        .shrink()
        .padding(14.0)
        .gap(6.0)
        .radius(10.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(text(title).font(FONT_LABEL).color(p.ink_muted))
        .child(text(value).font(FONT_METRIC).color(p.ink))
        .child(text(subtitle).font(FONT_SMALL).color(p.ink_muted).truncate())
}

fn members_panel(s: &AppState, p: Palette) -> El {
    let a = &s.workload.analytics;
    let top_members: Vec<_> = a.messages_per_member.iter().take(10).collect();
    let max_count = top_members.first().map_or(1, |m| m.count.max(1));
    let total_msgs = a.total_messages.max(1);

    let mut list = col().w_full().gap(10.0);
    for (idx, member) in top_members.iter().enumerate() {
        let bar_frac = (member.count as f32 / max_count as f32).clamp(0.02, 1.0);
        let share_pct = (member.count as f64 / total_msgs as f64) * 100.0;
        list = list.child(
            col()
                .key(format!("member-row-{idx}"))
                .w_full()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .gap(8.0)
                        .child(
                            text(format!("{}. {}", idx + 1, member.name))
                                .font(FONT_LABEL)
                                .color(p.ink)
                                .truncate(),
                        )
                        .child(
                            text(format!("{} ({share_pct:.1}%)", format_u64(member.count)))
                                .font(FONT_MONO)
                                .color(p.ink_muted),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .h(8.0)
                        .radius(4.0)
                        .fill(p.surface_muted)
                        .child(el().w_frac(bar_frac).h_full().radius(4.0).fill(p.accent)),
                ),
        );
    }

    col()
        .key("members-panel")
        .grow(1.0)
        .shrink()
        .padding(14.0)
        .gap(12.0)
        .radius(10.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(text("Top 10 Members").font(FONT_SECTION).color(p.ink))
                .child(
                    text(format!("{} of {} members", top_members.len(), a.unique_members))
                        .font(FONT_SMALL)
                        .color(p.ink_muted),
                ),
        )
        .child(list)
}

fn heatmap_panel(s: &AppState, p: Palette) -> El {
    let a = &s.workload.analytics;

    let mut tracks = Vec::with_capacity(25);
    tracks.push(GridTrack::fixed(38.0));
    for _ in 0..24 {
        tracks.push(GridTrack::new(16.0, 1.0));
    }

    let mut grid = el()
        .key("heatmap-grid")
        .w_full()
        .grid_columns(&tracks)
        .gaps(4.0, 4.0);

    grid = grid.child(el().h(18.0).grid_place(0, 1, 0, 1));
    for hour in 0..24 {
        grid = grid.child(
            row()
                .h(18.0)
                .center()
                .grid_place(hour + 1, 1, 0, 1)
                .child(
                    text(format!("{hour:02}"))
                        .font(FONT_SMALL)
                        .color(p.ink_muted)
                        .align(Align::Center),
                ),
        );
    }

    for (day_idx, day_label) in DAY_LABELS.iter().enumerate() {
        let grid_row = day_idx + 1;
        grid = grid.child(
            row()
                .h(26.0)
                .center_y()
                .grid_place(0, 1, grid_row, 1)
                .child(text(*day_label).font(FONT_LABEL).color(p.ink_muted)),
        );
        for hour in 0..24 {
            let count = a.heatmap[day_idx][hour];
            let fill = heatmap_cell_color(count, a.max_heatmap_cell, p);
            grid = grid.child(
                el()
                    .key(format!("hm-{day_idx}-{hour}"))
                    .h(26.0)
                    .radius(4.0)
                    .fill(fill)
                    .border(1.0, p.border)
                    .hover_border(p.ink)
                    .grid_place(hour + 1, 1, grid_row, 1)
                    .on_hover_change(move |st: &mut AppState, inside, tx: &mut Tx| {
                        tx.live_only();
                        if inside {
                            st.hovered_heatmap = Some((day_idx, hour));
                            st.heatmap_readout.set(format!(
                                "{} {:02}:00 UTC - {} msgs",
                                DAY_LABELS[day_idx],
                                hour,
                                format_u64(count as u64),
                            ));
                        } else if st.hovered_heatmap == Some((day_idx, hour)) {
                            st.hovered_heatmap = None;
                            st.heatmap_readout.set(st.heatmap_default_label.clone());
                        }
                    }),
            );
        }
    }

    let legend = row()
        .w_full()
        .justify_end()
        .center_y()
        .gap(6.0)
        .child(text("0 msgs").font(FONT_SMALL).color(p.ink_muted))
        .children((0..=4).map(|step| {
            let v = (a.max_heatmap_cell as f32 * (step as f32 / 4.0)).round() as u32;
            el().size(14.0, 14.0)
                .radius(3.0)
                .fill(heatmap_cell_color(v, a.max_heatmap_cell, p))
                .border(1.0, p.border)
        }))
        .child(
            text(format!("{} msgs/hr", format_u64(a.max_heatmap_cell as u64)))
                .font(FONT_SMALL)
                .color(p.ink_muted),
        );

    col()
        .key("heatmap-panel")
        .grow(1.7)
        .shrink()
        .padding(14.0)
        .gap(12.0)
        .radius(10.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text("Activity Heatmap (UTC Day x Hour)")
                        .font(FONT_SECTION)
                        .color(p.ink),
                )
                .child(
                    text(&s.heatmap_default_label)
                        .w(230.0)
                        .h(18.0)
                        .align(Align::End)
                        .truncate()
                        .font(FONT_MONO)
                        .color(p.ink_muted)
                        .live_text(&s.heatmap_readout),
                ),
        )
        .child(grid)
        .child(legend)
}

fn sessions_tab(s: &AppState, p: Palette) -> El {
    let total = s.workload.sessions.len();
    let visible_count = s.filtered_indices.len();

    let toolbar = row()
        .key("sessions-toolbar")
        .w_full()
        .px(14.0)
        .py(10.0)
        .justify_between()
        .center_y()
        .radius(10.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(filter_button("filter-all", "All", !s.high_signal_only, false, p))
                .child(filter_button(
                    "filter-high-signal",
                    "High Signal Only",
                    s.high_signal_only,
                    true,
                    p,
                )),
        )
        .child(
            text(format!(
                "Showing {} of {} sessions",
                format_u64(visible_count as u64),
                format_u64(total as u64),
            ))
            .font(FONT_MONO)
            .color(p.ink_muted),
        );

    let list_viewport = col()
        .key("sessions-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .key("sessions-rows")
                .w_full()
                .padding(10.0)
                .gap(8.0)
                .growth(GrowthSpec::default())
                .virtual_rows(
                    visible_count,
                    SESSION_ROW_HEIGHT,
                    |s: &AppState, i| {
                        let idx = s.filtered_indices[i];
                        Cow::Owned(format!("session-{}", s.workload.sessions[idx].id))
                    },
                    move |s: &AppState, i| {
                        let idx = s.filtered_indices[i];
                        let session = &s.workload.sessions[idx];
                        memo(format!("session-card-{}", session.id), (), || {
                            session_row_card(session, p)
                        })
                    },
                )
                .virtual_rows_version(s.filter_version)
                .virtual_row_heights(|_: &AppState, _| SESSION_ROW_HEIGHT)
                .virtual_row_heights_version(s.filter_version),
        );

    let list_frame = col()
        .key("sessions-frame")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(10.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .clip_rounded(10.0)
        .child(list_viewport);

    col()
        .key("sessions-tab")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(12.0)
        .child(toolbar)
        .child(list_frame)
}

fn filter_button(
    key: &'static str,
    label: &'static str,
    active: bool,
    target_high_signal: bool,
    p: Palette,
) -> El {
    let fill = if active { p.accent } else { p.surface_muted };
    let text_color = if active { Color::WHITE } else { p.ink };
    let border_color = if active { p.accent } else { p.border_strong };

    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(30.0)
        .px(12.0)
        .center()
        .radius(7.0)
        .fill(fill)
        .border(1.0, border_color)
        .hover(HOVER_TINT)
        .press(PRESS_TINT)
        .cursor(Cursor::Pointer)
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
            tx.instant();
            s.set_high_signal_only(target_high_signal);
            tx.scroll_to_instant("sessions-scroll", 0.0, 0.0);
        })
        .child(text(label).font(FONT_LABEL).color(text_color))
}

fn session_row_card(session: &SessionSummary, p: Palette) -> El {
    let badge_bg = if session.is_high_signal {
        p.signal_bg
    } else {
        p.std_bg
    };
    let badge_fg = if session.is_high_signal {
        p.signal_fg
    } else {
        p.std_fg
    };
    let badge_text = if session.is_high_signal {
        "High Signal"
    } else {
        "Standard"
    };

    let header = row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(10.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text(format!("Session #{}", session.id))
                        .font(FONT_SECTION)
                        .color(p.ink),
                )
                .child(
                    row()
                        .h(22.0)
                        .px(8.0)
                        .center()
                        .radius(11.0)
                        .fill(badge_bg)
                        .child(text(badge_text).font(FONT_SMALL).color(badge_fg)),
                )
                .child(
                    text(format_utc_timestamp(session.start_time))
                        .font(FONT_MONO)
                        .color(p.ink_muted),
                ),
        )
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(
                    text(format!("{} msgs", session.message_count))
                        .font(FONT_MONO)
                        .color(p.ink),
                )
                .child(
                    text(format!("{:.1} min", session.duration_mins))
                        .font(FONT_MONO)
                        .color(p.ink_muted),
                )
                .child(
                    text(format!("{} participants", session.participants.len()))
                        .font(FONT_MONO)
                        .color(p.ink_muted),
                )
                .child(
                    text(format!("Score {:.1}", session.richness_score))
                        .font(FONT_MONO)
                        .color(p.accent),
                ),
        );

    col()
        .w_full()
        .h(SESSION_ROW_HEIGHT)
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .radius(8.0)
        .fill(p.bg)
        .border(1.0, p.border)
        .child(header)
        .child(
            text(&session.preview)
                .font(FONT_BODY)
                .color(p.ink_muted)
                .truncate()
                .w_full(),
        )
}

fn comic_tab(s: &AppState, p: Palette) -> El {
    let toolbar = row()
        .key("comic-toolbar")
        .w_full()
        .px(14.0)
        .py(10.0)
        .justify_between()
        .center_y()
        .radius(10.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            col()
                .gap(2.0)
                .child(
                    text("4-Panel Storyboard Canvas")
                        .font(FONT_SECTION)
                        .color(p.ink),
                )
                .child(
                    text("Drag any speech bubble inside its panel frame to adjust composition.")
                        .font(FONT_SMALL)
                        .color(p.ink_muted),
                ),
        )
        .child(
            row()
                .key("reset-bubbles")
                .role("button")
                .label("Reset Bubble Layout")
                .focusable(true)
                .h(30.0)
                .px(12.0)
                .center()
                .radius(7.0)
                .fill(p.surface_muted)
                .border(1.0, p.border_strong)
                .hover(HOVER_TINT)
                .press(PRESS_TINT)
                .cursor(Cursor::Pointer)
                .on_press_tx(|s: &mut AppState, tx: &mut Tx| {
                    tx.instant();
                    s.reset_bubbles();
                })
                .child(text("Reset Bubble Layout").font(FONT_LABEL).color(p.ink)),
        );

    let mut grid = el().key("comic-grid").w_full().equal_columns(2).gap(12.0);
    for (panel_idx, panel) in s.panels.iter().enumerate() {
        grid = grid.child(comic_panel_card(
            panel_idx,
            panel,
            s.dragging_bubble.as_deref(),
            p,
        ));
    }

    col()
        .key("comic-tab")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(12.0)
        .child(toolbar)
        .child(
            col()
                .key("comic-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(grid),
        )
}

fn comic_panel_card(
    panel_idx: usize,
    panel: &ComicPanelSpec,
    dragging: Option<&str>,
    p: Palette,
) -> El {
    let mut stage = el()
        .key(format!("comic-stage-{}", panel.panel_id))
        .w_full()
        .h(PANEL_STAGE_HEIGHT)
        .fill(rgb(panel.bg_hex, 1.0))
        .clip_soft(0.0)
        .on_layout_tx(move |s: &mut AppState, [_, _, w, h], tx: &mut Tx| {
            tx.live_only();
            if let Some(slot) = s.panel_bounds.get_mut(panel_idx) {
                *slot = [w.max(260.0), h.max(200.0)];
            }
        });

    for (bubble_idx, bubble) in panel.bubbles.iter().enumerate() {
        let is_dragging = dragging == Some(bubble.id.as_str());
        stage = stage.child(speech_bubble_el(
            panel_idx,
            bubble_idx,
            bubble,
            is_dragging,
            p,
        ));
    }

    col()
        .key(format!("comic-panel-{}", panel.panel_id))
        .w_full()
        .radius(10.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .clip_rounded(10.0)
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .justify_between()
                .center_y()
                .fill(p.surface_muted)
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                .child(
                    text(format!("Panel {}: {}", panel.panel_id, panel.title))
                        .font(FONT_SECTION)
                        .color(p.ink),
                )
                .child(
                    text(format!("{} bubbles", panel.bubbles.len()))
                        .font(FONT_MONO)
                        .color(p.ink_muted),
                ),
        )
        .child(stage)
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .fill(p.surface)
                .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
                .child(
                    text(&panel.scene_note)
                        .font(FONT_SMALL)
                        .color(p.ink_muted)
                        .truncate()
                        .w_full(),
                ),
        )
}

fn speech_bubble_el(
    panel_idx: usize,
    bubble_idx: usize,
    bubble: &SpeechBubbleSpec,
    is_dragging: bool,
    p: Palette,
) -> El {
    let (fill, default_border, radius, border_width) = match bubble.style.as_str() {
        "thought" => (rgb(0xEEF5FB, 0.96), rgb(0x6D8CA8, 1.0), 16.0, 1.2),
        "shout" => (rgb(0xFFF3E2, 0.98), p.accent, 8.0, 1.8),
        "caption" => (rgb(0xF6F2E9, 0.96), p.border_strong, 6.0, 1.2),
        _ => (p.surface, p.ink, 12.0, 1.4),
    };

    let border = if is_dragging { p.accent } else { default_border };
    let border_w = if is_dragging { 2.2 } else { border_width };
    let cursor = if is_dragging {
        Cursor::Grabbing
    } else {
        Cursor::Grab
    };
    let bubble_id = bubble.id.clone();

    col()
        .key(format!("bubble-{}", bubble.id))
        .absolute(bubble.x, bubble.y)
        .w(bubble.width)
        .min_h(bubble.height)
        .padding(8.0)
        .gap(3.0)
        .radius(radius)
        .fill(fill)
        .border(border_w, border)
        .shadow(2.0, 6.0, Color { r: 0.0, g: 0.0, b: 0.0, a: 0.14 })
        .cursor(cursor)
        .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
            tx.instant();
            match d.phase {
                Phase::Down => {
                    if let Some(b) = s.bubble_at(panel_idx, bubble_idx) {
                        d.set_data_xy([b.x, b.y]);
                    }
                    s.dragging_bubble = Some(bubble_id.clone());
                }
                Phase::Move => {
                    let [ox, oy] = d.data_xy();
                    s.move_bubble_clamped(panel_idx, bubble_idx, ox + d.dx, oy + d.dy);
                }
                Phase::Up => {
                    let [ox, oy] = d.data_xy();
                    if d.cancelled() {
                        s.move_bubble_clamped(panel_idx, bubble_idx, ox, oy);
                    } else {
                        s.move_bubble_clamped(panel_idx, bubble_idx, ox + d.dx, oy + d.dy);
                    }
                    s.dragging_bubble = None;
                }
            }
        })
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(6.0)
                .child(
                    text(&bubble.speaker)
                        .font(FONT_LABEL)
                        .color(p.accent)
                        .truncate(),
                )
                .child(
                    row()
                        .px(6.0)
                        .py(2.0)
                        .radius(4.0)
                        .fill(p.accent_soft)
                        .child(text(&bubble.style).font(FONT_SMALL).color(p.accent)),
                ),
        )
        .child(
            text(&bubble.text)
                .font(FONT_SMALL)
                .color(p.ink)
                .wrap()
                .max_lines(3)
                .w_full(),
        )
}

fn drive_bench_step(s: &mut AppState, step: usize, tx: &mut Tx) {
    let phase = step % BENCH_FRAMES;
    if phase < 30 {
        s.set_tab(Tab::Overview);
        let day = phase % 7;
        let hour = (phase * 5) % 24;
        let count = s.workload.analytics.heatmap[day][hour];
        s.hovered_heatmap = Some((day, hour));
        s.heatmap_readout.set(format!(
            "{} {:02}:00 UTC - {} msgs",
            DAY_LABELS[day],
            hour,
            format_u64(count as u64),
        ));
    } else if phase < 75 {
        s.set_tab(Tab::Sessions);
        if phase == 35 {
            s.set_high_signal_only(true);
        } else if phase == 42 {
            s.set_high_signal_only(false);
        }
        let progress = (phase - 30) as f32 / 44.0;
        let max_scroll_y =
            (s.filtered_indices.len() as f32 * (SESSION_ROW_HEIGHT + 8.0) - 540.0).max(0.0);
        let target_y = progress * max_scroll_y;
        tx.scroll_to_instant("sessions-scroll", 0.0, target_y);
    } else {
        s.set_tab(Tab::Comic);
        let angle = ((phase - 75) as f32 / 45.0) * std::f32::consts::TAU;
        let x0 = 24.0 + 180.0 * (0.5 + 0.5 * angle.sin());
        let y0 = 28.0 + 120.0 * (0.5 + 0.5 * (angle * 1.5).cos());
        s.move_bubble_clamped(0, 0, x0, y0);
    }
}

fn emit_live_bench_result(s: &AppState) {
    LIVE_BENCH.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(rec) = slot.as_mut() else {
            return;
        };
        if rec.emitted {
            return;
        }
        rec.emitted = true;

        let stats = compute_frame_stats(&rec.frame_deltas_ms);
        let avg_update_ms = mean_ms(&rec.update_ms);
        let avg_encode_ms = mean_ms(&rec.encode_ms);
        let avg_work_ms = avg_update_ms + avg_encode_ms;
        let post_bench_rss_kb = read_vm_rss_kb().unwrap_or(s.rss_kb);
        let first_frame_ms = rec
            .first_frame_ms
            .unwrap_or_else(|| rec.process_start.elapsed().as_secs_f64() * 1000.0);
        let startup_to_ready_ms = rec.ready_ms.unwrap_or(first_frame_ms);

        let payload = LiveBenchResult {
            framework: "rune",
            source_label: s.workload.source_label.clone(),
            startup_to_ready_ms,
            first_frame_ms,
            workload_load_ms: rec.workload_load_ms,
            parse_ms: s.workload.parse_ms,
            analytics_ms: s.workload.analytics_ms,
            sessionize_ms: s.workload.sessionize_ms,
            total_core_ms: s.workload.total_core_ms,
            total_messages: s.workload.analytics.total_messages,
            total_sessions: s.workload.sessions.len(),
            high_signal_sessions: s.high_signal_count,
            frame_count: rec.frame_deltas_ms.len(),
            avg_frame_ms: stats.avg_frame_ms,
            p95_frame_ms: stats.p95_frame_ms,
            max_frame_ms: stats.max_frame_ms,
            effective_fps: stats.effective_fps,
            avg_update_ms,
            avg_encode_ms,
            avg_work_ms,
            idle_rss_kb: rec.idle_rss_kb,
            loaded_rss_kb: rec.loaded_rss_kb,
            post_bench_rss_kb,
            vm_rss_mb: post_bench_rss_kb as f64 / 1024.0,
        };

        if let Ok(json) = serde_json::to_string(&payload) {
            println!("YAPBOOK_BENCH_RESULT:{json}");
            let _ = std::io::stdout().flush();
        }
    });
}

static LIVE_BENCH_TIMED_OUT: AtomicBool = AtomicBool::new(false);

const LIVE_BENCH_TIMEOUT: Duration = Duration::from_secs(25);

fn live_poll(s: &mut AppState, _clock: f64, tx: &mut Tx) -> bool {
    if !s.bench_active {
        return false;
    }

    if s.bench_step == 0 {
        s.bench_step = 1;
        tx.wake_after(Duration::ZERO);
        return false;
    }

    let (complete, drawn_count, timed_out) = LIVE_BENCH.with(|cell| {
        cell.borrow().as_ref().map_or((false, 0, false), |rec| {
            (
                rec.is_complete(),
                rec.drawn_count(),
                rec.elapsed() >= LIVE_BENCH_TIMEOUT,
            )
        })
    });
    if complete {
        emit_live_bench_result(s);
        tx.quit();
        return false;
    }
    if timed_out {
        LIVE_BENCH_TIMED_OUT.store(true, Ordering::Relaxed);
        eprintln!(
            "live benchmark timed out after {}s with {}/{} drawn frames",
            LIVE_BENCH_TIMEOUT.as_secs(),
            drawn_count,
            BENCH_FRAMES
        );
        tx.quit();
        return false;
    }

    let step = drawn_count.min(BENCH_FRAMES - 1);
    drive_bench_step(s, step, tx);
    if s.bench_step != step + 2 {
        if step.is_multiple_of(30) {
            s.refresh_rss();
        }
        s.bench_step = step + 2;
    }
    tx.instant();
    tx.wake_after(Duration::ZERO);
    true
}

fn run_headless_bench(process_start: Instant) -> HeadlessBenchResult {
    let idle_rss_kb = read_vm_rss_kb().unwrap_or(0);
    let t_load = Instant::now();
    let workload = load_benchmark_workload(None).expect("load yapbook benchmark workload");
    let workload_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    let loaded_rss_kb = read_vm_rss_kb().unwrap_or(idle_rss_kb);

    let state = AppState::new(workload, loaded_rss_kb, false);
    let mut rt = Runtime::new(state, view, WINDOW_SIZE, Env::new(false, 1.0));

    let t_first = Instant::now();
    rt.frame(0.0);
    let headless_first_frame_ms = t_first.elapsed().as_secs_f64() * 1000.0;

    let mut frame_times_ms = Vec::with_capacity(BENCH_FRAMES);
    let mut drag_start: Option<(f32, f32)> = None;
    let dt = 1.0 / 60.0;

    for frame_idx in 0..BENCH_FRAMES {
        let t_frame = Instant::now();
        if frame_idx < 30 {
            let day = frame_idx % 7;
            let hour = (frame_idx * 4) % 24;
            let cell_key = format!("hm-{day}-{hour}");
            if let Some((hx, hy)) = rt.find(&cell_key) {
                rt.pointer_move(hx, hy);
            }
        } else if frame_idx == 30 {
            if let Some((tx, ty)) = rt.find("tab-sessions") {
                rt.pointer_move(tx, ty);
                rt.pointer_down(tx, ty);
                rt.pointer_up(tx, ty);
            }
        } else if frame_idx == 35 {
            if let Some((fx, fy)) = rt.find("filter-high-signal") {
                rt.pointer_move(fx, fy);
                rt.pointer_down(fx, fy);
                rt.pointer_up(fx, fy);
            }
        } else if frame_idx == 42 {
            if let Some((fx, fy)) = rt.find("filter-all") {
                rt.pointer_move(fx, fy);
                rt.pointer_down(fx, fy);
                rt.pointer_up(fx, fy);
            }
        } else if frame_idx < 75 {
            if let Some((sx, sy)) = rt.find("sessions-scroll") {
                rt.wheel(sx, sy, -180.0);
            }
        } else if frame_idx == 75 {
            if let Some((cx, cy)) = rt.find("tab-comic") {
                rt.pointer_move(cx, cy);
                rt.pointer_down(cx, cy);
                rt.pointer_up(cx, cy);
            }
        } else if frame_idx == 76 {
            if let Some((bx, by)) = rt.find("bubble-p1-b1") {
                drag_start = Some((bx, by));
                rt.pointer_move(bx, by);
                rt.pointer_down(bx, by);
            }
        } else if frame_idx < BENCH_FRAMES - 1 {
            if let Some((bx, by)) = drag_start {
                let progress = (frame_idx - 76) as f32 / (BENCH_FRAMES - 78) as f32;
                let angle = progress * std::f32::consts::TAU;
                rt.pointer_move(bx + 85.0 * angle.sin(), by + 45.0 * angle.cos());
            }
        } else if let Some((bx, by)) = drag_start {
            rt.pointer_move(bx + 40.0, by + 24.0);
            rt.pointer_up(bx + 40.0, by + 24.0);
        }

        rt.frame(dt);
        frame_times_ms.push(t_frame.elapsed().as_secs_f64() * 1000.0);
    }

    let _ = process_start.elapsed();
    let stats = compute_frame_stats(&frame_times_ms);
    let post_bench_rss_kb = read_vm_rss_kb().unwrap_or(loaded_rss_kb);

    HeadlessBenchResult {
        framework: "rune-headless",
        source_label: rt.state.workload.source_label.clone(),
        workload_load_ms,
        headless_first_frame_ms,
        parse_ms: rt.state.workload.parse_ms,
        analytics_ms: rt.state.workload.analytics_ms,
        sessionize_ms: rt.state.workload.sessionize_ms,
        total_core_ms: rt.state.workload.total_core_ms,
        total_messages: rt.state.workload.analytics.total_messages,
        total_sessions: rt.state.workload.sessions.len(),
        high_signal_sessions: rt.state.high_signal_count,
        frame_count: frame_times_ms.len(),
        avg_frame_ms: stats.avg_frame_ms,
        p95_frame_ms: stats.p95_frame_ms,
        max_frame_ms: stats.max_frame_ms,
        effective_fps: stats.effective_fps,
        idle_rss_kb,
        loaded_rss_kb,
        post_bench_rss_kb,
        vm_rss_mb: post_bench_rss_kb as f64 / 1024.0,
    }
}

fn env_flag_enabled(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

fn default_app_state() -> AppState {
    let rss_kb = read_vm_rss_kb().unwrap_or(0);
    let workload = load_benchmark_workload(None).expect("load yapbook benchmark workload");
    AppState::new(workload, rss_kb, false)
}

fn run_windowed_app(process_start: Instant, bench_mode: bool, rune_args: Vec<String>) {
    let idle_rss_kb = read_vm_rss_kb().unwrap_or(0);
    let t_load = Instant::now();
    let workload = load_benchmark_workload(None).expect("load yapbook benchmark workload");
    let workload_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    let loaded_rss_kb = read_vm_rss_kb().unwrap_or(idle_rss_kb);

    if bench_mode {
        LIVE_BENCH.with(|cell| {
            *cell.borrow_mut() = Some(LiveBenchRecorder::new(
                process_start,
                workload_load_ms,
                idle_rss_kb,
                loaded_rss_kb,
            ));
        });
    }

    let spec = AppSpec {
        min_size: Some(MIN_WINDOW_SIZE),
        poll: bench_mode.then_some(live_poll as fn(&mut AppState, f64, &mut Tx) -> bool),
        ..AppSpec::new("Yapbook Benchmark - Rune", WINDOW_SIZE, default_app_state, view)
    };

    let mut app = App::new(spec)
        .args(rune_args)
        .init(move || AppState::new(workload, loaded_rss_kb, bench_mode));

    if bench_mode {
        app = app
            .on_ready(move |_| {
                LIVE_BENCH.with(|cell| {
                    if let Some(rec) = cell.borrow_mut().as_mut()
                        && rec.ready_ms.is_none()
                    {
                        rec.ready_ms = Some(rec.process_start.elapsed().as_secs_f64() * 1000.0);
                    }
                });
            })
            .on_frame_encoded(|f| {
                if f.outcome() == FrameOutcome::Drawn {
                    LIVE_BENCH.with(|cell| {
                        if let Some(rec) = cell.borrow_mut().as_mut() {
                            rec.record_drawn(f.at(), f.update_ms(), f.encode_ms());
                        }
                    });
                }
            });
    }

    app.run();
    if LIVE_BENCH_TIMED_OUT.load(Ordering::Relaxed) {
        std::process::exit(1);
    }
}

fn main() {
    let process_start = Instant::now();
    let mut bench_mode = env_flag_enabled("YAPBOOK_BENCH_AUTO_EXIT");
    let mut headless_bench = false;
    let mut rune_args = Vec::new();

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--bench" => bench_mode = true,
            "--headless-bench" => headless_bench = true,
            _ => rune_args.push(arg),
        }
    }

    if headless_bench {
        let result = run_headless_bench(process_start);
        let json = serde_json::to_string(&result).expect("serialize headless bench result");
        println!("YAPBOOK_HEADLESS_BENCH_RESULT:{json}");
        let _ = std::io::stdout().flush();
        return;
    }

    run_windowed_app(process_start, bench_mode, rune_args);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_test_runtime() -> Runtime<AppState> {
        let workload = load_benchmark_workload(None).expect("load test workload");
        let rss_kb = read_vm_rss_kb().unwrap_or(0);
        let state = AppState::new(workload, rss_kb, false);
        let mut rt = Runtime::new(state, view, WINDOW_SIZE, Env::new(false, 1.0));
        rt.frame(0.0);
        rt
    }

    fn click_key(rt: &mut Runtime<AppState>, key: &str) {
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("expected element {key:?} to exist"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn test_parse_vm_rss_kb_and_live_linux_read() {
        let sample = "Name:\tyapbook\nVmPeak:\t  200000 kB\nVmRSS:\t  123456 kB\nThreads:\t4\n";
        assert_eq!(parse_vm_rss_kb(sample), Some(123_456));
        assert_eq!(parse_vm_rss_kb("Name:\tyapbook\n"), None);
        let live = read_vm_rss_kb().expect("read live VmRSS from /proc/self/status");
        assert!(live > 0);
    }

    #[test]
    fn test_format_helpers_and_frame_stats() {
        assert_eq!(format_u64(0), "0");
        assert_eq!(format_u64(125_000), "125,000");
        assert_eq!(format_utc_timestamp(1_728_291_600), "2024-10-07 09:00 UTC");

        let stats = compute_frame_stats(&[2.0, 4.0, 6.0, 8.0, 10.0]);
        assert!((stats.avg_frame_ms - 6.0).abs() < 1e-6);
        assert!((stats.max_frame_ms - 10.0).abs() < 1e-6);
        assert!(stats.p95_frame_ms >= 8.0);
        assert!((stats.effective_fps - 1000.0 / 6.0).abs() < 1e-3);
    }

    #[test]
    fn test_runtime_renders_all_three_tabs_with_loaded_workload() {
        let mut rt = load_test_runtime();

        assert_eq!(rt.state.active_tab, Tab::Overview);
        assert!(rt.find("heatmap-grid").is_some());
        let hm0 = rt.presented("hm-0-0").expect("heatmap cell 0,0 presented").0;
        let hm_last = rt.presented("hm-6-23").expect("heatmap cell 6,23 presented").0;
        assert!(hm0[2] > 0.0 && hm0[3] > 0.0);
        assert!(hm_last[2] > 0.0 && hm_last[3] > 0.0);
        assert!(rt.find("members-panel").is_some());
        assert!(rt.state.workload.sessions.len() >= 1000);

        let (hx, hy) = rt.find("hm-0-0").expect("heatmap cell 0,0");
        rt.pointer_move(hx, hy);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.heatmap_readout.get().contains("Mon 00:00 UTC"));

        click_key(&mut rt, "tab-sessions");
        assert_eq!(rt.state.active_tab, Tab::Sessions);
        assert!(rt.find("sessions-scroll").is_some());
        assert!(rt.find("sessions-rows").is_some());
        assert!(rt.find("filter-all").is_some());
        assert!(rt.find("filter-high-signal").is_some());

        click_key(&mut rt, "tab-comic");
        assert_eq!(rt.state.active_tab, Tab::Comic);
        assert!(rt.find("comic-grid").is_some());
        for panel_id in 1..=4 {
            let key = format!("comic-panel-{panel_id}");
            assert!(rt.find(&key).is_some(), "missing {key}");
        }
        assert!(rt.find("bubble-p1-b1").is_some());
    }

    #[test]
    fn test_runtime_filter_toggle_and_virtual_scroll() {
        let mut rt = load_test_runtime();
        let total_sessions = rt.state.workload.sessions.len();
        let high_signal_count = rt.state.high_signal_count;
        assert!(high_signal_count > 0 && high_signal_count < total_sessions);

        click_key(&mut rt, "tab-sessions");
        assert_eq!(rt.state.filtered_indices.len(), total_sessions);

        click_key(&mut rt, "filter-high-signal");
        assert!(rt.state.high_signal_only);
        assert_eq!(rt.state.filtered_indices.len(), high_signal_count);

        click_key(&mut rt, "filter-all");
        assert!(!rt.state.high_signal_only);
        assert_eq!(rt.state.filtered_indices.len(), total_sessions);

        let first_key = format!("session-{}", rt.state.workload.sessions[0].id);
        let top_before = rt.presented(&first_key).expect("first session row mounted").0[1];

        let (sx, sy) = rt.find("sessions-scroll").expect("sessions scroll viewport");
        for _ in 0..8 {
            rt.wheel(sx, sy, -240.0);
            rt.frame(1.0 / 60.0);
        }

        let moved_down = match rt.presented(&first_key) {
            Some((rect, _)) => rect[1] < top_before - 50.0,
            None => true,
        };
        assert!(moved_down, "expected virtual list to scroll past first row");
    }

    #[test]
    fn test_runtime_comic_bubble_drag_updates_and_clamps_coordinates() {
        let mut rt = load_test_runtime();
        click_key(&mut rt, "tab-comic");

        let initial_x = rt.state.panels[0].bubbles[0].x;
        let initial_y = rt.state.panels[0].bubbles[0].y;
        let (bx, by) = rt.find("bubble-p1-b1").expect("first speech bubble");

        rt.pointer_move(bx, by);
        rt.pointer_down(bx, by);
        rt.pointer_move(bx + 60.0, by + 35.0);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(bx + 60.0, by + 35.0);
        rt.frame(1.0 / 60.0);

        let moved_x = rt.state.panels[0].bubbles[0].x;
        let moved_y = rt.state.panels[0].bubbles[0].y;
        assert!((moved_x - (initial_x + 60.0)).abs() < 1.0);
        assert!((moved_y - (initial_y + 35.0)).abs() < 1.0);

        // Drag far out of bounds and verify clamping to panel stage bounds.
        let (bx2, by2) = rt.find("bubble-p1-b1").expect("moved speech bubble");
        rt.pointer_move(bx2, by2);
        rt.pointer_down(bx2, by2);
        rt.pointer_move(bx2 + 2000.0, by2 + 2000.0);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(bx2 + 2000.0, by2 + 2000.0);
        rt.frame(1.0 / 60.0);

        let clamped_x = rt.state.panels[0].bubbles[0].x;
        let clamped_y = rt.state.panels[0].bubbles[0].y;
        let bounds = rt.state.panel_bounds[0];
        let b_w = rt.state.panels[0].bubbles[0].width;
        let b_h = rt.state.panels[0].bubbles[0].height;
        assert!(clamped_x <= (bounds[0] - b_w - BUBBLE_PAD).max(BUBBLE_PAD) + 0.01);
        assert!(clamped_y <= (bounds[1] - b_h - BUBBLE_PAD).max(BUBBLE_PAD) + 0.01);

        // Cancelled drag restores original bubble coordinates.
        let before_cancel_x = rt.state.panels[0].bubbles[0].x;
        let before_cancel_y = rt.state.panels[0].bubbles[0].y;
        let (bxc, byc) = rt.find("bubble-p1-b1").expect("clamped speech bubble");
        rt.pointer_move(bxc, byc);
        rt.pointer_down(bxc, byc);
        rt.pointer_move(bxc - 30.0, byc - 20.0);
        rt.frame(1.0 / 60.0);
        rt.cancel_pointer();
        rt.frame(1.0 / 60.0);
        assert!((rt.state.panels[0].bubbles[0].x - before_cancel_x).abs() < 0.01);
        assert!((rt.state.panels[0].bubbles[0].y - before_cancel_y).abs() < 0.01);

        // Reset button restores original coordinates.
        click_key(&mut rt, "reset-bubbles");
        assert!((rt.state.panels[0].bubbles[0].x - initial_x).abs() < 0.01);
        assert!((rt.state.panels[0].bubbles[0].y - initial_y).abs() < 0.01);
    }

    #[test]
    fn test_headless_bench_runs_cleanly_and_serializes_json() {
        let result = run_headless_bench(Instant::now());
        assert_eq!(result.framework, "rune-headless");
        assert_eq!(result.frame_count, BENCH_FRAMES);
        assert!(result.headless_first_frame_ms >= 0.0);
        assert!(result.avg_frame_ms > 0.0);
        assert!(result.p95_frame_ms >= result.avg_frame_ms || result.max_frame_ms >= result.p95_frame_ms);
        assert!(result.effective_fps > 0.0);
        assert!(result.total_sessions >= 100);
        let json = serde_json::to_string(&result).expect("serialize result");
        assert!(json.contains("\"headlessFirstFrameMs\""));
        assert!(json.contains("\"effectiveFps\""));
        assert!(json.contains("\"vmRssMb\""));
    }

    #[test]
    fn test_drive_bench_step_parity() {
        let mut rt = load_test_runtime();
        let initial_p2_b1 = (
            rt.state.panels[1].bubbles[0].x,
            rt.state.panels[1].bubbles[0].y,
        );
        let mut tx = Tx::default();

        drive_bench_step(&mut rt.state, 5, &mut tx);
        assert_eq!(rt.state.active_tab, Tab::Overview);
        assert_eq!(rt.state.hovered_heatmap, Some((5 % 7, (5 * 5) % 24)));

        drive_bench_step(&mut rt.state, 35, &mut tx);
        assert_eq!(rt.state.active_tab, Tab::Sessions);
        assert!(rt.state.high_signal_only);

        drive_bench_step(&mut rt.state, 42, &mut tx);
        assert!(!rt.state.high_signal_only);

        drive_bench_step(&mut rt.state, 85, &mut tx);
        assert_eq!(rt.state.active_tab, Tab::Comic);
        assert_eq!(
            (
                rt.state.panels[1].bubbles[0].x,
                rt.state.panels[1].bubbles[0].y
            ),
            initial_p2_b1
        );
    }
}
