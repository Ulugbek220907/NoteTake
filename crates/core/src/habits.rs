use crate::db::CoreDb;
use crate::error::{CoreError, Result};
use crate::models::{
    CreateHabitInput, Habit, HabitKind, HabitLog, HabitTodayView, HeatmapDay, ScheduleKind,
    TodayDashboard, UpdateHabitInput,
};
use crate::notes::validate_date;
use chrono::{Datelike, Duration, IsoWeek, Local, NaiveDate, TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

fn validate_schedule(schedule: &ScheduleKind) -> Result<()> {
    match schedule {
        ScheduleKind::Daily => Ok(()),
        ScheduleKind::Weekdays { days } => {
            if days.is_empty() || days.iter().any(|d| !(1..=7).contains(d)) {
                return Err(CoreError::Validation(
                    "weekday schedule must contain days in 1..=7".into(),
                ));
            }
            Ok(())
        }
        ScheduleKind::TimesPerWeek { target_count } => {
            if !(1..=7).contains(target_count) {
                return Err(CoreError::Validation(
                    "times_per_week target_count must be 1..=7".into(),
                ));
            }
            Ok(())
        }
    }
}

pub fn is_due_on_date(schedule: &ScheduleKind, date: NaiveDate) -> bool {
    match schedule {
        ScheduleKind::Daily => true,
        ScheduleKind::Weekdays { days } => {
            let wd = date.weekday().number_from_monday() as u8;
            days.contains(&wd)
        }
        ScheduleKind::TimesPerWeek { .. } => true,
    }
}

type DayTotals = HashMap<NaiveDate, (f64, i64)>;

fn local_date_from_ts(ts: i64) -> Option<NaiveDate> {
    Local.timestamp_opt(ts, 0).single().map(|dt| dt.date_naive())
}

fn met_target(habit: &Habit, value: f64) -> bool {
    value + 1e-6 >= habit.target_value
}

fn done_on(habit: &Habit, logs: Option<&DayTotals>, date: NaiveDate) -> bool {
    logs.and_then(|m| m.get(&date))
        .map(|(v, _)| met_target(habit, *v))
        .unwrap_or(false)
}

/// First day a habit can count as due: the local creation date, or an earlier
/// back-filled log date. Days before this are not counted against the user.
pub fn habit_start_date(habit: &Habit, logs: Option<&DayTotals>) -> NaiveDate {
    let created = local_date_from_ts(habit.created_at).unwrap_or(NaiveDate::MIN);
    match logs.and_then(|m| m.keys().min().copied()) {
        Some(first) if first < created => first,
        _ => created,
    }
}

/// Whether `habit` is due on `date`, taking its start date and (for
/// times-per-week habits) completions earlier in the same week into account.
pub fn is_habit_due(habit: &Habit, logs: Option<&DayTotals>, date: NaiveDate) -> bool {
    if date < habit_start_date(habit, logs) {
        return false;
    }
    match &habit.schedule {
        ScheduleKind::TimesPerWeek { target_count } => {
            if done_on(habit, logs, date) {
                return true;
            }
            let monday = date - Duration::days(i64::from(date.weekday().num_days_from_monday()));
            let mut done_before = 0u32;
            let mut d = monday;
            while d < date {
                if done_on(habit, logs, d) {
                    done_before += 1;
                }
                d += Duration::days(1);
            }
            done_before < *target_count
        }
        other => is_due_on_date(other, date),
    }
}

fn normalized_unit(kind: HabitKind, unit: &str) -> String {
    // Timer logs are always stored in minutes, so the unit is fixed.
    if kind == HabitKind::Timer {
        "min".to_string()
    } else {
        unit.trim().to_string()
    }
}

fn row_to_habit(row: &rusqlite::Row<'_>) -> rusqlite::Result<Habit> {
    let kind_str: String = row.get(3)?;
    let sched_json: String = row.get(6)?;
    let archived_int: i64 = row.get(8)?;
    Ok(Habit {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        kind: HabitKind::from_str(&kind_str).unwrap_or(HabitKind::Boolean),
        target_value: row.get(4)?,
        unit: row.get(5)?,
        schedule: serde_json::from_str(&sched_json).unwrap_or(ScheduleKind::Daily),
        color: row.get(7)?,
        archived: archived_int != 0,
        created_at: row.get(9)?,
    })
}

fn row_to_log(row: &rusqlite::Row<'_>) -> rusqlite::Result<HabitLog> {
    Ok(HabitLog {
        id: row.get(0)?,
        habit_id: row.get(1)?,
        date: row.get(2)?,
        value: row.get(3)?,
        duration_secs: row.get(4)?,
        note_id: row.get(5)?,
        logged_at: row.get(6)?,
    })
}

impl CoreDb {
    pub fn create_habit(&mut self, input: CreateHabitInput) -> Result<Habit> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::Validation("habit name cannot be empty".into()));
        }
        if input.target_value <= 0.0 || !input.target_value.is_finite() {
            return Err(CoreError::Validation(
                "target_value must be positive".into(),
            ));
        }
        validate_schedule(&input.schedule)?;

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().timestamp();
        let target = if input.kind == HabitKind::Boolean {
            1.0
        } else {
            input.target_value
        };
        let sched_json = serde_json::to_string(&input.schedule)?;

        self.conn.execute(
            "
            INSERT INTO habits (id, name, description, kind, target_value, unit, schedule_json, color, archived, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9)
            ",
            params![
                id,
                name,
                input.description.trim(),
                input.kind.as_str(),
                target,
                normalized_unit(input.kind, &input.unit),
                sched_json,
                input.color.trim(),
                now
            ],
        )?;

        self.get_habit(&id)
    }

    pub fn update_habit(&mut self, input: UpdateHabitInput) -> Result<Habit> {
        let existing = self.get_habit(&input.id)?;
        let name = input
            .name
            .map(|s| s.trim().to_string())
            .unwrap_or(existing.name);
        if name.is_empty() {
            return Err(CoreError::Validation("habit name cannot be empty".into()));
        }
        let target_value = if existing.kind == HabitKind::Boolean {
            1.0
        } else {
            input.target_value.unwrap_or(existing.target_value)
        };
        if target_value <= 0.0 || !target_value.is_finite() {
            return Err(CoreError::Validation(
                "target_value must be positive".into(),
            ));
        }
        let schedule = input.schedule.unwrap_or(existing.schedule);
        validate_schedule(&schedule)?;
        let sched_json = serde_json::to_string(&schedule)?;

        self.conn.execute(
            "
            UPDATE habits SET
                name = ?2,
                description = ?3,
                target_value = ?4,
                unit = ?5,
                schedule_json = ?6,
                color = ?7,
                archived = ?8
            WHERE id = ?1
            ",
            params![
                input.id,
                name,
                input
                    .description
                    .map(|s| s.trim().to_string())
                    .unwrap_or(existing.description),
                target_value,
                normalized_unit(
                    existing.kind,
                    &input.unit.unwrap_or_else(|| existing.unit.clone()),
                ),
                sched_json,
                input
                    .color
                    .map(|s| s.trim().to_string())
                    .unwrap_or(existing.color),
                i64::from(input.archived.unwrap_or(existing.archived)),
            ],
        )?;

        self.get_habit(&input.id)
    }

    pub fn delete_habit(&mut self, habit_id: &str) -> Result<()> {
        let changed = self
            .conn
            .execute("DELETE FROM habits WHERE id = ?1", params![habit_id])?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("habit '{habit_id}' not found")));
        }
        Ok(())
    }

    pub fn get_habit(&self, habit_id: &str) -> Result<Habit> {
        self.conn
            .query_row(
                "
                SELECT id, name, description, kind, target_value, unit, schedule_json, color, archived, created_at
                FROM habits WHERE id = ?1
                ",
                params![habit_id],
                row_to_habit,
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("habit '{habit_id}' not found")))
    }

    pub fn list_habits(&self, include_archived: bool) -> Result<Vec<Habit>> {
        let sql = if include_archived {
            "SELECT id, name, description, kind, target_value, unit, schedule_json, color, archived, created_at
             FROM habits ORDER BY archived ASC, created_at ASC"
        } else {
            "SELECT id, name, description, kind, target_value, unit, schedule_json, color, archived, created_at
             FROM habits WHERE archived = 0 ORDER BY created_at ASC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([], row_to_habit)?;
        let mut habits = Vec::new();
        for row in rows {
            habits.push(row?);
        }
        Ok(habits)
    }

    pub fn toggle_boolean_habit(&mut self, habit_id: &str, date: &str) -> Result<bool> {
        validate_date(date)?;
        let habit = self.get_habit(habit_id)?;
        let current_sum: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(value), 0.0) FROM habit_logs WHERE habit_id = ?1 AND date = ?2",
            params![habit_id, date],
            |r| r.get(0),
        )?;

        if current_sum + 1e-6 >= habit.target_value {
            self.conn.execute(
                "DELETE FROM habit_logs WHERE habit_id = ?1 AND date = ?2",
                params![habit_id, date],
            )?;
            Ok(false)
        } else {
            self.log_habit(habit_id, date, habit.target_value, 0, None)?;
            Ok(true)
        }
    }

    pub fn log_habit(
        &mut self,
        habit_id: &str,
        date: &str,
        value: f64,
        duration_secs: i64,
        note_id: Option<&str>,
    ) -> Result<HabitLog> {
        validate_date(date)?;
        let _habit = self.get_habit(habit_id)?;
        if !value.is_finite() || value < 0.0 {
            return Err(CoreError::Validation("log value must be >= 0".into()));
        }

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().timestamp();
        self.conn.execute(
            "
            INSERT INTO habit_logs (id, habit_id, date, value, duration_secs, note_id, logged_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ",
            params![id, habit_id, date, value, duration_secs.max(0), note_id, now],
        )?;

        self.conn
            .query_row(
                "SELECT id, habit_id, date, value, duration_secs, note_id, logged_at FROM habit_logs WHERE id = ?1",
                params![id],
                row_to_log,
            )
            .map_err(Into::into)
    }

    pub fn clear_habit_logs_for_date(&mut self, habit_id: &str, date: &str) -> Result<()> {
        validate_date(date)?;
        self.conn.execute(
            "DELETE FROM habit_logs WHERE habit_id = ?1 AND date = ?2",
            params![habit_id, date],
        )?;
        Ok(())
    }

    pub fn start_timer(&mut self, habit_id: &str, now_secs: Option<i64>) -> Result<i64> {
        let _habit = self.get_habit(habit_id)?;
        let started_at = now_secs.unwrap_or_else(|| Utc::now().timestamp());
        self.conn.execute(
            "
            INSERT INTO active_timers (habit_id, started_at)
            VALUES (?1, ?2)
            ON CONFLICT(habit_id) DO UPDATE SET started_at = excluded.started_at
            ",
            params![habit_id, started_at],
        )?;
        Ok(started_at)
    }

    pub fn cancel_timer(&mut self, habit_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM active_timers WHERE habit_id = ?1",
            params![habit_id],
        )?;
        Ok(())
    }

    pub fn stop_timer(
        &mut self,
        habit_id: &str,
        date: &str,
        now_secs: Option<i64>,
    ) -> Result<HabitLog> {
        validate_date(date)?;
        let _habit = self.get_habit(habit_id)?;
        let end_secs = now_secs.unwrap_or_else(|| Utc::now().timestamp());

        let tx = self.conn.transaction()?;
        let started_at: i64 = tx
            .query_row(
                "SELECT started_at FROM active_timers WHERE habit_id = ?1",
                params![habit_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("no active timer for '{habit_id}'")))?;

        let elapsed_secs = (end_secs - started_at).max(1);
        let minutes = (elapsed_secs as f64) / 60.0;
        let log_id = Uuid::new_v4().to_string();

        tx.execute(
            "
            INSERT INTO habit_logs (id, habit_id, date, value, duration_secs, note_id, logged_at)
            VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6)
            ",
            params![log_id, habit_id, date, minutes, elapsed_secs, end_secs],
        )?;
        tx.execute(
            "DELETE FROM active_timers WHERE habit_id = ?1",
            params![habit_id],
        )?;
        tx.commit()?;

        self.conn
            .query_row(
                "SELECT id, habit_id, date, value, duration_secs, note_id, logged_at FROM habit_logs WHERE id = ?1",
                params![log_id],
                row_to_log,
            )
            .map_err(Into::into)
    }

    pub fn list_all_logs(&self) -> Result<Vec<HabitLog>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, habit_id, date, value, duration_secs, note_id, logged_at FROM habit_logs ORDER BY date ASC, logged_at ASC",
        )?;
        let rows = stmt.query_map([], row_to_log)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    fn load_active_timers_map(&self) -> Result<HashMap<String, i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT habit_id, started_at FROM active_timers")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut map = HashMap::new();
        for r in rows {
            let (id, ts) = r?;
            map.insert(id, ts);
        }
        Ok(map)
    }

    /// Aggregates all logs into `(habit_id -> (date -> (sum_value, sum_duration_secs)))`.
    fn load_logs_grouped(&self) -> Result<HashMap<String, DayTotals>> {
        let mut stmt = self.conn.prepare(
            "SELECT habit_id, date, SUM(value), SUM(duration_secs) FROM habit_logs GROUP BY habit_id, date",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;

        let mut map: HashMap<String, DayTotals> = HashMap::new();
        for r in rows {
            let (hid, date_str, val, dur) = r?;
            if let Ok(d) = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d") {
                map.entry(hid).or_default().insert(d, (val, dur));
            }
        }
        Ok(map)
    }

    pub fn get_today_dashboard(&self, date: &str) -> Result<TodayDashboard> {
        let target_date = validate_date(date)?;
        let checkin = self.get_checkin(date)?;
        let habits = self.list_habits(false)?;
        let timers = self.load_active_timers_map()?;
        let grouped = self.load_logs_grouped()?;
        let week_start = target_date
            - Duration::days(i64::from(target_date.weekday().num_days_from_monday()));
        let week_end = week_start + Duration::days(6);

        let mut views = Vec::with_capacity(habits.len());
        let mut due_count = 0u32;
        let mut completed_due_count = 0u32;

        for habit in habits {
            let habit_logs = grouped.get(&habit.id);
            let (today_value, today_duration_secs) = habit_logs
                .and_then(|m| m.get(&target_date))
                .copied()
                .unwrap_or((0.0, 0));

            let completed_today = met_target(&habit, today_value);
            let due_today = is_habit_due(&habit, habit_logs, target_date);
            if due_today {
                due_count += 1;
                if completed_today {
                    completed_due_count += 1;
                }
            }

            let weekly_completions = habit_logs
                .map(|m| {
                    m.iter()
                        .filter(|(d, (v, _))| {
                            **d >= week_start && **d <= week_end && *v + 1e-6 >= habit.target_value
                        })
                        .count() as u32
                })
                .unwrap_or(0);

            let (current_streak, best_streak) =
                compute_streaks(&habit, habit_logs, target_date);

            views.push(HabitTodayView {
                active_timer_started_at: timers.get(&habit.id).copied(),
                habit,
                due_today,
                today_value,
                today_duration_secs,
                completed_today,
                current_streak,
                best_streak,
                weekly_completions,
            });
        }

        Ok(TodayDashboard {
            date: date.to_string(),
            checkin,
            habits: views,
            due_count,
            completed_due_count,
        })
    }

    pub fn get_heatmap(&self, end_date: &str, days: u32) -> Result<Vec<HeatmapDay>> {
        let end = validate_date(end_date)?;
        let span = days.clamp(7, 366);
        let habits = self.list_habits(false)?;
        let grouped = self.load_logs_grouped()?;

        let mut checkins_map: HashMap<String, (Option<u8>, Option<u8>)> = HashMap::new();
        for c in self.list_checkins()? {
            checkins_map.insert(c.date, (c.mood, c.energy));
        }

        let mut result = Vec::with_capacity(span as usize);
        for offset in (0..span).rev() {
            let d = end - Duration::days(i64::from(offset));
            let d_str = d.format("%Y-%m-%d").to_string();
            let mut due_count = 0u32;
            let mut completed_count = 0u32;

            for h in &habits {
                let logs = grouped.get(&h.id);
                if is_habit_due(h, logs, d) {
                    due_count += 1;
                    if done_on(h, logs, d) {
                        completed_count += 1;
                    }
                }
            }

            let ratio = if due_count == 0 {
                0.0
            } else {
                f64::from(completed_count) / f64::from(due_count)
            };
            let (mood, energy) = checkins_map.get(&d_str).copied().unwrap_or((None, None));
            result.push(HeatmapDay {
                date: d_str,
                completed_count,
                due_count,
                ratio,
                mood,
                energy,
            });
        }

        Ok(result)
    }
}

