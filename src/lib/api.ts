import { invoke } from "@tauri-apps/api/core";
import type {
  BrainAnswer,
  BrainSearchHit,
  BrainStatus,
  CreateHabitInput,
  DailyCheckin,
  Habit,
  HabitLog,
  HeatmapDay,
  ImportStats,
  InsightsReport,
  Note,
  NoteFilter,
  RelatedNote,
  TodayDashboard,
  UpdateHabitInput,
  UpsertNoteInput,
} from "./types";

function toIso(dt: Date): string {
  const y = dt.getFullYear();
  const m = String(dt.getMonth() + 1).padStart(2, "0");
  const d = String(dt.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export function parseIso(iso: string): Date {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d);
}

export function todayIsoDate(): string {
  return toIso(new Date());
}

export function isoFromEpoch(secs: number): string {
  return toIso(new Date(secs * 1000));
}

export function shiftIsoDate(iso: string, deltaDays: number): string {
  const dt = parseIso(iso);
  dt.setDate(dt.getDate() + deltaDays);
  return toIso(dt);
}

/** Monday..Sunday ISO dates of the week containing `iso`. */
export function weekDates(iso: string): string[] {
  const dt = parseIso(iso);
  const offset = (dt.getDay() + 6) % 7;
  const monday = shiftIsoDate(iso, -offset);
  return Array.from({ length: 7 }, (_, i) => shiftIsoDate(monday, i));
}

/** 1 = Monday .. 7 = Sunday */
export function isoWeekday(iso: string): number {
  return ((parseIso(iso).getDay() + 6) % 7) + 1;
}

export function formatLongDate(iso: string): string {
  return parseIso(iso).toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
  });
}

export function formatMediumDate(iso: string): string {
  const dt = parseIso(iso);
  const sameYear = dt.getFullYear() === new Date().getFullYear();
  return dt.toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
    ...(sameYear ? {} : { year: "numeric" }),
  });
}

export function relativeDayLabel(iso: string, today = todayIsoDate()): string {
  if (iso === today) return "Today";
  if (iso === shiftIsoDate(today, -1)) return "Yesterday";
  return parseIso(iso).toLocaleDateString(undefined, { weekday: "long" });
}

/** iOS Notes-style timestamp: time for today, "Yesterday", weekday this week, else date. */
export function formatNoteTimestamp(secs: number): string {
  const dt = new Date(secs * 1000);
  const iso = toIso(dt);
  const today = todayIsoDate();
  if (iso === today) return dt.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  if (iso === shiftIsoDate(today, -1)) return "Yesterday";
  if (iso > shiftIsoDate(today, -7)) return dt.toLocaleDateString(undefined, { weekday: "long" });
  return dt.toLocaleDateString(undefined, { day: "numeric", month: "numeric", year: "2-digit" });
}

export function formatFullTimestamp(secs: number): string {
  return new Date(secs * 1000).toLocaleString(undefined, {
    month: "long",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

export function formatDuration(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const hrs = Math.floor(s / 3600);
  const mins = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (hrs > 0) {
    return `${hrs}:${String(mins).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  }
  return `${mins}:${String(rem).padStart(2, "0")}`;
}

export function formatNumber(n: number): string {
  const rounded = Math.round(n * 10) / 10;
  return rounded.toLocaleString(undefined, { maximumFractionDigits: 1 });
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export const api = {
  getTodayDashboard: (date?: string) =>
    invoke<TodayDashboard>("get_today_dashboard", { date }),
  listHabits: (includeArchived = false) =>
    invoke<Habit[]>("list_habits", { includeArchived }),
  createHabit: (input: CreateHabitInput) =>
    invoke<Habit>("create_habit", { input }),
  updateHabit: (input: UpdateHabitInput) =>
    invoke<Habit>("update_habit", { input }),
  deleteHabit: (habitId: string) =>
    invoke<void>("delete_habit", { habitId }),
  toggleBooleanHabit: (habitId: string, date: string) =>
    invoke<boolean>("toggle_boolean_habit", { habitId, date }),
  logHabit: (
    habitId: string,
    date: string,
    value: number,
    durationSecs = 0,
    noteId: string | null = null,
  ) =>
    invoke<HabitLog>("log_habit", { habitId, date, value, durationSecs, noteId }),
  clearHabitLogsForDate: (habitId: string, date: string) =>
    invoke<void>("clear_habit_logs_for_date", { habitId, date }),
  startTimer: (habitId: string) =>
    invoke<number>("start_timer", { habitId }),
  stopTimer: (habitId: string, date: string) =>
    invoke<HabitLog>("stop_timer", { habitId, date }),
  cancelTimer: (habitId: string) =>
    invoke<void>("cancel_timer", { habitId }),
  getHeatmap: (endDate?: string, days = 91) =>
    invoke<HeatmapDay[]>("get_heatmap", { endDate, days }),
  upsertCheckin: (
    date: string,
    mood: number | null,
    energy: number | null,
    summary: string,
  ) => invoke<DailyCheckin>("upsert_checkin", { date, mood, energy, summary }),
  listNotes: (filter?: NoteFilter) =>
    invoke<Note[]>("list_notes", { filter }),
  getNote: (id: string) => invoke<Note>("get_note", { id }),
  upsertNote: (input: UpsertNoteInput) =>
    invoke<Note>("upsert_note", { input }),
  deleteNote: (id: string) => invoke<void>("delete_note", { id }),
  listAllTags: () => invoke<string[]>("list_all_tags"),
  getBrainStatus: () => invoke<BrainStatus>("get_brain_status"),
  searchBrain: (query: string, limit = 15) =>
    invoke<BrainSearchHit[]>("search_brain", { query, limit }),
  getRelatedNotes: (noteId: string, limit = 5) =>
    invoke<RelatedNote[]>("get_related_notes", { noteId, limit }),
  getInsights: (date?: string) =>
    invoke<InsightsReport>("get_insights", { date }),
  askBrain: (
    question: string,
    date?: string,
    modelFilename?: string | null,
  ) => invoke<BrainAnswer>("ask_brain", { question, date, modelFilename }),
  downloadMinilmModel: () => invoke<BrainStatus>("download_minilm_model"),
  downloadGgufPreset: (preset: string) =>
    invoke<string>("download_gguf_preset", { preset }),
  importLocalGguf: (source: string, filename?: string | null) =>
    invoke<string>("import_local_gguf", { source, filename }),
  deleteGgufModel: (filename: string) =>
    invoke<void>("delete_gguf_model", { filename }),
  exportBackupJson: () => invoke<string>("export_backup_json"),
  importBackupJson: (jsonStr: string, replaceExisting: boolean) =>
    invoke<ImportStats>("import_backup_json", { jsonStr, replaceExisting }),
  importBackupFromUri: (source: string, replaceExisting: boolean) =>
    invoke<ImportStats>("import_backup_from_uri", { source, replaceExisting }),
  exportMarkdownBundle: (outputDir: string) =>
    invoke<number>("export_markdown_bundle", { outputDir }),
};
