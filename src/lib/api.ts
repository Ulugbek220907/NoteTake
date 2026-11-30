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

export function todayIsoDate(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export function shiftIsoDate(iso: string, deltaDays: number): string {
  const [y, m, d] = iso.split("-").map(Number);
  const dt = new Date(y, m - 1, d + deltaDays);
  const yy = dt.getFullYear();
  const mm = String(dt.getMonth() + 1).padStart(2, "0");
  const dd = String(dt.getDate()).padStart(2, "0");
  return `${yy}-${mm}-${dd}`;
}

export function formatDuration(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const hrs = Math.floor(s / 3600);
  const mins = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (hrs > 0) {
    return `${hrs}:${String(mins).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  }
  return `${String(mins).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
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
