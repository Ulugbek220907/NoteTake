use crate::models::{HabitInsight, InsightsReport, WeeklySnapshot};
use anyhow::Result;
use chrono::{Duration, NaiveDate};
use mindhabit_core::notes::validate_date;
use mindhabit_core::{CoreDb, NoteFilter};
use std::collections::{HashMap, HashSet};

/// Deterministic, zero-heat Quantified-Self analytics engine.
/// Computes mood/energy correlations, streak alerts, and 7-day momentum.
pub fn generate_insights(db: &CoreDb, today_str: &str) -> Result<InsightsReport> {
    let today = validate_date(today_str)?;
    let dashboard = db.get_today_dashboard(today_str)?;
    let habits = db.list_habits(false)?;
    let logs = db.list_all_logs()?;
    let checkins = db.list_checkins()?;

    // Group log values by (habit_id, date)
    let mut habit_day_values: HashMap<String, HashMap<NaiveDate, (f64, i64)>> = HashMap::new();
    for log in logs {
        if let Ok(d) = NaiveDate::parse_from_str(&log.date, "%Y-%m-%d") {
            let entry = habit_day_values
                .entry(log.habit_id)
                .or_default()
                .entry(d)
                .or_insert((0.0, 0));
            entry.0 += log.value;
            entry.1 += log.duration_secs;
        }
    }

    let mut checkins_by_date: HashMap<NaiveDate, (Option<u8>, Option<u8>)> = HashMap::new();
    for c in checkins {
        if let Ok(d) = NaiveDate::parse_from_str(&c.date, "%Y-%m-%d") {
            checkins_by_date.insert(d, (c.mood, c.energy));
        }
    }

    // 1. 7-day vs prior 7-day snapshot
    let week_start = today - Duration::days(6);
    let prev_start = today - Duration::days(13);
    let heatmap_14 = db.get_heatmap(today_str, 14)?;

    let (mut curr_done, mut curr_due) = (0u32, 0u32);
    let (mut prev_done, mut prev_due) = (0u32, 0u32);
    let mut moods = Vec::new();
    let mut energies = Vec::new();

    for day in heatmap_14 {
        if let Ok(d) = NaiveDate::parse_from_str(&day.date, "%Y-%m-%d") {
            if d >= week_start {
                curr_done += day.completed_count;
                curr_due += day.due_count;
                if let Some(m) = day.mood {
                    moods.push(f64::from(m));
                }
                if let Some(e) = day.energy {
                    energies.push(f64::from(e));
                }
            } else if d >= prev_start {
                prev_done += day.completed_count;
                prev_due += day.due_count;
            }
        }
    }

    let completion_rate = if curr_due == 0 {
        0.0
    } else {
        f64::from(curr_done) / f64::from(curr_due)
    };
    let prev_completion_rate = if prev_due == 0 {
        0.0
    } else {
        f64::from(prev_done) / f64::from(prev_due)
    };

    let focus_secs: i64 = habit_day_values
        .values()
        .flat_map(|m| m.iter())
        .filter(|(d, _)| **d >= week_start && **d <= today)
        .map(|(_, (_, secs))| *secs)
        .sum();

    let all_notes = db.list_notes(NoteFilter {
        limit: Some(5000),
        ..Default::default()
    })?;
    // Note timestamps are UTC; the week boundary is local midnight.
    let week_start_epoch = week_start
        .and_hms_opt(0, 0, 0)
        .and_then(|dt| dt.and_local_timezone(chrono::Local).earliest())
        .map(|dt| dt.timestamp())
        .unwrap_or(0);
    let notes_written = all_notes
        .iter()
        .filter(|n| n.created_at >= week_start_epoch)
        .count();

    let snapshot = WeeklySnapshot {
        period_start: week_start.format("%Y-%m-%d").to_string(),
        period_end: today_str.to_string(),
        completion_rate,
        prev_completion_rate,
        avg_mood: mean(&moods),
        avg_energy: mean(&energies),
        focus_minutes: focus_secs / 60,
        notes_written,
    };

    let mut insights = Vec::new();

    // 2. Streak-at-risk alerts
    for hv in &dashboard.habits {
        if hv.due_today && !hv.completed_today && hv.current_streak >= 3 {
            insights.push(HabitInsight {
                category: "streak_risk".into(),
                habit_id: Some(hv.habit.id.clone()),
                habit_name: Some(hv.habit.name.clone()),
                title: format!("Protect your {}-day streak", hv.current_streak),
                message: format!(
                    "\"{}\" is due today and still open. Completing it keeps a {}-day streak alive.",
                    hv.habit.name, hv.current_streak
                ),
                impact_score: f64::from(hv.current_streak),
                sample_days: hv.current_streak as usize,
            });
        }
    }

    // 3. Mood & Energy correlation per habit
    for h in &habits {
        let done_dates: HashSet<NaiveDate> = habit_day_values
            .get(&h.id)
            .map(|m| {
                m.iter()
                    .filter(|(_, (v, _))| *v + 1e-6 >= h.target_value)
                    .map(|(d, _)| *d)
                    .collect()
            })
            .unwrap_or_default();

        let (mut mood_on, mut mood_off) = (Vec::new(), Vec::new());
        let (mut energy_on, mut energy_off) = (Vec::new(), Vec::new());

        for (&date, &(mood, energy)) in &checkins_by_date {
            let is_done = done_dates.contains(&date);
            if let Some(m) = mood {
                if is_done {
                    mood_on.push(f64::from(m));
                } else {
                    mood_off.push(f64::from(m));
                }
            }
            if let Some(e) = energy {
                if is_done {
                    energy_on.push(f64::from(e));
                } else {
                    energy_off.push(f64::from(e));
                }
            }
        }

        if mood_on.len() >= 3 && mood_off.len() >= 3 {
            if let (Some(on), Some(off)) = (mean(&mood_on), mean(&mood_off)) {
                let delta = on - off;
                if delta.abs() >= 0.35 {
                    let direction = if delta > 0.0 { "higher" } else { "lower" };
                    insights.push(HabitInsight {
                        category: "mood_correlation".into(),
                        habit_id: Some(h.id.clone()),
                        habit_name: Some(h.name.clone()),
                        title: format!("{} & Mood ({:+.2})", h.name, delta),
                        message: format!(
                            "Across {} check-ins, your mood averages {:.1}/5 on days you complete \"{}\" vs {:.1}/5 when skipped ({:.2} {direction}).",
                            mood_on.len() + mood_off.len(),
                            on,
                            h.name,
                            off,
                            delta.abs()
                        ),
                        impact_score: delta.abs() * 2.0,
                        sample_days: mood_on.len() + mood_off.len(),
                    });
                }
            }
        }

        if energy_on.len() >= 3 && energy_off.len() >= 3 {
            if let (Some(on), Some(off)) = (mean(&energy_on), mean(&energy_off)) {
                let delta = on - off;
                if delta.abs() >= 0.35 {
                    let direction = if delta > 0.0 { "higher" } else { "lower" };
                    insights.push(HabitInsight {
                        category: "energy_correlation".into(),
                        habit_id: Some(h.id.clone()),
                        habit_name: Some(h.name.clone()),
                        title: format!("{} & Energy ({:+.2})", h.name, delta),
                        message: format!(
                            "Your energy averages {:.1}/5 on days you complete \"{}\" vs {:.1}/5 otherwise ({:.2} {direction}).",
                            on,
                            h.name,
                            off,
                            delta.abs()
                        ),
                        impact_score: delta.abs() * 2.0,
                        sample_days: energy_on.len() + energy_off.len(),
                    });
                }
            }
        }
    }

    // 4. Weekly momentum note
    if curr_due > 0 && prev_due > 0 {
        let diff_pct = (completion_rate - prev_completion_rate) * 100.0;
        if diff_pct.abs() >= 10.0 {
            let trend = if diff_pct > 0.0 { "up" } else { "down" };
            insights.push(HabitInsight {
                category: "momentum".into(),
                habit_id: None,
                habit_name: None,
                title: format!("Weekly consistency {trend} {:.0}%", diff_pct.abs()),
                message: format!(
                    "7-day completion is {:.0}% compared to {:.0}% in the prior week.",
                    completion_rate * 100.0,
                    prev_completion_rate * 100.0
                ),
                impact_score: diff_pct.abs() / 15.0,
                sample_days: 14,
            });
        }
    }

    insights.sort_by(|a, b| b.impact_score.total_cmp(&a.impact_score));
    insights.truncate(12);

    Ok(InsightsReport { snapshot, insights })
}

