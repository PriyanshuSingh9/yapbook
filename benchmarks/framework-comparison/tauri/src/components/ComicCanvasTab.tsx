import { type MutableRefObject, type PointerEvent, useRef, useState } from "react";
import type { ComicPanelSpec, SpeechBubbleSpec } from "../types";

interface ComicCanvasTabProps {
  panels: ComicPanelSpec[];
  onMoveBubble: (panelId: number, bubbleId: string, x: number, y: number) => void;
  onResetLayout: () => void;
  stageRefs?: MutableRefObject<Record<number, HTMLDivElement | null>>;
}

interface ActiveDragState {
  panelId: number;
  bubbleId: string;
  startClientX: number;
  startClientY: number;
  originX: number;
  originY: number;
  maxX: number;
  maxY: number;
}

function hexColor(bgHex: number): string {
  return `#${(bgHex & 0xffffff).toString(16).padStart(6, "0")}`;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

export function ComicCanvasTab({
  panels,
  onMoveBubble,
  onResetLayout,
  stageRefs,
}: ComicCanvasTabProps) {
  const internalStageRefs = useRef<Record<number, HTMLDivElement | null>>({});
  const activeStageRefs = stageRefs ?? internalStageRefs;
  const dragRef = useRef<ActiveDragState | null>(null);
  const [draggingKey, setDraggingKey] = useState<string | null>(null);

  function handlePointerDown(
    event: PointerEvent<HTMLDivElement>,
    panelId: number,
    bubble: SpeechBubbleSpec,
  ) {
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);

    const stage = activeStageRefs.current[panelId];
    const stageWidth = stage?.clientWidth ?? 540;
    const stageHeight = stage?.clientHeight ?? 285;

    dragRef.current = {
      panelId,
      bubbleId: bubble.id,
      startClientX: event.clientX,
      startClientY: event.clientY,
      originX: bubble.x,
      originY: bubble.y,
      maxX: Math.max(8, stageWidth - bubble.width - 8),
      maxY: Math.max(8, stageHeight - bubble.height - 8),
    };
    setDraggingKey(`${panelId}:${bubble.id}`);
  }

  function handlePointerMove(event: PointerEvent<HTMLDivElement>) {
    const drag = dragRef.current;
    if (!drag) {
      return;
    }
    const nextX = clamp(drag.originX + (event.clientX - drag.startClientX), 8, drag.maxX);
    const nextY = clamp(drag.originY + (event.clientY - drag.startClientY), 8, drag.maxY);
    onMoveBubble(drag.panelId, drag.bubbleId, nextX, nextY);
  }

  function handlePointerEnd(event: PointerEvent<HTMLDivElement>) {
    if (dragRef.current) {
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
      dragRef.current = null;
      setDraggingKey(null);
    }
  }

  return (
    <section className="comic-section" aria-label="4-panel comic storyboard canvas">
      <div className="comic-toolbar">
        <div>
          <h2>4-Panel Storyboard Canvas</h2>
          <p className="comic-hint">
            Pointer-drag any speech bubble inside its panel frame to adjust composition.
          </p>
        </div>
        <button type="button" className="secondary-btn" onClick={onResetLayout}>
          Reset Bubble Layout
        </button>
      </div>

      <div className="comic-grid">
        {panels.map((panel) => (
          <article className="comic-panel-card" key={panel.panelId}>
            <header className="comic-panel-header">
              <span className="comic-panel-title">
                Panel {panel.panelId}: {panel.title}
              </span>
              <span className="comic-panel-count">{panel.bubbles.length} bubbles</span>
            </header>

            <div
              className="comic-stage"
              ref={(node) => {
                activeStageRefs.current[panel.panelId] = node;
              }}
              style={{ backgroundColor: hexColor(panel.bgHex) }}
            >
              <div className="comic-stage-grid" />
              {panel.bubbles.map((bubble) => {
                const isDragging = draggingKey === `${panel.panelId}:${bubble.id}`;
                return (
                  <div
                    key={bubble.id}
                    className={`speech-bubble style-${bubble.style} ${
                      isDragging ? "is-dragging" : ""
                    }`}
                    style={{
                      transform: `translate3d(${bubble.x.toFixed(1)}px, ${bubble.y.toFixed(1)}px, 0)`,
                      width: `${bubble.width}px`,
                      minHeight: `${bubble.height}px`,
                    }}
                    onPointerDown={(event) => handlePointerDown(event, panel.panelId, bubble)}
                    onPointerMove={handlePointerMove}
                    onPointerUp={handlePointerEnd}
                    onPointerCancel={handlePointerEnd}
                  >
                    <div className="bubble-head">
                      <span className="bubble-speaker">{bubble.speaker}</span>
                      <span className="bubble-style-tag">{bubble.style}</span>
                    </div>
                    <p className="bubble-text">{bubble.text}</p>
                  </div>
                );
              })}
            </div>

            <footer className="comic-panel-footer">{panel.sceneNote}</footer>
          </article>
        ))}
      </div>
    </section>
  );
}
