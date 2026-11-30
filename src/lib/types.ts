export type HabitKind = "boolean" | "numeric" | "timer";

export type ScheduleKind =
  | { type: "daily" }
  | { type: "weekdays"; days: number[] }
  | { type: "times_per_week"; target_count: number };

export interface Habit {
  id: string;
  name: string;
  description: string;
  kind: HabitKind;
  target_value: number;
  unit: string;
  schedule: ScheduleKind;
  color: string;
  archived: boolean;
  created_at: number;
}

export interface CreateHabitInput {
  name: string;
  description: string;
  kind: HabitKind;
  target_value: number;
  unit: string;
  schedule: ScheduleKind;
  color: string;
}

export interface UpdateHabitInput {
  id: string;
  name?: string;
  description?: string;
  target_value?: number;
  unit?: string;
  schedule?: ScheduleKind;
  color?: string;
  archived?: boolean;
}

export interface HabitLog {
  id: string;
  habit_id: string;
  date: string;
  value: number;
  duration_secs: number;
  note_id: string | null;
  logged_at: number;
}

export interface HabitTodayView {
  habit: Habit;
  due_today: boolean;
  today_value: number;
  today_duration_secs: number;
  completed_today: boolean;
  current_streak: number;
  best_streak: number;
  weekly_completions: number;
  active_timer_started_at: number | null;
}

export interface DailyCheckin {
  date: string;
  mood: number | null;
  energy: number | null;
  summary: string;
  updated_at: number;
}

export interface TodayDashboard {
  date: string;
  checkin: DailyCheckin;
  habits: HabitTodayView[];
  due_count: number;
  completed_due_count: number;
}

export interface HeatmapDay {
  date: string;
  completed_count: number;
  due_count: number;
  ratio: number;
  mood: number | null;
  energy: number | null;
}

export interface Note {
  id: string;
  title: string;
  body_md: string;
  tags: string[];
  date: string | null;
  habit_id: string | null;
  pinned: boolean;
  created_at: number;
  updated_at: number;
}

export interface UpsertNoteInput {
  id?: string | null;
  title: string;
  body_md: string;
  tags: string[];
  date?: string | null;
  habit_id?: string | null;
  pinned: boolean;
}

export interface NoteFilter {
  tag?: string | null;
  date?: string | null;
  habit_id?: string | null;
  limit?: number | null;
}

export interface BrainSearchHit {
  note: Note;
  score: number;
  fts_score: number;
  semantic_score: number;
  matched_via: string;
}

export interface RelatedNote {
  note_id: string;
  title: string;
  date: string | null;
  tags: string[];
  similarity: number;
}

export interface HabitInsight {
  category: string;
  habit_id: string | null;
  habit_name: string | null;
  title: string;
  message: string;
  impact_score: number;
  sample_days: number;
}

export interface WeeklySnapshot {
  period_start: string;
  period_end: string;
  completion_rate: number;
  prev_completion_rate: number;
  avg_mood: number | null;
  avg_energy: number | null;
  focus_minutes: number;
  notes_written: number;
}

export interface InsightsReport {
  snapshot: WeeklySnapshot;
  insights: HabitInsight[];
}

export interface LocalModelInfo {
  filename: string;
  path: string;
  size_bytes: number;
}

export interface BrainStatus {
  embedding_engine: string;
  neural_model_installed: boolean;
  indexed_notes: number;
  total_notes: number;
  llm_supported: boolean;
  gguf_models: LocalModelInfo[];
}

export interface BrainAnswer {
  answer: string;
  sources: BrainSearchHit[];
  used_llm: boolean;
  model_name: string | null;
  elapsed_ms: number;
}

export interface ImportStats {
  habits: number;
  habit_logs: number;
  daily_checkins: number;
  notes: number;
}

export interface DownloadProgress {
  kind: string;
  file: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  done: boolean;
}
