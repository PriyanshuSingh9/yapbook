use serde::{Deserialize, Serialize};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::{Color, ComponentHandle, Model, ModelRc, PhysicalSize, Rgb8Pixel, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};
use yapbook_core::{BenchmarkWorkload, ComicPanelSpec, SessionSummary};

const WINDOW_WIDTH: u32 = 1280;
const WINDOW_HEIGHT: u32 = 860;
const BENCH_FRAME_COUNT: usize = 120;
const SESSION_ROW_HEIGHT: f32 = 90.0;
const DEFAULT_SESSIONS_VISIBLE_HEIGHT: f32 = 580.0;
const DEFAULT_STAGE_WIDTH: f32 = 590.0;
const DEFAULT_STAGE_HEIGHT: f32 = 268.0;
const BUBBLE_STAGE_PADDING: f32 = 8.0;
const DAY_LABELS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const ACCENT_TERRACOTTA_RGB: (u8, u8, u8) = (0xb8, 0x44, 0x22);
const HEATMAP_LOW_RGB: (u8, u8, u8) = (0xf6, 0xd9, 0xce);
const HEATMAP_ZERO_RGB: (u8, u8, u8) = (0xf1, 0xec, 0xe2);

slint::slint! {
    #[edition = "1.19"]
    import { ListView, ScrollView } from "std-widgets.slint";

    export struct TelemetryPillData {
        label: string,
        value: string,
    }

    export struct KpiCardData {
        title: string,
        value: string,
        subtitle: string,
    }

    export struct MemberBarData {
        name: string,
        count-label: string,
        ratio: float,
    }

    export struct HeatmapCellData {
        day: int,
        hour: int,
        count: int,
        fill: color,
    }

    export struct SessionRowData {
        title: string,
        timestamp: string,
        is-high-signal: bool,
        msg-count-label: string,
        duration-label: string,
        participants-count-label: string,
        score-label: string,
        preview: string,
        p0: string,
        p1: string,
        p2: string,
        extra-label: string,
    }

    export struct BubbleData {
        panel-idx: int,
        bubble-idx: int,
        id: string,
        speaker: string,
        text: string,
        style: string,
        x: float,
        y: float,
        width: float,
        height: float,
    }

    export struct PanelData {
        panel-id: int,
        title: string,
        scene-note: string,
        bg-color: color,
        bubble-count-label: string,
        bubbles: [BubbleData],
    }

    component ActionChip inherits Rectangle {
        in property <string> label;
        in property <bool> active: false;
        in property <bool> primary: false;
        callback clicked();

        height: 30px;
        border-radius: 6px;
        border-width: 1px;
        border-color: root.primary ? #b84422 : (root.active ? #1f1c18 : #d9d1c3);
        background: root.primary
            ? (ta.has-hover ? #933317 : #b84422)
            : (root.active ? #1f1c18 : (ta.has-hover ? #efeae0 : #ffffff));

        HorizontalLayout {
            padding-left: 12px;
            padding-right: 12px;

            Text {
                text: root.label;
                font-size: 12px;
                font-weight: 600;
                color: (root.primary || root.active) ? #ffffff : #1f1c18;
                horizontal-alignment: center;
                vertical-alignment: center;
            }
        }

        ta := TouchArea {
            mouse-cursor: pointer;
            clicked => {
                root.clicked();
            }
        }
    }

    component KpiCard inherits Rectangle {
        in property <KpiCardData> card;

        background: #ffffff;
        border-radius: 8px;
        border-width: 1px;
        border-color: #d9d1c3;
        min-height: 92px;

        VerticalLayout {
            padding: 14px;
            spacing: 4px;

            Text {
                text: root.card.title;
                font-size: 12px;
                font-weight: 600;
                color: #625b50;
            }

            Text {
                text: root.card.value;
                font-size: 22px;
                font-weight: 700;
                color: #1f1c18;
            }

            Text {
                text: root.card.subtitle;
                font-size: 11px;
                color: #625b50;
                overflow: elide;
            }
        }
    }

    component ComicPanelView inherits Rectangle {
        in property <PanelData> panel;
        in property <int> panel-idx;
        in property <string> active-drag-id;

        callback bubble-drag-started(panel-id: int, bubble-id: string);
        callback bubble-moved(panel-idx: int, bubble-idx: int, next-x: float, next-y: float);
        callback bubble-drag-ended();
        callback stage-resized(panel-id: int, width: float, height: float);

        background: #ffffff;
        border-radius: 8px;
        border-width: 2px;
        border-color: #1f1c18;
        clip: true;

        VerticalLayout {
            Rectangle {
                height: 36px;
                background: #fbf9f4;

                HorizontalLayout {
                    padding-left: 12px;
                    padding-right: 12px;
                    alignment: space-between;

                    Text {
                        text: "Panel " + root.panel.panel-id + ": " + root.panel.title;
                        font-size: 12px;
                        font-weight: 700;
                        color: #1f1c18;
                        vertical-alignment: center;
                        overflow: elide;
                    }

                    Text {
                        text: root.panel.bubble-count-label;
                        font-size: 11px;
                        color: #625b50;
                        vertical-alignment: center;
                    }
                }

                Rectangle {
                    y: parent.height - 1px;
                    width: 100%;
                    height: 1px;
                    background: #1f1c18;
                }
            }

            stage := Rectangle {
                height: 268px;
                background: root.panel.bg-color;
                clip: true;

                init => {
                    root.stage-resized(root.panel.panel-id, self.width / 1px, self.height / 1px);
                }

                changed width => {
                    root.stage-resized(root.panel.panel-id, self.width / 1px, self.height / 1px);
                }

                changed height => {
                    root.stage-resized(root.panel.panel-id, self.width / 1px, self.height / 1px);
                }

                for bubble[b_idx] in root.panel.bubbles : Rectangle {
                    property <bool> is-dragging: ta.pressed || root.active-drag-id == bubble.id;

                    x: bubble.x * 1px;
                    y: bubble.y * 1px;
                    width: bubble.width * 1px;
                    height: bubble.height * 1px;
                    border-radius: bubble.style == "thought" ? 16px : (bubble.style == "caption" ? 4px : 12px);
                    border-width: is-dragging ? 2px : 1.5px;
                    border-color: is-dragging ? #b84422 : (bubble.style == "shout" ? #b84422 : (bubble.style == "thought" ? #6d8ca8 : #1f1c18));
                    background: bubble.style == "shout"
                        ? #fff6df
                        : (bubble.style == "caption" ? #fdf2cf : (bubble.style == "thought" ? #eef5fb : #ffffff));
                    clip: true;

                    VerticalLayout {
                        padding: 8px;
                        spacing: 3px;

                        HorizontalLayout {
                            alignment: space-between;
                            spacing: 6px;

                            Text {
                                text: bubble.speaker;
                                font-size: 11px;
                                font-weight: 700;
                                color: #933317;
                                overflow: elide;
                                horizontal-stretch: 1;
                            }

                            Rectangle {
                                background: #f9e8e2;
                                border-radius: 4px;
                                height: 16px;
                                width: style-label.preferred-width + 10px;

                                style-label := Text {
                                    text: bubble.style;
                                    font-size: 10px;
                                    color: #933317;
                                    horizontal-alignment: center;
                                    vertical-alignment: center;
                                }
                            }
                        }

                        Text {
                            text: bubble.text;
                            font-size: 11px;
                            color: #1f1c18;
                            wrap: word-wrap;
                            overflow: elide;
                            vertical-stretch: 1;
                        }
                    }

                    ta := TouchArea {
                        mouse-cursor: self.pressed ? grabbing : grab;

                        pointer-event(ev) => {
                            if (ev.button == PointerEventButton.left && ev.kind == PointerEventKind.down) {
                                root.bubble-drag-started(root.panel.panel-id, bubble.id);
                            } else if (ev.kind == PointerEventKind.up || ev.kind == PointerEventKind.cancel) {
                                root.bubble-drag-ended();
                            }
                        }

                        moved => {
                            if (self.pressed) {
                                root.bubble-moved(
                                    root.panel-idx,
                                    b_idx,
                                    (bubble.x * 1px + (self.mouse-x - self.pressed-x)) / 1px,
                                    (bubble.y * 1px + (self.mouse-y - self.pressed-y)) / 1px
                                );
                            }
                        }
                    }
                }
            }

            Rectangle {
                height: 32px;
                background: #fbf9f4;

                Rectangle {
                    y: 0px;
                    width: 100%;
                    height: 1px;
                    background: #d9d1c3;
                }

                Text {
                    x: 12px;
                    width: parent.width - 24px;
                    height: parent.height;
                    text: root.panel.scene-note;
                    font-size: 11px;
                    color: #625b50;
                    vertical-alignment: center;
                    overflow: elide;
                }
            }
        }
    }

    export component YapbookWindow inherits Window {
        title: "Yapbook Benchmark - Slint";
        preferred-width: 1280px;
        preferred-height: 860px;
        min-width: 960px;
        min-height: 640px;
        background: #f6f3ec;

        in property <int> active-tab: 0;
        in property <bool> bench-running: false;
        in property <string> bench-summary: "";
        in property <[TelemetryPillData]> telemetry-pills;
        in property <[KpiCardData]> kpi-cards;
        in property <string> members-meta;
        in property <[MemberBarData]> top-members;
        in property <[string]> hour-labels: [
            "00", "01", "02", "03", "04", "05", "06", "07",
            "08", "09", "10", "11", "12", "13", "14", "15",
            "16", "17", "18", "19", "20", "21", "22", "23"
        ];
        in property <[string]> day-labels: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        in property <[HeatmapCellData]> heatmap-cells;
        in property <[color]> heatmap-legend;
        in property <string> heatmap-max-label: "0 msgs/hr";
        in property <string> heatmap-readout: "Peak cell: 0 msgs/hr";
        in property <int> active-heatmap-day: -1;
        in property <int> active-heatmap-hour: -1;

        in property <bool> high-signal-only: false;
        in property <string> sessions-count-readout: "Showing 0 of 0 sessions";
        in property <[SessionRowData]> sessions-model;
        in-out property <length> sessions-viewport-y: 0px;
        in-out property <length> sessions-visible-height: 580px;
        in-out property <length> sessions-viewport-height: 0px;

        in property <[PanelData]> panels-model;
        in property <string> active-drag-id: "";

        callback tab-selected(tab: int);
        callback refresh-rss-clicked();
        callback run-bench-clicked();
        callback heatmap-hovered(day: int, hour: int, count: int);
        callback heatmap-unhovered(day: int, hour: int);
        callback filter-selected(high-signal: bool);
        callback bubble-drag-started(panel-id: int, bubble-id: string);
        callback bubble-moved(panel-idx: int, bubble-idx: int, next-x: float, next-y: float);
        callback bubble-drag-ended();
        callback panel-stage-resized(panel-id: int, width: float, height: float);
        callback reset-layout-clicked();

        VerticalLayout {
            // Top bar header
            Rectangle {
                background: #fbf9f4;

                VerticalLayout {
                    padding-left: 18px;
                    padding-right: 18px;
                    padding-top: 12px;
                    padding-bottom: 12px;
                    spacing: 10px;

                    HorizontalLayout {
                        alignment: space-between;
                        spacing: 12px;

                        HorizontalLayout {
                            spacing: 10px;

                            Rectangle {
                                background: #1f1c18;
                                border-radius: 6px;
                                height: 26px;
                                width: badge-txt.preferred-width + 18px;

                                badge-txt := Text {
                                    text: "SLINT 1.19";
                                    font-size: 11px;
                                    font-weight: 700;
                                    color: #ffffff;
                                    horizontal-alignment: center;
                                    vertical-alignment: center;
                                }
                            }

                            Text {
                                text: "Yapbook Benchmark - Slint";
                                font-size: 18px;
                                font-weight: 700;
                                color: #1f1c18;
                                vertical-alignment: center;
                            }
                        }

                        HorizontalLayout {
                            spacing: 8px;

                            ActionChip {
                                label: "Refresh RSS";
                                clicked => {
                                    root.refresh-rss-clicked();
                                }
                            }

                            ActionChip {
                                label: root.bench-running ? "Running 120-Frame Bench..." : "Run 120-Frame Bench";
                                primary: true;
                                clicked => {
                                    root.run-bench-clicked();
                                }
                            }
                        }
                    }

                    HorizontalLayout {
                        spacing: 6px;

                        for pill in root.telemetry-pills : Rectangle {
                            background: #ffffff;
                            border-radius: 6px;
                            border-width: 1px;
                            border-color: #d9d1c3;
                            height: 24px;
                            horizontal-stretch: 0;
                            width: pill-row.preferred-width + 16px;

                            pill-row := HorizontalLayout {
                                padding-left: 8px;
                                padding-right: 8px;
                                spacing: 5px;

                                Text {
                                    text: pill.label;
                                    font-size: 11px;
                                    color: #625b50;
                                    vertical-alignment: center;
                                }

                                Text {
                                    text: pill.value;
                                    font-size: 11px;
                                    font-weight: 700;
                                    color: #1f1c18;
                                    vertical-alignment: center;
                                }
                            }
                        }

                        Rectangle {
                            horizontal-stretch: 1;
                            background: transparent;
                        }
                    }

                    HorizontalLayout {
                        alignment: space-between;
                        spacing: 12px;

                        HorizontalLayout {
                            spacing: 8px;

                            ActionChip {
                                label: "Overview & Heatmap";
                                active: root.active-tab == 0;
                                clicked => {
                                    root.tab-selected(0);
                                }
                            }

                            ActionChip {
                                label: "Sessions (1K+)";
                                active: root.active-tab == 1;
                                clicked => {
                                    root.tab-selected(1);
                                }
                            }

                            ActionChip {
                                label: "Comic Canvas";
                                active: root.active-tab == 2;
                                clicked => {
                                    root.tab-selected(2);
                                }
                            }
                        }

                        if root.bench-summary != "" : Rectangle {
                            background: #e3f0f1;
                            border-radius: 6px;
                            height: 28px;
                            width: summary-txt.preferred-width + 20px;

                            summary-txt := Text {
                                text: root.bench-summary;
                                font-size: 11px;
                                font-weight: 600;
                                color: #1d5c63;
                                horizontal-alignment: center;
                                vertical-alignment: center;
                            }
                        }
                    }
                }

                Rectangle {
                    y: parent.height - 1px;
                    width: 100%;
                    height: 1px;
                    background: #d9d1c3;
                }
            }

            // Tab 0: Overview & Heatmap
            if root.active-tab == 0 : ScrollView {
                vertical-stretch: 1;

                VerticalLayout {
                    padding: 18px;
                    spacing: 14px;

                    HorizontalLayout {
                        spacing: 12px;

                        for card in root.kpi-cards : KpiCard {
                            horizontal-stretch: 1;
                            card: card;
                        }
                    }

                    HorizontalLayout {
                        spacing: 14px;

                        // Top-10 Participants bar chart
                        Rectangle {
                            width: 380px;
                            background: #ffffff;
                            border-radius: 8px;
                            border-width: 1px;
                            border-color: #d9d1c3;

                            VerticalLayout {
                                padding: 14px;
                                spacing: 10px;

                                HorizontalLayout {
                                    alignment: space-between;

                                    Text {
                                        text: "Top 10 Participants";
                                        font-size: 14px;
                                        font-weight: 700;
                                        color: #1f1c18;
                                    }

                                    Text {
                                        text: root.members-meta;
                                        font-size: 11px;
                                        color: #625b50;
                                        vertical-alignment: center;
                                    }
                                }

                                for member[idx] in root.top-members : VerticalLayout {
                                    spacing: 4px;

                                    HorizontalLayout {
                                        alignment: space-between;
                                        spacing: 8px;

                                        Text {
                                            text: (idx + 1) + ". " + member.name;
                                            font-size: 12px;
                                            font-weight: 600;
                                            color: #1f1c18;
                                            overflow: elide;
                                            horizontal-stretch: 1;
                                        }

                                        Text {
                                            text: member.count-label;
                                            font-size: 11px;
                                            color: #625b50;
                                        }
                                    }

                                    Rectangle {
                                        height: 8px;
                                        border-radius: 4px;
                                        background: #efeae0;
                                        clip: true;

                                        Rectangle {
                                            x: 0px;
                                            y: 0px;
                                            height: parent.height;
                                            width: parent.width * member.ratio;
                                            border-radius: 4px;
                                            background: #b84422;
                                        }
                                    }
                                }
                            }
                        }

                        // 7x24 Activity Heatmap
                        Rectangle {
                            horizontal-stretch: 1;
                            background: #ffffff;
                            border-radius: 8px;
                            border-width: 1px;
                            border-color: #d9d1c3;

                            VerticalLayout {
                                padding: 14px;
                                spacing: 12px;

                                HorizontalLayout {
                                    alignment: space-between;

                                    Text {
                                        text: "Activity Heatmap (UTC Day x Hour)";
                                        font-size: 14px;
                                        font-weight: 700;
                                        color: #1f1c18;
                                    }

                                    Text {
                                        text: root.heatmap-readout;
                                        font-size: 12px;
                                        font-weight: 600;
                                        color: #933317;
                                        vertical-alignment: center;
                                    }
                                }

                                HorizontalLayout {
                                    spacing: 8px;

                                    VerticalLayout {
                                        width: 34px;
                                        spacing: 4px;

                                        Rectangle {
                                            height: 16px;
                                            background: transparent;
                                        }

                                        Rectangle {
                                            height: 204px;
                                            background: transparent;

                                            for d_label[d_idx] in root.day-labels : Text {
                                                x: 0px;
                                                y: d_idx * 29px;
                                                width: 34px;
                                                height: 26px;
                                                text: d_label;
                                                font-size: 11px;
                                                font-weight: 600;
                                                color: #625b50;
                                                vertical-alignment: center;
                                            }
                                        }
                                    }

                                    VerticalLayout {
                                        horizontal-stretch: 1;
                                        spacing: 4px;

                                        Rectangle {
                                            height: 16px;
                                            background: transparent;

                                            for h_label[h_idx] in root.hour-labels : Text {
                                                property <length> cell-w: (parent.width - 23 * 3px) / 24;
                                                x: h_idx * (cell-w + 3px);
                                                y: 0px;
                                                width: cell-w;
                                                height: 16px;
                                                text: h_label;
                                                font-size: 10px;
                                                color: #625b50;
                                                horizontal-alignment: center;
                                                vertical-alignment: center;
                                            }
                                        }

                                        Rectangle {
                                            height: 204px;
                                            background: transparent;

                                            for cell in root.heatmap-cells : Rectangle {
                                                property <length> cell-w: (parent.width - 23 * 3px) / 24;
                                                property <bool> highlighted: ta.has-hover || (root.active-heatmap-day == cell.day && root.active-heatmap-hour == cell.hour);

                                                x: cell.hour * (cell-w + 3px);
                                                y: cell.day * 29px;
                                                width: cell-w;
                                                height: 26px;
                                                border-radius: 3px;
                                                background: cell.fill;
                                                border-width: highlighted ? 1.5px : 1px;
                                                border-color: highlighted ? #1f1c18 : #1f1c181a;

                                                ta := TouchArea {
                                                    mouse-cursor: pointer;
                                                    changed has-hover => {
                                                        if (self.has-hover) {
                                                            root.heatmap-hovered(cell.day, cell.hour, cell.count);
                                                        } else {
                                                            root.heatmap-unhovered(cell.day, cell.hour);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                HorizontalLayout {
                                    alignment: end;
                                    spacing: 6px;

                                    Text {
                                        text: "0 msgs";
                                        font-size: 11px;
                                        color: #625b50;
                                        vertical-alignment: center;
                                    }

                                    for swatch in root.heatmap-legend : Rectangle {
                                        width: 16px;
                                        height: 11px;
                                        border-radius: 2px;
                                        border-width: 1px;
                                        border-color: #d9d1c3;
                                        background: swatch;
                                    }

                                    Text {
                                        text: root.heatmap-max-label;
                                        font-size: 11px;
                                        color: #625b50;
                                        vertical-alignment: center;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Tab 1: Sessions (virtualized ListView)
            if root.active-tab == 1 : VerticalLayout {
                vertical-stretch: 1;
                padding: 18px;
                spacing: 12px;

                Rectangle {
                    height: 52px;
                    background: #ffffff;
                    border-radius: 8px;
                    border-width: 1px;
                    border-color: #d9d1c3;

                    HorizontalLayout {
                        padding-left: 14px;
                        padding-right: 14px;
                        alignment: space-between;

                        HorizontalLayout {
                            spacing: 8px;
                            padding-top: 10px;
                            padding-bottom: 10px;

                            ActionChip {
                                label: "All";
                                active: !root.high-signal-only;
                                clicked => {
                                    root.filter-selected(false);
                                }
                            }

                            ActionChip {
                                label: "High Signal Only";
                                active: root.high-signal-only;
                                clicked => {
                                    root.filter-selected(true);
                                }
                            }
                        }

                        Text {
                            text: root.sessions-count-readout;
                            font-size: 12px;
                            font-weight: 600;
                            color: #625b50;
                            vertical-alignment: center;
                        }
                    }
                }

                Rectangle {
                    vertical-stretch: 1;
                    background: #fcfaf6;
                    border-radius: 8px;
                    border-width: 1px;
                    border-color: #d9d1c3;
                    clip: true;

                    VerticalLayout {
                        padding: 8px;

                        sessions_list := ListView {
                            // Uses content-y / content-height (Slint 1.19 aliases for viewport-y / viewport-height).
                            content-y <=> root.sessions-viewport-y;

                            init => {
                                root.sessions-visible-height = self.visible-height;
                                root.sessions-viewport-height = self.content-height;
                            }

                            changed visible-height => {
                                root.sessions-visible-height = self.visible-height;
                            }

                            changed content-height => {
                                root.sessions-viewport-height = self.content-height;
                            }

                            for session in root.sessions-model : Rectangle {
                                width: sessions_list.visible-width;
                                height: 90px;
                                background: transparent;

                                Rectangle {
                                    x: 0px;
                                    y: 0px;
                                    width: parent.width;
                                    height: 82px;
                                    border-radius: 8px;
                                    background: #ffffff;
                                    border-width: 1px;
                                    border-color: #d9d1c3;
                                    clip: true;

                                    VerticalLayout {
                                        padding-left: 12px;
                                        padding-right: 12px;
                                        padding-top: 8px;
                                        padding-bottom: 8px;
                                        spacing: 4px;

                                        HorizontalLayout {
                                            alignment: space-between;
                                            spacing: 8px;

                                            HorizontalLayout {
                                                spacing: 8px;

                                                Text {
                                                    text: session.title;
                                                    font-size: 12px;
                                                    font-weight: 700;
                                                    color: #1f1c18;
                                                    vertical-alignment: center;
                                                }

                                                Rectangle {
                                                    height: 18px;
                                                    width: badge-label.preferred-width + 14px;
                                                    border-radius: 4px;
                                                    background: session.is-high-signal ? #f9e8e2 : #efeae0;

                                                    badge-label := Text {
                                                        text: session.is-high-signal ? "High Signal" : "Standard";
                                                        font-size: 10px;
                                                        font-weight: 600;
                                                        color: session.is-high-signal ? #933317 : #625b50;
                                                        horizontal-alignment: center;
                                                        vertical-alignment: center;
                                                    }
                                                }

                                                Text {
                                                    text: session.timestamp;
                                                    font-size: 11px;
                                                    color: #625b50;
                                                    vertical-alignment: center;
                                                }
                                            }

                                            HorizontalLayout {
                                                spacing: 12px;

                                                Text {
                                                    text: session.msg-count-label;
                                                    font-size: 11px;
                                                    color: #1f1c18;
                                                    vertical-alignment: center;
                                                }

                                                Text {
                                                    text: session.duration-label;
                                                    font-size: 11px;
                                                    color: #625b50;
                                                    vertical-alignment: center;
                                                }

                                                Text {
                                                    text: session.participants-count-label;
                                                    font-size: 11px;
                                                    color: #625b50;
                                                    vertical-alignment: center;
                                                }

                                                Text {
                                                    text: session.score-label;
                                                    font-size: 11px;
                                                    font-weight: 600;
                                                    color: #b84422;
                                                    vertical-alignment: center;
                                                }
                                            }
                                        }

                                        Text {
                                            text: session.preview;
                                            font-size: 12px;
                                            color: #1f1c18;
                                            overflow: elide;
                                        }

                                        HorizontalLayout {
                                            spacing: 6px;

                                            if session.p0 != "" : Rectangle {
                                                height: 18px;
                                                width: p0-txt.preferred-width + 14px;
                                                border-radius: 9px;
                                                background: #efeae0;

                                                p0-txt := Text {
                                                    text: session.p0;
                                                    font-size: 10px;
                                                    color: #1f1c18;
                                                    horizontal-alignment: center;
                                                    vertical-alignment: center;
                                                }
                                            }

                                            if session.p1 != "" : Rectangle {
                                                height: 18px;
                                                width: p1-txt.preferred-width + 14px;
                                                border-radius: 9px;
                                                background: #efeae0;

                                                p1-txt := Text {
                                                    text: session.p1;
                                                    font-size: 10px;
                                                    color: #1f1c18;
                                                    horizontal-alignment: center;
                                                    vertical-alignment: center;
                                                }
                                            }

                                            if session.p2 != "" : Rectangle {
                                                height: 18px;
                                                width: p2-txt.preferred-width + 14px;
                                                border-radius: 9px;
                                                background: #efeae0;

                                                p2-txt := Text {
                                                    text: session.p2;
                                                    font-size: 10px;
                                                    color: #1f1c18;
                                                    horizontal-alignment: center;
                                                    vertical-alignment: center;
                                                }
                                            }

                                            if session.extra-label != "" : Rectangle {
                                                height: 18px;
                                                width: extra-txt.preferred-width + 14px;
                                                border-radius: 9px;
                                                background: #efeae0;

                                                extra-txt := Text {
                                                    text: session.extra-label;
                                                    font-size: 10px;
                                                    color: #625b50;
                                                    horizontal-alignment: center;
                                                    vertical-alignment: center;
                                                }
                                            }

                                            Rectangle {
                                                horizontal-stretch: 1;
                                                background: transparent;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Tab 2: Comic Canvas (2x2 grid)
            if root.active-tab == 2 : VerticalLayout {
                vertical-stretch: 1;
                padding: 18px;
                spacing: 12px;

                Rectangle {
                    height: 54px;
                    background: #ffffff;
                    border-radius: 8px;
                    border-width: 1px;
                    border-color: #d9d1c3;

                    HorizontalLayout {
                        padding-left: 14px;
                        padding-right: 14px;
                        alignment: space-between;

                        VerticalLayout {
                            padding-top: 8px;
                            padding-bottom: 8px;
                            spacing: 2px;

                            Text {
                                text: "4-Panel Storyboard Canvas";
                                font-size: 14px;
                                font-weight: 700;
                                color: #1f1c18;
                            }

                            Text {
                                text: "Drag any speech bubble within its panel frame to adjust composition.";
                                font-size: 11px;
                                color: #625b50;
                            }
                        }

                        VerticalLayout {
                            alignment: center;

                            ActionChip {
                                label: "Reset Layout";
                                clicked => {
                                    root.reset-layout-clicked();
                                }
                            }
                        }
                    }
                }

                ScrollView {
                    vertical-stretch: 1;

                    VerticalLayout {
                        spacing: 14px;

                        for row_start in [0, 2] : HorizontalLayout {
                            spacing: 14px;

                            for col_offset in [0, 1] : Rectangle {
                                horizontal-stretch: 1;
                                min-height: 336px;
                                background: transparent;

                                if (row_start + col_offset < root.panels-model.length) : ComicPanelView {
                                    width: 100%;
                                    height: 100%;
                                    panel: root.panels-model[row_start + col_offset];
                                    panel-idx: row_start + col_offset;
                                    active-drag-id: root.active-drag-id;

                                    bubble-drag-started(pid, bid) => {
                                        root.bubble-drag-started(pid, bid);
                                    }
                                    bubble-moved(pidx, bidx, x, y) => {
                                        root.bubble-moved(pidx, bidx, x, y);
                                    }
                                    bubble-drag-ended() => {
                                        root.bubble-drag-ended();
                                    }
                                    stage-resized(pid, w, h) => {
                                        root.panel-stage-resized(pid, w, h);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunMode {
    Interactive,
    WindowedBench,
    HeadlessBench,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Overview = 0,
    Sessions = 1,
    Comic = 2,
}

impl ActiveTab {
    fn as_i32(self) -> i32 {
        self as i32
    }

    fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Sessions,
            2 => Self::Comic,
            _ => Self::Overview,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct FrameStats {
    avg_frame_ms: f64,
    p95_frame_ms: f64,
    max_frame_ms: f64,
    effective_fps: f64,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeadlessBenchResult {
    framework: String,
    mode: String,
    source_label: String,
    startup_to_ready_ms: f64,
    headless_first_frame_ms: f64,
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

struct YapbookState {
    workload: BenchmarkWorkload,
    source_label: String,
    panels: Vec<ComicPanelSpec>,
    active_tab: ActiveTab,
    high_signal_only: bool,
    filtered_session_indices: Vec<usize>,
    high_signal_count: usize,
    hovered_heatmap: Option<(usize, usize, u32)>,
    active_drag_bubble_id: Option<String>,
    panel_stage_sizes: HashMap<u32, (f32, f32)>,
    sessions_viewport_y: f32,
    sessions_visible_height: f32,
    startup_to_ready_ms: f64,
    workload_load_ms: f64,
    idle_rss_kb: u64,
    loaded_rss_kb: u64,
    live_rss_kb: u64,
}

impl YapbookState {
    fn new(
        workload: BenchmarkWorkload,
        idle_rss_kb: u64,
        loaded_rss_kb: u64,
        startup_to_ready_ms: f64,
        workload_load_ms: f64,
    ) -> Self {
        let source_label = sanitize_no_emojis(&workload.source_label, 48, "workload");
        let panels = sanitize_panels(&workload.comic_panels);
        let high_signal_count = workload.sessions.iter().filter(|s| s.is_high_signal).count();
        let filtered_session_indices: Vec<usize> = (0..workload.sessions.len()).collect();

        Self {
            workload,
            source_label,
            panels,
            active_tab: ActiveTab::Overview,
            high_signal_only: false,
            filtered_session_indices,
            high_signal_count,
            hovered_heatmap: None,
            active_drag_bubble_id: None,
            panel_stage_sizes: HashMap::new(),
            sessions_viewport_y: 0.0,
            sessions_visible_height: DEFAULT_SESSIONS_VISIBLE_HEIGHT,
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
            self.active_drag_bubble_id = None;
        }
    }

    fn set_high_signal_only(&mut self, high_signal_only: bool) -> bool {
        if self.high_signal_only == high_signal_only && !self.filtered_session_indices.is_empty() {
            return false;
        }
        self.high_signal_only = high_signal_only;
        self.filtered_session_indices = self
            .workload
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(idx, s)| {
                if !high_signal_only || s.is_high_signal {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect();
        self.sessions_viewport_y = 0.0;
        true
    }

    fn visible_session_count(&self) -> usize {
        self.filtered_session_indices.len()
    }

    fn stage_size_for(&self, panel_id: u32) -> (f32, f32) {
        self.panel_stage_sizes
            .get(&panel_id)
            .copied()
            .unwrap_or((DEFAULT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT))
    }

    fn set_stage_size(&mut self, panel_id: u32, width: f32, height: f32) {
        if width > 32.0 && height > 32.0 {
            self.panel_stage_sizes.insert(panel_id, (width, height));
        }
    }

    fn set_bubble_position_by_idx(
        &mut self,
        panel_idx: usize,
        bubble_idx: usize,
        target_x: f32,
        target_y: f32,
    ) -> Option<(f32, f32)> {
        let panel_id = self.panels.get(panel_idx)?.panel_id;
        let (stage_w, stage_h) = self.stage_size_for(panel_id);
        let bubble = self.panels.get_mut(panel_idx)?.bubbles.get_mut(bubble_idx)?;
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
        Some((clamped_x, clamped_y))
    }

    fn reset_bubble_layout(&mut self) {
        self.panels = sanitize_panels(&self.workload.comic_panels);
        self.active_drag_bubble_id = None;
    }

    fn heatmap_readout_text(&self) -> String {
        match self.hovered_heatmap {
            Some((day, hour, count)) => format!(
                "{} {:02}:00 UTC - {} msgs",
                DAY_LABELS[day],
                hour,
                format_count(count as u64)
            ),
            None => format!(
                "Peak cell: {} msgs/hr",
                format_count(self.workload.analytics.max_heatmap_cell as u64)
            ),
        }
    }

    fn sessions_count_text(&self) -> String {
        format!(
            "Showing {} of {} sessions",
            format_count(self.visible_session_count() as u64),
            format_count(self.workload.sessions.len() as u64)
        )
    }

    fn compute_sessions_viewport_y(&self, progress: f32) -> f32 {
        let visible_h = if self.sessions_visible_height > 32.0 {
            self.sessions_visible_height
        } else {
            DEFAULT_SESSIONS_VISIBLE_HEIGHT
        };
        let total_h = self.visible_session_count() as f32 * SESSION_ROW_HEIGHT;
        let max_scroll = (total_h - visible_h).max(0.0);
        -(progress.clamp(0.0, 1.0) * max_scroll)
    }

    fn apply_bench_step(&mut self, frame_idx: usize) -> BenchStepEffect {
        let mut effect = BenchStepEffect::default();
        match frame_idx {
            0..=29 => {
                if self.active_tab != ActiveTab::Overview {
                    self.set_tab(ActiveTab::Overview);
                    effect.tab_changed = true;
                }
                let day = frame_idx % 7;
                let hour = (frame_idx * 5) % 24;
                let count = self.workload.analytics.heatmap[day][hour];
                self.hovered_heatmap = Some((day, hour, count));
                effect.heatmap_changed = true;
            }
            30..=74 => {
                if self.active_tab != ActiveTab::Sessions {
                    self.set_tab(ActiveTab::Sessions);
                    effect.tab_changed = true;
                }
                if frame_idx == 30 || frame_idx == 42 {
                    effect.filter_changed = self.set_high_signal_only(false);
                } else if frame_idx == 35 {
                    effect.filter_changed = self.set_high_signal_only(true);
                }
                let progress = (frame_idx - 30) as f32 / 44.0;
                self.sessions_viewport_y = self.compute_sessions_viewport_y(progress);
                effect.scroll_changed = true;
            }
            _ => {
                if self.active_tab != ActiveTab::Comic {
                    self.set_tab(ActiveTab::Comic);
                    effect.tab_changed = true;
                }
                let phase = ((frame_idx - 75) as f32 / 45.0) * std::f32::consts::TAU;
                let target_x = 24.0 + 180.0 * (0.5 + 0.5 * phase.sin());
                let target_y = 26.0 + 130.0 * (0.5 + 0.5 * (phase * 1.5).cos());
                if self.set_bubble_position_by_idx(0, 0, target_x, target_y).is_some() {
                    effect.moved_bubble = Some((0, 0));
                    self.active_drag_bubble_id = if frame_idx + 1 < BENCH_FRAME_COUNT {
                        Some("p1-b1".to_string())
                    } else {
                        None
                    };
                }
            }
        }
        effect
    }

    fn build_live_bench_result(
        &self,
        mode: &str,
        first_frame_ms: f64,
        frame_deltas_ms: &[f64],
        notes: String,
    ) -> BenchResult {
        let stats = compute_frame_stats(frame_deltas_ms);
        let post_bench_rss_kb = read_vm_rss_kb().unwrap_or(self.live_rss_kb);
        BenchResult {
            framework: "Slint".to_string(),
            mode: mode.to_string(),
            source_label: self.source_label.clone(),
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

    fn build_headless_bench_result(
        &self,
        headless_first_frame_ms: f64,
        frame_deltas_ms: &[f64],
        notes: String,
    ) -> HeadlessBenchResult {
        let stats = compute_frame_stats(frame_deltas_ms);
        let post_bench_rss_kb = read_vm_rss_kb().unwrap_or(self.live_rss_kb);
        HeadlessBenchResult {
            framework: "Slint".to_string(),
            mode: "headless".to_string(),
            source_label: self.source_label.clone(),
            startup_to_ready_ms: self.startup_to_ready_ms,
            headless_first_frame_ms,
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

#[derive(Default)]
struct BenchStepEffect {
    tab_changed: bool,
    heatmap_changed: bool,
    filter_changed: bool,
    scroll_changed: bool,
    moved_bubble: Option<(usize, usize)>,
}

struct SlintBridge {
    state: YapbookState,
    telemetry_model: Rc<VecModel<TelemetryPillData>>,
    all_sessions_model: ModelRc<SessionRowData>,
    high_signal_sessions_model: ModelRc<SessionRowData>,
    panel_bubble_models: Vec<Rc<VecModel<BubbleData>>>,
}

impl SlintBridge {
    fn new(state: YapbookState) -> Self {
        let telemetry_model = Rc::new(VecModel::from(build_telemetry_pills(&state)));

        let mut all_rows = Vec::with_capacity(state.workload.sessions.len());
        let mut high_signal_rows = Vec::with_capacity(state.high_signal_count);
        for session in &state.workload.sessions {
            let row = build_session_row_data(session);
            if session.is_high_signal {
                high_signal_rows.push(row.clone());
            }
            all_rows.push(row);
        }
        let all_sessions_model = ModelRc::from(Rc::new(VecModel::from(all_rows)));
        let high_signal_sessions_model = ModelRc::from(Rc::new(VecModel::from(high_signal_rows)));

        let panel_bubble_models = state
            .panels
            .iter()
            .enumerate()
            .map(|(panel_idx, panel)| Rc::new(VecModel::from(build_panel_bubbles(panel_idx, panel))))
            .collect();

        Self {
            state,
            telemetry_model,
            all_sessions_model,
            high_signal_sessions_model,
            panel_bubble_models,
        }
    }

    fn populate_window(&self, app: &YapbookWindow) {
        app.set_active_tab(self.state.active_tab.as_i32());
        app.set_telemetry_pills(ModelRc::from(self.telemetry_model.clone()));
        app.set_kpi_cards(ModelRc::from(Rc::new(VecModel::from(build_kpi_cards(&self.state)))));

        let analytics = &self.state.workload.analytics;
        let top_members = build_top_member_bars(&self.state);
        app.set_members_meta(
            format!("Showing {} of {}", top_members.len(), analytics.unique_members).into(),
        );
        app.set_top_members(ModelRc::from(Rc::new(VecModel::from(top_members))));

        app.set_heatmap_cells(ModelRc::from(Rc::new(VecModel::from(build_heatmap_cells(
            &analytics.heatmap,
            analytics.max_heatmap_cell,
        )))));
        app.set_heatmap_legend(ModelRc::from(Rc::new(VecModel::from(build_heatmap_legend(
            analytics.max_heatmap_cell,
        )))));
        app.set_heatmap_max_label(
            format!("{} msgs/hr", format_count(analytics.max_heatmap_cell as u64)).into(),
        );
        app.set_heatmap_readout(self.state.heatmap_readout_text().into());

        app.set_high_signal_only(self.state.high_signal_only);
        app.set_sessions_count_readout(self.state.sessions_count_text().into());
        app.set_sessions_model(self.active_sessions_model());
        app.set_sessions_viewport_y(self.state.sessions_viewport_y);

        let panel_rows: Vec<PanelData> = self
            .state
            .panels
            .iter()
            .enumerate()
            .map(|(idx, panel)| PanelData {
                panel_id: panel.panel_id as i32,
                title: panel.title.clone().into(),
                scene_note: panel.scene_note.clone().into(),
                bg_color: rgb_u32_to_color(panel.bg_hex),
                bubble_count_label: format!("{} bubbles", panel.bubbles.len()).into(),
                bubbles: ModelRc::from(self.panel_bubble_models[idx].clone()),
            })
            .collect();
        app.set_panels_model(ModelRc::from(Rc::new(VecModel::from(panel_rows))));
        app.set_active_drag_id(SharedString::default());
    }

    fn active_sessions_model(&self) -> ModelRc<SessionRowData> {
        if self.state.high_signal_only {
            self.high_signal_sessions_model.clone()
        } else {
            self.all_sessions_model.clone()
        }
    }

    fn sync_telemetry(&self) {
        let pills = build_telemetry_pills(&self.state);
        for (idx, pill) in pills.into_iter().enumerate() {
            self.telemetry_model.set_row_data(idx, pill);
        }
    }

    fn sync_heatmap(&self, app: &YapbookWindow) {
        app.set_heatmap_readout(self.state.heatmap_readout_text().into());
        match self.state.hovered_heatmap {
            Some((day, hour, _)) => {
                app.set_active_heatmap_day(day as i32);
                app.set_active_heatmap_hour(hour as i32);
            }
            None => {
                app.set_active_heatmap_day(-1);
                app.set_active_heatmap_hour(-1);
            }
        }
    }

    fn sync_filter(&self, app: &YapbookWindow) {
        app.set_high_signal_only(self.state.high_signal_only);
        app.set_sessions_count_readout(self.state.sessions_count_text().into());
        app.set_sessions_model(self.active_sessions_model());
        app.set_sessions_viewport_y(self.state.sessions_viewport_y);
    }

    fn sync_bubble(&self, panel_idx: usize, bubble_idx: usize) {
        let Some(panel) = self.state.panels.get(panel_idx) else {
            return;
        };
        let Some(bubble) = panel.bubbles.get(bubble_idx) else {
            return;
        };
        if let Some(model) = self.panel_bubble_models.get(panel_idx) {
            model.set_row_data(bubble_idx, to_bubble_data(panel_idx, bubble_idx, bubble));
        }
    }

    fn reset_bubbles(&mut self, app: &YapbookWindow) {
        self.state.reset_bubble_layout();
        for (panel_idx, panel) in self.state.panels.iter().enumerate() {
            if let Some(model) = self.panel_bubble_models.get(panel_idx) {
                model.set_vec(build_panel_bubbles(panel_idx, panel));
            }
        }
        app.set_active_drag_id(SharedString::default());
    }

    fn apply_bench_frame(&mut self, frame_idx: usize, app: &YapbookWindow) {
        let visible_h = app.get_sessions_visible_height();
        if visible_h > 32.0 {
            self.state.sessions_visible_height = visible_h;
        }
        let effect = self.state.apply_bench_step(frame_idx);
        if effect.tab_changed {
            app.set_active_tab(self.state.active_tab.as_i32());
            app.set_active_drag_id(SharedString::default());
        }
        if effect.heatmap_changed {
            self.sync_heatmap(app);
        }
        if effect.filter_changed {
            self.sync_filter(app);
        } else if effect.scroll_changed {
            app.set_sessions_viewport_y(self.state.sessions_viewport_y);
        }
        if let Some((panel_idx, bubble_idx)) = effect.moved_bubble {
            self.sync_bubble(panel_idx, bubble_idx);
            app.set_active_drag_id(
                self.state
                    .active_drag_bubble_id
                    .as_deref()
                    .unwrap_or_default()
                    .into(),
            );
        }
    }
}

struct LiveBenchController {
    process_start: Instant,
    auto_exit: bool,
    active: bool,
    using_timer_fallback: bool,
    step: usize,
    first_frame_ms: Option<f64>,
    last_tick: Option<Instant>,
    frame_deltas_ms: Vec<f64>,
    emitted: bool,
    fallback_timer: Timer,
}

impl LiveBenchController {
    fn new(process_start: Instant, auto_exit: bool) -> Self {
        Self {
            process_start,
            auto_exit,
            active: false,
            using_timer_fallback: false,
            step: 0,
            first_frame_ms: None,
            last_tick: None,
            frame_deltas_ms: Vec::with_capacity(BENCH_FRAME_COUNT),
            emitted: false,
            fallback_timer: Timer::default(),
        }
    }

    fn reset_for_run(&mut self, auto_exit: bool, using_timer_fallback: bool) {
        self.auto_exit = auto_exit;
        self.active = true;
        self.using_timer_fallback = using_timer_fallback;
        self.step = 0;
        self.first_frame_ms = None;
        self.last_tick = None;
        self.frame_deltas_ms.clear();
        self.emitted = false;
        self.fallback_timer.stop();
    }
}

fn finish_live_benchmark(
    app: &YapbookWindow,
    bridge: &Rc<RefCell<SlintBridge>>,
    bench: &Rc<RefCell<LiveBenchController>>,
) {
    let (first_frame_ms, deltas, auto_exit, mode, notes) = {
        let mut bench_ref = bench.borrow_mut();
        if bench_ref.emitted {
            return;
        }
        bench_ref.emitted = true;
        bench_ref.active = false;
        bench_ref.fallback_timer.stop();
        let mode = if bench_ref.using_timer_fallback {
            "windowed-timer-fallback"
        } else {
            "windowed"
        };
        let notes = if bench_ref.using_timer_fallback {
            "Driven by slint::Timer fallback because renderer returned SetRenderingNotifierError::Unsupported.".to_string()
        } else {
            "Driven by Slint Window::set_rendering_notifier(AfterRendering) + request_redraw().".to_string()
        };
        (
            bench_ref
                .first_frame_ms
                .unwrap_or_else(|| elapsed_ms(bench_ref.process_start)),
            bench_ref.frame_deltas_ms.clone(),
            bench_ref.auto_exit,
            mode,
            notes,
        )
    };

    let result = {
        let mut bridge_ref = bridge.borrow_mut();
        let res = bridge_ref
            .state
            .build_live_bench_result(mode, first_frame_ms, &deltas, notes);
        bridge_ref.state.live_rss_kb = res.vm_rss_kb;
        bridge_ref.sync_telemetry();
        res
    };

    app.set_bench_running(false);
    app.set_bench_summary(
        format!(
            "{:.1} FPS | avg {:.2} ms | p95 {:.2} ms | max {:.2} ms",
            result.effective_fps, result.avg_frame_ms, result.p95_frame_ms, result.max_frame_ms
        )
        .into(),
    );
    emit_live_bench_result(&result);

    if auto_exit {
        let _ = slint::quit_event_loop();
    }
}

fn start_timer_bench(
    app_weak: slint::Weak<YapbookWindow>,
    bridge: Rc<RefCell<SlintBridge>>,
    bench: Rc<RefCell<LiveBenchController>>,
    auto_exit: bool,
) {
    {
        let mut bench_ref = bench.borrow_mut();
        bench_ref.reset_for_run(auto_exit, true);
    }
    if let Some(app) = app_weak.upgrade() {
        app.set_bench_running(true);
        app.window().request_redraw();
    }

    let timer_bench = bench.clone();
    let timer_bridge = bridge.clone();
    let timer_app_weak = app_weak.clone();
    bench.borrow().fallback_timer.start(
        TimerMode::Repeated,
        Duration::from_millis(1),
        move || {
            let Some(app) = timer_app_weak.upgrade() else {
                timer_bench.borrow().fallback_timer.stop();
                return;
            };
            let now = Instant::now();
            let (done, step_to_apply) = {
                let mut b = timer_bench.borrow_mut();
                if !b.active {
                    b.fallback_timer.stop();
                    return;
                }
                if b.first_frame_ms.is_none() {
                    b.first_frame_ms = Some(elapsed_ms(b.process_start));
                    b.last_tick = Some(now);
                    let step = b.step;
                    b.step += 1;
                    (false, Some(step))
                } else {
                    if let Some(prev) = b.last_tick {
                        b.frame_deltas_ms
                            .push(now.duration_since(prev).as_secs_f64() * 1000.0);
                    }
                    b.last_tick = Some(now);
                    if b.frame_deltas_ms.len() >= BENCH_FRAME_COUNT {
                        (true, None)
                    } else {
                        let step = b.step;
                        b.step += 1;
                        (false, Some(step))
                    }
                }
            };

            if done {
                finish_live_benchmark(&app, &timer_bridge, &timer_bench);
                return;
            }
            if let Some(step) = step_to_apply {
                timer_bridge.borrow_mut().apply_bench_frame(step, &app);
                app.window().request_redraw();
            }
        },
    );
}

fn wire_callbacks(
    app: &YapbookWindow,
    bridge: &Rc<RefCell<SlintBridge>>,
    bench: &Rc<RefCell<LiveBenchController>>,
    notifier_supported: bool,
) {
    {
        let app_weak = app.as_weak();
        let bridge = bridge.clone();
        app.on_tab_selected(move |tab_idx| {
            let Some(app) = app_weak.upgrade() else { return };
            let mut b = bridge.borrow_mut();
            b.state.set_tab(ActiveTab::from_i32(tab_idx));
            app.set_active_tab(b.state.active_tab.as_i32());
            app.set_active_drag_id(SharedString::default());
        });
    }

    {
        let bridge = bridge.clone();
        app.on_refresh_rss_clicked(move || {
            if let Some(kb) = read_vm_rss_kb() {
                let mut b = bridge.borrow_mut();
                b.state.live_rss_kb = kb;
                b.sync_telemetry();
            }
        });
    }

    {
        let app_weak = app.as_weak();
        let bridge = bridge.clone();
        let bench = bench.clone();
        app.on_run_bench_clicked(move || {
            if bench.borrow().active {
                return;
            }
            let Some(app) = app_weak.upgrade() else { return };
            if notifier_supported {
                bench.borrow_mut().reset_for_run(false, false);
                app.set_bench_running(true);
                app.window().request_redraw();
            } else {
                start_timer_bench(app_weak.clone(), bridge.clone(), bench.clone(), false);
            }
        });
    }

    {
        let app_weak = app.as_weak();
        let bridge = bridge.clone();
        app.on_heatmap_hovered(move |day, hour, count| {
            let Some(app) = app_weak.upgrade() else { return };
            let mut b = bridge.borrow_mut();
            let d = usize::try_from(day).unwrap_or(0).min(6);
            let h = usize::try_from(hour).unwrap_or(0).min(23);
            let c = u32::try_from(count).unwrap_or(0);
            b.state.hovered_heatmap = Some((d, h, c));
            b.sync_heatmap(&app);
        });
    }

    {
        let app_weak = app.as_weak();
        let bridge = bridge.clone();
        app.on_heatmap_unhovered(move |day, hour| {
            let Some(app) = app_weak.upgrade() else { return };
            let mut b = bridge.borrow_mut();
            let d = usize::try_from(day).unwrap_or(0);
            let h = usize::try_from(hour).unwrap_or(0);
            if b.state.hovered_heatmap.is_some_and(|(hd, hh, _)| hd == d && hh == h) {
                b.state.hovered_heatmap = None;
                b.sync_heatmap(&app);
            }
        });
    }

    {
        let app_weak = app.as_weak();
        let bridge = bridge.clone();
        app.on_filter_selected(move |high_signal| {
            let Some(app) = app_weak.upgrade() else { return };
            let mut b = bridge.borrow_mut();
            if b.state.set_high_signal_only(high_signal) {
                b.sync_filter(&app);
            }
        });
    }

    {
        let app_weak = app.as_weak();
        let bridge = bridge.clone();
        app.on_bubble_drag_started(move |_panel_id, bubble_id| {
            let Some(app) = app_weak.upgrade() else { return };
            let bid = bubble_id.to_string();
            bridge.borrow_mut().state.active_drag_bubble_id = Some(bid.clone());
            app.set_active_drag_id(bid.into());
        });
    }

    {
        let bridge = bridge.clone();
        app.on_bubble_moved(move |panel_idx, bubble_idx, next_x, next_y| {
            let Ok(p_idx) = usize::try_from(panel_idx) else { return };
            let Ok(b_idx) = usize::try_from(bubble_idx) else { return };
            let mut b = bridge.borrow_mut();
            if b.state
                .set_bubble_position_by_idx(p_idx, b_idx, next_x, next_y)
                .is_some()
            {
                b.sync_bubble(p_idx, b_idx);
            }
        });
    }

    {
        let app_weak = app.as_weak();
        let bridge = bridge.clone();
        app.on_bubble_drag_ended(move || {
            bridge.borrow_mut().state.active_drag_bubble_id = None;
            if let Some(app) = app_weak.upgrade() {
                app.set_active_drag_id(SharedString::default());
            }
        });
    }

    {
        let bridge = bridge.clone();
        app.on_panel_stage_resized(move |panel_id, width, height| {
            if let Ok(pid) = u32::try_from(panel_id) {
                bridge.borrow_mut().state.set_stage_size(pid, width, height);
            }
        });
    }

    {
        let app_weak = app.as_weak();
        let bridge = bridge.clone();
        app.on_reset_layout_clicked(move || {
            let Some(app) = app_weak.upgrade() else { return };
            bridge.borrow_mut().reset_bubbles(&app);
        });
    }
}

fn run_windowed(process_start: Instant, idle_rss_kb: u64, auto_bench: bool) {
    let t_load = Instant::now();
    let workload = yapbook_core::load_benchmark_workload(None)
        .expect("failed to load yapbook benchmark workload");
    let workload_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    let loaded_rss_kb = read_vm_rss_kb().unwrap_or(idle_rss_kb);

    let app = YapbookWindow::new().expect("failed to create Slint window");
    app.window()
        .set_size(PhysicalSize::new(WINDOW_WIDTH, WINDOW_HEIGHT));

    let startup_to_ready_ms = elapsed_ms(process_start);
    let state = YapbookState::new(
        workload,
        idle_rss_kb,
        loaded_rss_kb,
        startup_to_ready_ms,
        workload_load_ms,
    );
    let bridge = Rc::new(RefCell::new(SlintBridge::new(state)));
    bridge.borrow().populate_window(&app);

    let bench = Rc::new(RefCell::new(LiveBenchController::new(process_start, auto_bench)));

    let notifier_app_weak = app.as_weak();
    let notifier_bridge = bridge.clone();
    let notifier_bench = bench.clone();
    let notifier_result = app.window().set_rendering_notifier(move |render_state, _api| {
        if !matches!(render_state, slint::RenderingState::AfterRendering) {
            return;
        }
        let now = Instant::now();
        let action = {
            let mut b = notifier_bench.borrow_mut();
            if !b.active {
                None
            } else if b.first_frame_ms.is_none() {
                b.first_frame_ms = Some(elapsed_ms(b.process_start));
                b.last_tick = Some(now);
                let step = b.step;
                b.step += 1;
                Some(Ok(step))
            } else {
                if let Some(prev) = b.last_tick {
                    b.frame_deltas_ms
                        .push(now.duration_since(prev).as_secs_f64() * 1000.0);
                }
                b.last_tick = Some(now);
                if b.frame_deltas_ms.len() >= BENCH_FRAME_COUNT {
                    Some(Err(()))
                } else {
                    let step = b.step;
                    b.step += 1;
                    Some(Ok(step))
                }
            }
        };

        let Some(action) = action else {
            return;
        };

        let app_weak = notifier_app_weak.clone();
        let bridge_ref = notifier_bridge.clone();
        let bench_ref = notifier_bench.clone();
        Timer::single_shot(Duration::ZERO, move || {
            let Some(app) = app_weak.upgrade() else {
                return;
            };
            match action {
                Ok(step) => {
                    if bench_ref.borrow().active {
                        bridge_ref.borrow_mut().apply_bench_frame(step, &app);
                        app.window().request_redraw();
                    }
                }
                Err(()) => {
                    finish_live_benchmark(&app, &bridge_ref, &bench_ref);
                }
            }
        });
    });

    let notifier_supported = match notifier_result {
        Ok(()) => true,
        Err(slint::SetRenderingNotifierError::Unsupported) => false,
        Err(err) => panic!("unexpected set_rendering_notifier error: {err}"),
    };

    wire_callbacks(&app, &bridge, &bench, notifier_supported);

    if auto_bench {
        if notifier_supported {
            bench.borrow_mut().reset_for_run(true, false);
            app.set_bench_running(true);
            app.window().request_redraw();
        } else {
            start_timer_bench(app.as_weak(), bridge.clone(), bench.clone(), true);
        }
    }

    app.run().expect("Slint event loop failed");
}

struct HeadlessPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl slint::platform::Platform for HeadlessPlatform {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::platform::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }
}

fn run_headless_bench(process_start: Instant, idle_rss_kb: u64) -> HeadlessBenchResult {
    run_headless_bench_with_probe(process_start, idle_rss_kb).0
}

fn run_headless_bench_with_probe(
    process_start: Instant,
    idle_rss_kb: u64,
) -> (HeadlessBenchResult, bool) {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    window.set_size(PhysicalSize::new(WINDOW_WIDTH, WINDOW_HEIGHT));
    slint::platform::set_platform(Box::new(HeadlessPlatform {
        window: window.clone(),
        start: process_start,
    }))
    .expect("failed to install headless MinimalSoftwareWindow platform");

    let t_load = Instant::now();
    let workload = yapbook_core::load_benchmark_workload(None)
        .expect("failed to load yapbook benchmark workload");
    let workload_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    let loaded_rss_kb = read_vm_rss_kb().unwrap_or(idle_rss_kb);

    let app = YapbookWindow::new().expect("failed to create Slint headless window");
    let startup_to_ready_ms = elapsed_ms(process_start);
    let state = YapbookState::new(
        workload,
        idle_rss_kb,
        loaded_rss_kb,
        startup_to_ready_ms,
        workload_load_ms,
    );
    let bridge = Rc::new(RefCell::new(SlintBridge::new(state)));
    bridge.borrow().populate_window(&app);
    let bench = Rc::new(RefCell::new(LiveBenchController::new(process_start, true)));
    wire_callbacks(&app, &bridge, &bench, false);

    app.show().expect("failed to show headless Slint window");

    let mut pixels = vec![Rgb8Pixel::default(); (WINDOW_WIDTH * WINDOW_HEIGHT) as usize];

    let t_warmup = Instant::now();
    slint::platform::update_timers_and_animations();
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        renderer.render(&mut pixels, WINDOW_WIDTH as usize);
    });
    let headless_first_frame_ms = t_warmup.elapsed().as_secs_f64() * 1000.0;

    let mut frame_deltas_ms = Vec::with_capacity(BENCH_FRAME_COUNT);
    for frame_idx in 0..BENCH_FRAME_COUNT {
        let t_frame = Instant::now();
        bridge.borrow_mut().apply_bench_frame(frame_idx, &app);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        let rendered = window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, WINDOW_WIDTH as usize);
        });
        debug_assert!(rendered);
        frame_deltas_ms.push(t_frame.elapsed().as_secs_f64() * 1000.0);
    }

    let has_non_black_pixels = pixels.iter().any(|p| p.r != 0 || p.g != 0 || p.b != 0);
    let notes = format!(
        "MinimalSoftwareWindow(RepaintBufferType::ReusedBuffer) rendering 1280x860 Rgb8Pixel software framebuffer (warmup + {} frames).",
        BENCH_FRAME_COUNT
    );
    let result = bridge
        .borrow()
        .state
        .build_headless_bench_result(headless_first_frame_ms, &frame_deltas_ms, notes);
    (result, has_non_black_pixels)
}

fn build_telemetry_pills(state: &YapbookState) -> Vec<TelemetryPillData> {
    let w = &state.workload;
    let rss_mb = state.live_rss_kb as f64 / 1024.0;
    vec![
        pill("Source", &state.source_label),
        pill("Messages", &format_count(w.analytics.total_messages)),
        pill("Sessions", &format_count(w.sessions.len() as u64)),
        pill("High Signal", &format_count(state.high_signal_count as u64)),
        pill("parse_ms", &format!("{:.2} ms", w.parse_ms)),
        pill("analytics_ms", &format!("{:.2} ms", w.analytics_ms)),
        pill("sessionize_ms", &format!("{:.2} ms", w.sessionize_ms)),
        pill("Startup", &format!("{:.2} ms", state.startup_to_ready_ms)),
        pill("VmRSS", &format!("{rss_mb:.1} MB")),
    ]
}

fn pill(label: &str, value: &str) -> TelemetryPillData {
    TelemetryPillData {
        label: label.into(),
        value: value.into(),
    }
}

fn build_kpi_cards(state: &YapbookState) -> Vec<KpiCardData> {
    let a = &state.workload.analytics;
    let total_sessions = state.workload.sessions.len();
    let high_pct = if total_sessions > 0 {
        (state.high_signal_count as f64 / total_sessions as f64) * 100.0
    } else {
        0.0
    };
    let (peak_day, peak_hour, peak_count) = find_peak_heatmap_slot(&a.heatmap);

    vec![
        KpiCardData {
            title: "Total Messages".into(),
            value: format_count(a.total_messages).into(),
            subtitle: format!(
                "{} sys | {} links | {} media | {} deleted",
                format_count(a.total_system_messages),
                format_count(a.link_count),
                format_count(a.media_omitted_count),
                format_count(a.deleted_count)
            )
            .into(),
        },
        KpiCardData {
            title: "Sessions".into(),
            value: format_count(total_sessions as u64).into(),
            subtitle: format!(
                "{} high-signal ({high_pct:.1}%) | Core {:.2} ms",
                format_count(state.high_signal_count as u64),
                state.workload.total_core_ms
            )
            .into(),
        },
        KpiCardData {
            title: "Participants".into(),
            value: format_count(a.unique_members as u64).into(),
            subtitle: format!(
                "{} active days across {} daily buckets",
                format_count(a.active_days as u64),
                format_count(a.daily_counts.len() as u64)
            )
            .into(),
        },
        KpiCardData {
            title: "Peak Hour".into(),
            value: format!("{} {:02}:00 UTC", DAY_LABELS[peak_day], peak_hour).into(),
            subtitle: format!("{} msgs/hr peak cell", format_count(peak_count as u64)).into(),
        },
    ]
}

fn find_peak_heatmap_slot(heatmap: &[[u32; 24]; 7]) -> (usize, usize, u32) {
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

fn build_top_member_bars(state: &YapbookState) -> Vec<MemberBarData> {
    let a = &state.workload.analytics;
    let top: Vec<_> = a.messages_per_member.iter().take(10).collect();
    let max_count = top.first().map_or(1, |m| m.count).max(1);
    let total_msgs = a.total_messages.max(1);

    top.into_iter()
        .map(|member| {
            let ratio = (member.count as f32 / max_count as f32).clamp(0.02, 1.0);
            let share = (member.count as f64 / total_msgs as f64) * 100.0;
            MemberBarData {
                name: sanitize_no_emojis(&member.name, 26, "Member").into(),
                count_label: format!("{} ({share:.1}%)", format_count(member.count)).into(),
                ratio,
            }
        })
        .collect()
}

fn build_heatmap_cells(heatmap: &[[u32; 24]; 7], max_cell: u32) -> Vec<HeatmapCellData> {
    let mut cells = Vec::with_capacity(7 * 24);
    for (day, row) in heatmap.iter().enumerate() {
        for (hour, &count) in row.iter().enumerate() {
            cells.push(HeatmapCellData {
                day: day as i32,
                hour: hour as i32,
                count: count as i32,
                fill: heatmap_cell_color(count, max_cell),
            });
        }
    }
    cells
}

fn build_heatmap_legend(max_cell: u32) -> Vec<Color> {
    let denom = max_cell.max(1);
    [0.0_f32, 0.25, 0.5, 0.75, 1.0]
        .into_iter()
        .map(|step| heatmap_cell_color((denom as f32 * step).round() as u32, denom))
        .collect()
}

fn build_session_row_data(session: &SessionSummary) -> SessionRowData {
    let p0 = session
        .participants
        .first()
        .map(|s| sanitize_no_emojis(s, 18, "Member"))
        .unwrap_or_default();
    let p1 = session
        .participants
        .get(1)
        .map(|s| sanitize_no_emojis(s, 18, "Member"))
        .unwrap_or_default();
    let p2 = session
        .participants
        .get(2)
        .map(|s| sanitize_no_emojis(s, 18, "Member"))
        .unwrap_or_default();
    let extra = session.participants.len().saturating_sub(3);
    let extra_label = if extra > 0 {
        format!("+{extra} more")
    } else {
        String::new()
    };

    SessionRowData {
        title: format!("Session #{}", session.id).into(),
        timestamp: format_utc_timestamp(session.start_time).into(),
        is_high_signal: session.is_high_signal,
        msg_count_label: format!("{} msgs", session.message_count).into(),
        duration_label: format!("{:.1} min", session.duration_mins).into(),
        participants_count_label: format!("{} participants", session.participants.len()).into(),
        score_label: format!("Score {:.1}", session.richness_score).into(),
        preview: sanitize_no_emojis(&session.preview, 110, "(empty message)").into(),
        p0: p0.into(),
        p1: p1.into(),
        p2: p2.into(),
        extra_label: extra_label.into(),
    }
}

fn sanitize_panels(panels: &[ComicPanelSpec]) -> Vec<ComicPanelSpec> {
    panels
        .iter()
        .map(|panel| {
            let mut cloned = panel.clone();
            cloned.title = sanitize_no_emojis(&panel.title, 48, "Panel");
            cloned.scene_note = sanitize_no_emojis(&panel.scene_note, 110, "Scene");
            for bubble in &mut cloned.bubbles {
                bubble.speaker = sanitize_no_emojis(&bubble.speaker, 28, "Speaker");
                bubble.text = sanitize_no_emojis(&bubble.text, 96, "Line");
                bubble.style = sanitize_no_emojis(&bubble.style, 16, "speech");
            }
            cloned
        })
        .collect()
}

fn build_panel_bubbles(panel_idx: usize, panel: &ComicPanelSpec) -> Vec<BubbleData> {
    panel
        .bubbles
        .iter()
        .enumerate()
        .map(|(bubble_idx, bubble)| to_bubble_data(panel_idx, bubble_idx, bubble))
        .collect()
}

fn to_bubble_data(
    panel_idx: usize,
    bubble_idx: usize,
    bubble: &yapbook_core::SpeechBubbleSpec,
) -> BubbleData {
    BubbleData {
        panel_idx: panel_idx as i32,
        bubble_idx: bubble_idx as i32,
        id: bubble.id.clone().into(),
        speaker: bubble.speaker.clone().into(),
        text: bubble.text.clone().into(),
        style: bubble.style.clone().into(),
        x: bubble.x,
        y: bubble.y,
        width: bubble.width,
        height: bubble.height,
    }
}

fn rgb_u32_to_color(hex: u32) -> Color {
    Color::from_rgb_u8(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

fn heatmap_cell_color(value: u32, max_cell: u32) -> Color {
    if value == 0 || max_cell == 0 {
        return Color::from_rgb_u8(HEATMAP_ZERO_RGB.0, HEATMAP_ZERO_RGB.1, HEATMAP_ZERO_RGB.2);
    }
    let ratio = (value as f32 / max_cell as f32).clamp(0.0, 1.0);
    let t = 0.15 + 0.85 * ratio;
    let lerp = |a: u8, b: u8| -> u8 {
        ((a as f32) + ((b as f32) - (a as f32)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::from_rgb_u8(
        lerp(HEATMAP_LOW_RGB.0, ACCENT_TERRACOTTA_RGB.0),
        lerp(HEATMAP_LOW_RGB.1, ACCENT_TERRACOTTA_RGB.1),
        lerp(HEATMAP_LOW_RGB.2, ACCENT_TERRACOTTA_RGB.2),
    )
}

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

fn sanitize_no_emojis(input: &str, max_chars: usize, fallback: &str) -> String {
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
        return FrameStats::default();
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

fn emit_live_bench_result(result: &BenchResult) {
    let json = serde_json::to_string(result).expect("failed to serialize Slint bench result");
    println!("YAPBOOK_BENCH_RESULT:{json}");
    let _ = std::io::stdout().flush();
}

fn emit_headless_bench_result(result: &HeadlessBenchResult) {
    let json =
        serde_json::to_string(result).expect("failed to serialize Slint headless bench result");
    println!("YAPBOOK_HEADLESS_BENCH_RESULT:{json}");
    let _ = std::io::stdout().flush();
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
        RunMode::HeadlessBench => {
            let result = run_headless_bench(process_start, idle_rss_kb);
            emit_headless_bench_result(&result);
        }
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
    fn test_state_heatmap_filter_and_bench_sequence() {
        let mut state = load_test_state();
        let total = state.visible_session_count();
        assert!(state.workload.analytics.total_messages > 100_000);
        assert!(total > 1_000);
        assert!(state.high_signal_count > 0);
        assert!(state.high_signal_count < total);
        assert_eq!(state.panels.len(), 4);
        assert_eq!(state.workload.analytics.heatmap.len(), 7);
        assert_eq!(state.workload.analytics.heatmap[0].len(), 24);

        let e0 = state.apply_bench_step(5);
        assert_eq!(state.active_tab, ActiveTab::Overview);
        assert!(e0.heatmap_changed);
        assert_eq!(
            state.hovered_heatmap.map(|(d, h, _)| (d, h)),
            Some((5 % 7, (5 * 5) % 24))
        );

        let e30 = state.apply_bench_step(30);
        assert_eq!(state.active_tab, ActiveTab::Sessions);
        assert!(e30.tab_changed);
        assert!(!state.high_signal_only);
        assert_eq!(state.sessions_viewport_y, 0.0);

        let e35 = state.apply_bench_step(35);
        assert!(e35.filter_changed);
        assert!(state.high_signal_only);
        assert_eq!(state.visible_session_count(), state.high_signal_count);
        assert!(state.sessions_viewport_y < 0.0);

        let e42 = state.apply_bench_step(42);
        assert!(e42.filter_changed);
        assert!(!state.high_signal_only);
        assert_eq!(state.visible_session_count(), total);

        let initial_p2_b1 = (state.panels[1].bubbles[0].x, state.panels[1].bubbles[0].y);
        let e85 = state.apply_bench_step(85);
        assert_eq!(state.active_tab, ActiveTab::Comic);
        assert!(e85.tab_changed);
        assert_eq!(e85.moved_bubble, Some((0, 0)));
        assert_eq!(
            (state.panels[1].bubbles[0].x, state.panels[1].bubbles[0].y),
            initial_p2_b1
        );
    }

    #[test]
    fn test_bubble_drag_clamping_and_reset() {
        let mut state = load_test_state();
        let panel = state.panels[0].clone();
        let bubble = panel.bubbles[0].clone();
        state.set_stage_size(panel.panel_id, 500.0, 260.0);

        let (max_x, max_y) = state
            .set_bubble_position_by_idx(0, 0, 10_000.0, 10_000.0)
            .expect("bubble moved");
        let expected_max_x = 500.0 - bubble.width - BUBBLE_STAGE_PADDING;
        let expected_max_y = 260.0 - bubble.height - BUBBLE_STAGE_PADDING;
        assert!((max_x - expected_max_x).abs() < 1e-4);
        assert!((max_y - expected_max_y).abs() < 1e-4);

        let (min_x, min_y) = state
            .set_bubble_position_by_idx(0, 0, -5_000.0, -5_000.0)
            .expect("bubble clamped to min");
        assert!((min_x - BUBBLE_STAGE_PADDING).abs() < 1e-4);
        assert!((min_y - BUBBLE_STAGE_PADDING).abs() < 1e-4);

        state.reset_bubble_layout();
        assert!((state.panels[0].bubbles[0].x - bubble.x).abs() < 1e-4);
        assert!((state.panels[0].bubbles[0].y - bubble.y).abs() < 1e-4);
    }

    #[test]
    fn test_frame_stats_vm_rss_and_sanitize() {
        let sample = "Name:\tyapbook\nVmRSS:\t  84216 kB\nThreads:\t4\n";
        assert_eq!(parse_vm_rss_kb(sample), Some(84_216));
        assert_eq!(parse_vm_rss_kb("Name:\tyapbook\n"), None);
        assert!(read_vm_rss_kb().is_some_and(|kb| kb > 0));

        let deltas = vec![10.0, 12.0, 14.0, 16.0, 20.0];
        let stats = compute_frame_stats(&deltas);
        assert!((stats.avg_frame_ms - 14.4).abs() < 1e-6);
        assert!((stats.max_frame_ms - 20.0).abs() < 1e-6);
        assert!(stats.p95_frame_ms >= 16.0 && stats.p95_frame_ms <= 20.0);
        assert!((stats.effective_fps - (1000.0 / 14.4)).abs() < 1e-6);

        let dirty = "Hello \u{1F600}\u{2728} team\nline two";
        let clean = sanitize_no_emojis(dirty, 32, "fallback");
        assert_eq!(clean, "Hello team line two");
        assert_eq!(sanitize_no_emojis("\u{1F680}", 16, "fallback"), "fallback");

        assert_eq!(parse_run_mode_from(["--bench"], false), RunMode::WindowedBench);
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

    #[test]
    fn test_slint_component_and_callbacks() {
        std::thread::spawn(|| {
            i_slint_backend_testing::init_no_event_loop();

            let state = load_test_state();
            let total_sessions = state.visible_session_count();
            let high_signal_count = state.high_signal_count;
            let initial_b1 = (state.panels[0].bubbles[0].x, state.panels[0].bubbles[0].y);

            let app = YapbookWindow::new().expect("create Slint component");
            let bridge = Rc::new(RefCell::new(SlintBridge::new(state)));
            bridge.borrow().populate_window(&app);
            let bench = Rc::new(RefCell::new(LiveBenchController::new(Instant::now(), false)));
            wire_callbacks(&app, &bridge, &bench, false);

            assert_eq!(app.get_active_tab(), 0);
            assert_eq!(app.get_kpi_cards().row_count(), 4);
            assert_eq!(app.get_top_members().row_count(), 10);
            assert_eq!(app.get_heatmap_cells().row_count(), 168);

            app.invoke_heatmap_hovered(2, 14, 42);
            assert_eq!(app.get_active_heatmap_day(), 2);
            assert_eq!(app.get_active_heatmap_hour(), 14);
            assert!(app.get_heatmap_readout().as_str().contains("Wed 14:00 UTC - 42 msgs"));

            app.invoke_heatmap_unhovered(2, 14);
            assert_eq!(app.get_active_heatmap_day(), -1);
            assert!(app.get_heatmap_readout().as_str().starts_with("Peak cell:"));

            app.invoke_tab_selected(1);
            assert_eq!(app.get_active_tab(), 1);
            assert_eq!(app.get_sessions_model().row_count(), total_sessions);

            app.invoke_filter_selected(true);
            assert!(app.get_high_signal_only());
            assert_eq!(app.get_sessions_model().row_count(), high_signal_count);

            app.invoke_filter_selected(false);
            assert!(!app.get_high_signal_only());
            assert_eq!(app.get_sessions_model().row_count(), total_sessions);

            app.invoke_tab_selected(2);
            assert_eq!(app.get_active_tab(), 2);
            assert_eq!(app.get_panels_model().row_count(), 4);

            app.invoke_panel_stage_resized(1, 500.0, 268.0);
            app.invoke_bubble_drag_started(1, "p1-b1".into());
            assert_eq!(app.get_active_drag_id().as_str(), "p1-b1");

            app.invoke_bubble_moved(0, 0, 9_999.0, 9_999.0);
            let moved_bubble = app
                .get_panels_model()
                .row_data(0)
                .unwrap()
                .bubbles
                .row_data(0)
                .unwrap();
            assert!(moved_bubble.x <= 500.0 - moved_bubble.width - BUBBLE_STAGE_PADDING + 1e-4);
            assert!(moved_bubble.y <= 268.0 - moved_bubble.height - BUBBLE_STAGE_PADDING + 1e-4);

            app.invoke_bubble_drag_ended();
            assert_eq!(app.get_active_drag_id().as_str(), "");

            app.invoke_reset_layout_clicked();
            let reset_bubble = app
                .get_panels_model()
                .row_data(0)
                .unwrap()
                .bubbles
                .row_data(0)
                .unwrap();
            assert!((reset_bubble.x - initial_b1.0).abs() < 1e-4);
            assert!((reset_bubble.y - initial_b1.1).abs() < 1e-4);
        })
        .join()
        .expect("Slint component test thread panicked");
    }

    #[test]
    fn test_headless_120_frame_benchmark_sanity() {
        let (result, has_non_black_pixels) = std::thread::spawn(|| {
            let start = Instant::now();
            let idle = read_vm_rss_kb().unwrap_or(0);
            run_headless_bench_with_probe(start, idle)
        })
        .join()
        .expect("headless benchmark thread panicked");

        assert!(has_non_black_pixels);
        assert_eq!(result.framework, "Slint");
        assert_eq!(result.mode, "headless");
        assert_eq!(result.frame_count, BENCH_FRAME_COUNT);
        assert!(result.headless_first_frame_ms > 0.0);
        assert!(result.avg_frame_ms > 0.0);
        assert!(result.effective_fps > 0.0);
        assert!(result.total_sessions > 1_000);
        assert!(result.post_bench_rss_kb > 0);
        let json = serde_json::to_string(&result).expect("serialize headless result");
        assert!(json.contains("\"framework\":\"Slint\""));
        assert!(json.contains("\"headlessFirstFrameMs\""));
        assert!(json.contains("\"frameCount\":120"));
        assert!(json.contains("\"vmRssMb\""));
    }
}