pub fn compute_streaks(
    habit: &Habit,
    logs_by_date: Option<&DayTotals>,
    today: NaiveDate,
) -> (u32, u32) {
    let Some(map) = logs_by_date else {
        return (0, 0);
    };

    let done_dates: HashSet<NaiveDate> = map
        .iter()
        .filter(|(_, (v, _))| *v + 1e-6 >= habit.target_value)
        .map(|(d, _)| *d)
        .collect();

    if done_dates.is_empty() {
        return (0, 0);
    }

    match &habit.schedule {
        ScheduleKind::Daily => {
            let mut current = 0u32;
            let mut cursor = if done_dates.contains(&today) {
                today
            } else {
                today - Duration::days(1)
            };
            while done_dates.contains(&cursor) {
                current += 1;
                cursor -= Duration::days(1);
            }

            let min_date = *done_dates.iter().min().unwrap();
            let mut best = 0u32;
            let mut run = 0u32;
            let mut d = min_date;
            while d <= today {
                if done_dates.contains(&d) {
                    run += 1;
                    best = best.max(run);
                } else {
                    run = 0;
                }
                d += Duration::days(1);
            }
            (current, best.max(current))
        }
        ScheduleKind::Weekdays { days } => {
            let mut current = 0u32;
            let mut cursor = today;
            let min_date = *done_dates.iter().min().unwrap();
            let mut started = false;
            while cursor >= min_date {
                let wd = cursor.weekday().number_from_monday() as u8;
                if days.contains(&wd) {
                    if done_dates.contains(&cursor) {
                        current += 1;
                        started = true;
                    } else if cursor == today && !started {
                        // Today isn't logged yet; keep checking prior scheduled days
                    } else {
                        break;
                    }
                }
                cursor -= Duration::days(1);
            }

            let mut best = 0u32;
            let mut run = 0u32;
            let mut d = min_date;
            while d <= today {
                let wd = d.weekday().number_from_monday() as u8;
                if days.contains(&wd) {
                    if done_dates.contains(&d) {
                        run += 1;
                        best = best.max(run);
                    } else {
                        run = 0;
                    }
                }
                d += Duration::days(1);
            }
            (current, best.max(current))
        }
        ScheduleKind::TimesPerWeek { target_count } => {
            let mut week_counts: HashMap<IsoWeek, u32> = HashMap::new();
            for d in &done_dates {
                *week_counts.entry(d.iso_week()).or_insert(0) += 1;
            }

            let monday = |d: NaiveDate| {
                d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
            };

            let this_monday = monday(today);
            let min_monday = monday(*done_dates.iter().min().unwrap());

            let mut current = 0u32;
            let mut w_mon = this_monday;
            let mut first = true;
            while w_mon >= min_monday {
                let count = week_counts.get(&w_mon.iso_week()).copied().unwrap_or(0);
                if count >= *target_count {
                    current += 1;
                } else if first {
                    // Current week still in progress
                } else {
                    break;
                }
                first = false;
                w_mon -= Duration::days(7);
            }

            let mut best = 0u32;
            let mut run = 0u32;
            let mut scan = min_monday;
            while scan <= this_monday {
                let count = week_counts.get(&scan.iso_week()).copied().unwrap_or(0);
                if count >= *target_count {
                    run += 1;
                    best = best.max(run);
                } else {
                    run = 0;
                }
                scan += Duration::days(7);
            }
            (current, best.max(current))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boolean_numeric_and_timer_habits_work_with_streaks() {
        let mut db = CoreDb::open_in_memory().unwrap();
        let meditation = db
            .create_habit(CreateHabitInput {
                name: "Meditate".into(),
                description: "".into(),
                kind: HabitKind::Timer,
                target_value: 10.0,
                unit: "min".into(),
                schedule: ScheduleKind::Daily,
                color: "#22c55e".into(),
            })
            .unwrap();

        let water = db
            .create_habit(CreateHabitInput {
                name: "Water".into(),
                description: "".into(),
                kind: HabitKind::Numeric,
                target_value: 2000.0,
                unit: "ml".into(),
                schedule: ScheduleKind::Daily,
                color: "#3b82f6".into(),
            })
            .unwrap();

        let read = db
            .create_habit(CreateHabitInput {
                name: "Read".into(),
                description: "".into(),
                kind: HabitKind::Boolean,
                target_value: 1.0,
                unit: "".into(),
                schedule: ScheduleKind::Daily,
                color: "#a855f7".into(),
            })
            .unwrap();

        // Log 3-day streak ending yesterday for Read
        db.toggle_boolean_habit(&read.id, "2026-11-27").unwrap();
        db.toggle_boolean_habit(&read.id, "2026-11-28").unwrap();
        db.toggle_boolean_habit(&read.id, "2026-11-29").unwrap();

        // Start & stop a 12-minute timer on 2026-11-30
        db.start_timer(&meditation.id, Some(1000)).unwrap();
        let log = db
            .stop_timer(&meditation.id, "2026-11-30", Some(1720))
            .unwrap();
        assert_eq!(log.duration_secs, 720);
        assert!((log.value - 12.0).abs() < 1e-6);

        // Numeric partial log
        db.log_habit(&water.id, "2026-11-30", 1250.0, 0, None)
            .unwrap();

        let dash = db.get_today_dashboard("2026-11-30").unwrap();
        let read_view = dash.habits.iter().find(|h| h.habit.id == read.id).unwrap();
        assert_eq!(read_view.current_streak, 3);
        assert!(!read_view.completed_today);

        let med_view = dash
            .habits
            .iter()
            .find(|h| h.habit.id == meditation.id)
            .unwrap();
        assert!(med_view.completed_today);
        assert_eq!(med_view.current_streak, 1);

        let water_view = dash.habits.iter().find(|h| h.habit.id == water.id).unwrap();
        assert!(!water_view.completed_today);
        assert_eq!(water_view.today_value, 1250.0);

        let heatmap = db.get_heatmap("2026-11-30", 7).unwrap();
        assert_eq!(heatmap.len(), 7);
    }

    #[test]
    fn times_per_week_is_not_due_once_weekly_target_met() {
        let mut db = CoreDb::open_in_memory().unwrap();
        let gym = db
            .create_habit(CreateHabitInput {
                name: "Gym".into(),
                description: "".into(),
                kind: HabitKind::Boolean,
                target_value: 1.0,
                unit: "".into(),
                schedule: ScheduleKind::TimesPerWeek { target_count: 2 },
                color: "#22c55e".into(),
            })
            .unwrap();
        // 2026-11-23 is a Monday.
        db.toggle_boolean_habit(&gym.id, "2026-11-23").unwrap();
        db.toggle_boolean_habit(&gym.id, "2026-11-24").unwrap();

        let wed = db.get_today_dashboard("2026-11-25").unwrap();
        assert!(!wed.habits[0].due_today);
        assert_eq!(wed.due_count, 0);

        let tue = db.get_today_dashboard("2026-11-24").unwrap();
        assert!(tue.habits[0].due_today && tue.habits[0].completed_today);

        let heat = db.get_heatmap("2026-11-29", 7).unwrap();
        let ratios: Vec<u32> = heat.iter().map(|d| d.due_count).collect();
        assert_eq!(ratios, vec![1, 1, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn heatmap_ignores_days_before_habit_existed() {
        let mut db = CoreDb::open_in_memory().unwrap();
        let h = db
            .create_habit(CreateHabitInput {
                name: "Read".into(),
                description: "".into(),
                kind: HabitKind::Boolean,
                target_value: 1.0,
                unit: "".into(),
                schedule: ScheduleKind::Daily,
                color: "#22c55e".into(),
            })
            .unwrap();
        db.toggle_boolean_habit(&h.id, "2020-01-10").unwrap();
        let heat = db.get_heatmap("2020-01-12", 7).unwrap();
        let due: Vec<u32> = heat.iter().map(|d| d.due_count).collect();
        assert_eq!(due, vec![0, 0, 0, 0, 1, 1, 1]);
    }

    #[test]
    fn timer_unit_is_always_minutes() {
        let mut db = CoreDb::open_in_memory().unwrap();
        let h = db
            .create_habit(CreateHabitInput {
                name: "Focus".into(),
                description: "".into(),
                kind: HabitKind::Timer,
                target_value: 25.0,
                unit: "hours".into(),
                schedule: ScheduleKind::Daily,
                color: "#22c55e".into(),
            })
            .unwrap();
        assert_eq!(h.unit, "min");
    }
}
