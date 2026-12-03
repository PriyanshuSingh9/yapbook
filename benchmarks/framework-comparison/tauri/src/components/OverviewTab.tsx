import { useState } from "react";
import type { AnalyticsSummary, SessionSummary } from "../types";

interface OverviewTabProps {
  analytics: AnalyticsSummary;
  sessions: SessionSummary[];
  totalCoreMs: number;
  highSignalCount: number;
  benchHoveredCell?: { dayIndex: number; hour: number } | null;
}

const DAY_LABELS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const HOURS = Array.from({ length: 24 }, (_, hour) => hour);

function heatmapCellColor(value: number, maxCell: number): string {
  if (value <= 0 || maxCell <= 0) {
    return "#f1ece2";
  }
  const ratio = Math.min(1, value / maxCell);
  const alpha = 0.16 + ratio * 0.84;
  return `rgba(184, 68, 34, ${alpha.toFixed(3)})`;
}

export function OverviewTab({
  analytics,
  sessions,
  totalCoreMs,
  highSignalCount,
  benchHoveredCell = null,
}: OverviewTabProps) {
  const [hoveredCell, setHoveredCell] = useState<{
    day: string;
    dayIndex: number;
    hour: number;
    count: number;
  } | null>(null);

  const activeHover = benchHoveredCell
    ? {
        day: DAY_LABELS[benchHoveredCell.dayIndex] ?? "Mon",
        dayIndex: benchHoveredCell.dayIndex,
        hour: benchHoveredCell.hour,
        count: analytics.heatmap[benchHoveredCell.dayIndex]?.[benchHoveredCell.hour] ?? 0,
      }
    : hoveredCell;

  const topMembers = analytics.messagesPerMember.slice(0, 12);
  const maxMemberCount = topMembers[0]?.count ?? 1;
  const highSignalPct =
    sessions.length > 0 ? ((highSignalCount / sessions.length) * 100).toFixed(1) : "0.0";

  return (
    <div className="overview-grid">
      <section className="summary-cards" aria-label="Workload summary metrics">
        <article className="metric-card">
          <div className="metric-label">Total Messages</div>
          <div className="metric-value">{analytics.totalMessages.toLocaleString()}</div>
          <div className="metric-sub">
            {analytics.totalSystemMessages.toLocaleString()} system |{" "}
            {analytics.linkCount.toLocaleString()} links |{" "}
            {analytics.mediaOmittedCount.toLocaleString()} media |{" "}
            {analytics.deletedCount.toLocaleString()} deleted
          </div>
        </article>

        <article className="metric-card">
          <div className="metric-label">Active Days</div>
          <div className="metric-value">{analytics.activeDays.toLocaleString()}</div>
          <div className="metric-sub">
            {analytics.uniqueMembers.toLocaleString()} unique members across{" "}
            {analytics.dailyCounts.length.toLocaleString()} daily buckets
          </div>
        </article>

        <article className="metric-card">
          <div className="metric-label">Sessions</div>
          <div className="metric-value">{sessions.length.toLocaleString()}</div>
          <div className="metric-sub">
            30m gap segmentation | Core pipeline {totalCoreMs.toFixed(2)} ms
          </div>
        </article>

        <article className="metric-card">
          <div className="metric-label">High-Signal Sessions</div>
          <div className="metric-value">{highSignalCount.toLocaleString()}</div>
          <div className="metric-sub">
            {highSignalPct}% pass signal gate | Peak cell {analytics.maxHeatmapCell} msgs/hr
          </div>
        </article>
      </section>

      <div className="overview-panels">
        <section className="panel-card" aria-label="Top active members">
          <div className="panel-card-header">
            <h2>Top Members</h2>
            <span className="panel-meta">
              Showing {topMembers.length} of {analytics.uniqueMembers}
            </span>
          </div>

          <div className="member-bars">
            {topMembers.map((member) => {
              const barPct = maxMemberCount > 0 ? (member.count / maxMemberCount) * 100 : 0;
              const sharePct =
                analytics.totalMessages > 0
                  ? ((member.count / analytics.totalMessages) * 100).toFixed(1)
                  : "0.0";
              return (
                <div className="member-row" key={member.name}>
                  <div className="member-row-head">
                    <span className="member-name" title={member.name}>
                      {member.name}
                    </span>
                    <span className="member-count">
                      {member.count.toLocaleString()} ({sharePct}%)
                    </span>
                  </div>
                  <div className="member-bar-track">
                    <div
                      className="member-bar-fill"
                      style={{ width: `${Math.max(2, barPct).toFixed(2)}%` }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </section>

        <section className="panel-card heatmap-card" aria-label="7 by 24 hourly activity heatmap">
          <div className="panel-card-header">
            <h2>Activity Heatmap (UTC Day x Hour)</h2>
            <span className="panel-meta">
              {activeHover
                ? `${activeHover.day} ${String(activeHover.hour).padStart(2, "0")}:00 UTC - ${activeHover.count} msgs`
                : `Peak cell: ${analytics.maxHeatmapCell} msgs/hr`}
            </span>
          </div>

          <div className="heatmap-wrapper">
            <div className="heatmap-hours-row">
              <div className="heatmap-day-spacer" />
              {HOURS.map((hour) => (
                <div className="heatmap-hour-label" key={hour}>
                  {String(hour).padStart(2, "0")}
                </div>
              ))}
            </div>

            {DAY_LABELS.map((dayLabel, dayIndex) => {
              const row = analytics.heatmap[dayIndex] ?? [];
              return (
                <div className="heatmap-day-row" key={dayLabel}>
                  <div className="heatmap-day-label">{dayLabel}</div>
                  {HOURS.map((hour) => {
                    const count = row[hour] ?? 0;
                    const label = `${dayLabel} ${String(hour).padStart(2, "0")}:00 UTC: ${count} messages`;
                    const isHovered =
                      activeHover?.dayIndex === dayIndex && activeHover?.hour === hour;
                    return (
                      <div
                        key={hour}
                        className={isHovered ? "heatmap-cell is-hovered" : "heatmap-cell"}
                        title={label}
                        style={{
                          backgroundColor: heatmapCellColor(count, analytics.maxHeatmapCell),
                        }}
                        onMouseEnter={() =>
                          setHoveredCell({ day: dayLabel, dayIndex, hour, count })
                        }
                        onMouseLeave={() => setHoveredCell(null)}
                      />
                    );
                  })}
                </div>
              );
            })}
          </div>

          <div className="heatmap-legend">
            <span>0 msgs</span>
            <div className="heatmap-legend-ramp" />
            <span>{analytics.maxHeatmapCell.toLocaleString()} msgs/hr</span>
          </div>
        </section>
      </div>
    </div>
  );
}
