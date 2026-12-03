import { type RefObject, useDeferredValue, useMemo, useState } from "react";
import type { SessionSummary } from "../types";

interface SessionsTabProps {
  sessions: SessionSummary[];
  scrollRef: RefObject<HTMLDivElement | null>;
  highSignalOnly: boolean;
  onHighSignalOnlyChange: (value: boolean) => void;
}

function formatUtcTimestamp(epochSeconds: number): string {
  if (!Number.isFinite(epochSeconds) || epochSeconds <= 0) {
    return "Unknown";
  }
  return new Date(epochSeconds * 1000).toISOString().slice(0, 16).replace("T", " ") + " UTC";
}

export function SessionsTab({
  sessions,
  scrollRef,
  highSignalOnly,
  onHighSignalOnlyChange,
}: SessionsTabProps) {
  const [searchInput, setSearchInput] = useState("");
  const deferredSearch = useDeferredValue(searchInput);

  const filteredSessions = useMemo(() => {
    const query = deferredSearch.trim().toLowerCase();
    if (!query && !highSignalOnly) {
      return sessions;
    }
    return sessions.filter((session) => {
      if (highSignalOnly && !session.isHighSignal) {
        return false;
      }
      if (!query) {
        return true;
      }
      if (session.preview.toLowerCase().includes(query)) {
        return true;
      }
      if (`#${session.id}`.includes(query)) {
        return true;
      }
      return session.participants.some((participant) =>
        participant.toLowerCase().includes(query),
      );
    });
  }, [sessions, deferredSearch, highSignalOnly]);

  return (
    <section className="panel-card sessions-panel" aria-label="Segmented conversation sessions">
      <div className="sessions-toolbar">
        <div className="sessions-controls">
          <input
            type="search"
            className="search-input"
            value={searchInput}
            onChange={(event) => setSearchInput(event.currentTarget.value)}
            placeholder="Filter by preview text, participant, or #session id..."
            aria-label="Filter sessions"
          />
          <button
            type="button"
            className={`filter-toggle ${highSignalOnly ? "is-active" : ""}`}
            onClick={() => onHighSignalOnlyChange(!highSignalOnly)}
          >
            {highSignalOnly ? "High-Signal Only: ON" : "High-Signal Only: OFF"}
          </button>
        </div>

        <div className="sessions-count">
          Showing {filteredSessions.length.toLocaleString()} of {sessions.length.toLocaleString()}{" "}
          sessions
        </div>
      </div>

      <div ref={scrollRef} className="sessions-scroll-list" role="list">
        {/* Intentionally unvirtualized: Tauri renders all rows directly in DOM (contrasting with GPUI uniform_list and Rune virtual_rows). */}
        {filteredSessions.map((session) => (
          <article className="session-row" key={session.id} role="listitem">
            <div className="session-row-top">
              <div className="session-id-group">
                <span className="session-id">Session #{session.id}</span>
                <span
                  className={`signal-badge ${session.isHighSignal ? "is-high" : "is-standard"}`}
                >
                  {session.isHighSignal ? "High Signal" : "Standard"}
                </span>
                <span className="session-time">{formatUtcTimestamp(session.startTime)}</span>
              </div>

              <div className="session-stats-group">
                <span>{session.messageCount} msgs</span>
                <span>{session.durationMins.toFixed(1)} min</span>
                <span>Score {session.richnessScore.toFixed(1)}</span>
              </div>
            </div>

            <p className="session-preview">{session.preview}</p>

            <div className="session-participants">
              {session.participants.slice(0, 6).map((participant) => (
                <span className="participant-chip" key={participant}>
                  {participant}
                </span>
              ))}
              {session.participants.length > 6 && (
                <span className="participant-chip is-muted">
                  +{session.participants.length - 6} more
                </span>
              )}
            </div>
          </article>
        ))}

        {filteredSessions.length === 0 && (
          <div className="empty-state">
            No sessions match the current search and signal filter.
          </div>
        )}
      </div>
    </section>
  );
}
