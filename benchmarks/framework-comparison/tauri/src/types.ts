export interface ParseStats {
  totalLines: number;
  totalMessages: number;
  systemMessages: number;
  continuationLines: number;
  parseErrors: number;
  uniqueMembers: number;
}

export interface MemberCount {
  name: string;
  count: number;
}

export interface DailyCount {
  date: string;
  count: number;
}

export interface AnalyticsSummary {
  totalMessages: number;
  totalSystemMessages: number;
  uniqueMembers: number;
  messagesPerMember: MemberCount[];
  heatmap: number[][];
  maxHeatmapCell: number;
  dailyCounts: DailyCount[];
  activeDays: number;
  mediaOmittedCount: number;
  deletedCount: number;
  linkCount: number;
}

export interface SessionSummary {
  id: number;
  startTime: number;
  endTime: number;
  durationMins: number;
  messageCount: number;
  participants: string[];
  richnessScore: number;
  isHighSignal: boolean;
  preview: string;
}

export interface SpeechBubbleSpec {
  id: string;
  speaker: string;
  text: string;
  x: number;
  y: number;
  width: number;
  height: number;
  style: string;
}

export interface ComicPanelSpec {
  panelId: number;
  title: string;
  sceneNote: string;
  bgHex: number;
  bubbles: SpeechBubbleSpec[];
}

export interface BenchmarkWorkload {
  sourceLabel: string;
  parseStats: ParseStats;
  parseMs: number;
  analyticsMs: number;
  sessionizeMs: number;
  totalCoreMs: number;
  analytics: AnalyticsSummary;
  sessions: SessionSummary[];
  comicPanels: ComicPanelSpec[];
}

export interface BenchResultPayload {
  framework: string;
  sourceLabel: string;
  startupMs: number;
  firstPaintMs: number;
  interactiveReadyMs?: number;
  ipcMs: number;
  workloadLoadMs?: number;
  parseMs: number;
  analyticsMs: number;
  sessionizeMs: number;
  totalCoreMs: number;
  totalMessages: number;
  totalSessions: number;
  highSignalSessions: number;
  frameCount: number;
  avgFrameMs: number;
  p95FrameMs: number;
  maxFrameMs: number;
  fps: number;
  idleRssKb: number;
  loadedRssKb: number;
  postBenchRssKb?: number;
}

export type ViewTab = "overview" | "sessions" | "comic";
