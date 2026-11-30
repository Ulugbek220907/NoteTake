use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HabitKind {
    Boolean,
    Numeric,
    Timer,
}

impl HabitKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Boolean => "boolean",
            Self::Numeric => "numeric",
            Self::Timer => "timer",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "boolean" => Some(Self::Boolean),
            "numeric" => Some(Self::Numeric),
            "timer" => Some(Self::Timer),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScheduleKind {
    Daily,
    /// ISO weekdays: 1 = Monday .. 7 = Sunday
    Weekdays { days: Vec<u8> },
    TimesPerWeek { target_count: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Habit {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: HabitKind,
    pub target_value: f64,
    pub unit: String,
    pub schedule: ScheduleKind,
    pub color: String,
    pub archived: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateHabitInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub kind: HabitKind,
    #[serde(default = "default_target")]
    pub target_value: f64,
    #[serde(default)]
    pub unit: String,
    pub schedule: ScheduleKind,
    #[serde(default = "default_color")]
    pub color: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateHabitInput {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub target_value: Option<f64>,
    pub unit: Option<String>,
    pub schedule: Option<ScheduleKind>,
    pub color: Option<String>,
    pub archived: Option<bool>,
}

fn default_target() -> f64 {
    1.0
}

fn default_color() -> String {
    "#6366f1".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HabitLog {
    pub id: String,
    pub habit_id: String,
    pub date: String,
    pub value: f64,
    pub duration_secs: i64,
    pub note_id: Option<String>,
    pub logged_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveTimer {
    pub habit_id: String,
    pub started_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HabitTodayView {
    pub habit: Habit,
    pub due_today: bool,
    pub today_value: f64,
    pub today_duration_secs: i64,
    pub completed_today: bool,
    pub current_streak: u32,
    pub best_streak: u32,
    pub weekly_completions: u32,
    pub active_timer_started_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyCheckin {
    pub date: String,
    pub mood: Option<u8>,
    pub energy: Option<u8>,
    pub summary: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodayDashboard {
    pub date: String,
    pub checkin: DailyCheckin,
    pub habits: Vec<HabitTodayView>,
    pub due_count: u32,
    pub completed_due_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeatmapDay {
    pub date: String,
    pub completed_count: u32,
    pub due_count: u32,
    pub ratio: f64,
    pub mood: Option<u8>,
    pub energy: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body_md: String,
    pub tags: Vec<String>,
    pub date: Option<String>,
    pub habit_id: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertNoteInput {
    pub id: Option<String>,
    pub title: String,
    pub body_md: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub date: Option<String>,
    pub habit_id: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct NoteFilter {
    pub tag: Option<String>,
    pub date: Option<String>,
    pub habit_id: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteHit {
    pub note: Note,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppExport {
    pub version: u32,
    pub exported_at: i64,
    pub habits: Vec<Habit>,
    pub habit_logs: Vec<HabitLog>,
    pub daily_checkins: Vec<DailyCheckin>,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportStats {
    pub habits: usize,
    pub habit_logs: usize,
    pub daily_checkins: usize,
    pub notes: usize,
}