fn mean(vals: &[f64]) -> Option<f64> {
    if vals.is_empty() {
        None
    } else {
        Some(vals.iter().sum::<f64>() / vals.len() as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mindhabit_core::{CreateHabitInput, HabitKind, ScheduleKind};

    #[test]
    fn detects_mood_correlation_and_streak_risk() {
        let mut db = CoreDb::open_in_memory().unwrap();
        let run = db
            .create_habit(CreateHabitInput {
                name: "Morning Run".into(),
                description: "".into(),
                kind: HabitKind::Boolean,
                target_value: 1.0,
                unit: "".into(),
                schedule: ScheduleKind::Daily,
                color: "#10b981".into(),
            })
            .unwrap();

        // 3 days completed with high mood, 3 days skipped with lower mood, plus streak ending yesterday
        for (d, done, mood) in [
            ("2026-11-23", false, 2),
            ("2026-11-24", false, 2),
            ("2026-11-25", false, 3),
            ("2026-11-27", true, 5),
            ("2026-11-28", true, 5),
            ("2026-11-29", true, 4),
        ] {
            if done {
                db.toggle_boolean_habit(&run.id, d).unwrap();
            }
            db.upsert_checkin(d, Some(mood), Some(mood), "").unwrap();
        }

        let report = generate_insights(&db, "2026-11-30").unwrap();
        assert!(report.insights.iter().any(|i| i.category == "streak_risk"));
        assert!(
            report
                .insights
                .iter()
                .any(|i| i.category == "mood_correlation")
        );
    }
}
