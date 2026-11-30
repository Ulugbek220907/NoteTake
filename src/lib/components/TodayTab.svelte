<script lang="ts">
  import { api, formatDuration, shiftIsoDate, todayIsoDate } from "$lib/api";
  import type { HabitTodayView, TodayDashboard } from "$lib/types";
  import { onDestroy, onMount } from "svelte";

  interface Props {
    selectedDate: string;
    onDateChange: (nextDate: string) => void;
    onOpenNewNote: (date: string, habitId?: string | null) => void;
    onError: (msg: string) => void;
  }

  let { selectedDate, onDateChange, onOpenNewNote, onError }: Props = $props();

  let dashboard = $state<TodayDashboard | null>(null);
  let loading = $state(false);
  let summaryDraft = $state("");
  let moodDraft = $state<number | null>(null);
  let energyDraft = $state<number | null>(null);
  let savingCheckin = $state(false);
  let customAmounts = $state<Record<string, string>>({});
  let nowEpoch = $state(Math.floor(Date.now() / 1000));
  let tickTimer: ReturnType<typeof setInterval> | null = null;

  const moodLabels = ["😞", "😕", "😐", "🙂", "😄"];
  const energyLabels = ["🪫", "🔋1", "🔋2", "⚡3", "🚀4", "🔥5"];

  export async function refresh() {
    loading = true;
    try {
      const data = await api.getTodayDashboard(selectedDate);
      dashboard = data;
      moodDraft = data.checkin.mood;
      energyDraft = data.checkin.energy;
      summaryDraft = data.checkin.summary;
    } catch (e) {
      onError(String(e));
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    selectedDate;
    refresh();
  });

  onMount(() => {
    tickTimer = setInterval(() => {
      nowEpoch = Math.floor(Date.now() / 1000);
    }, 1000);
  });

  onDestroy(() => {
    if (tickTimer) clearInterval(tickTimer);
  });

  async function saveCheckin(nextMood = moodDraft, nextEnergy = energyDraft, nextSummary = summaryDraft) {
    moodDraft = nextMood;
    energyDraft = nextEnergy;
    savingCheckin = true;
    try {
      await api.upsertCheckin(selectedDate, nextMood, nextEnergy, nextSummary);
      await refresh();
    } catch (e) {
      onError(String(e));
    } finally {
      savingCheckin = false;
    }
  }

  async function toggleBoolean(hv: HabitTodayView) {
    try {
      await api.toggleBooleanHabit(hv.habit.id, selectedDate);
      await refresh();
    } catch (e) {
      onError(String(e));
    }
  }

  async function addNumeric(hv: HabitTodayView, delta: number) {
    if (!Number.isFinite(delta) || delta <= 0) return;
    try {
      await api.logHabit(hv.habit.id, selectedDate, delta, 0, null);
      customAmounts[hv.habit.id] = "";
      await refresh();
    } catch (e) {
      onError(String(e));
    }
  }

  async function resetTodayHabit(hv: HabitTodayView) {
    try {
      await api.clearHabitLogsForDate(hv.habit.id, selectedDate);
      await refresh();
    } catch (e) {
      onError(String(e));
    }
  }

  async function handleStartTimer(hv: HabitTodayView) {
    try {
      await api.startTimer(hv.habit.id);
      await refresh();
    } catch (e) {
      onError(String(e));
    }
  }

  async function handleStopTimer(hv: HabitTodayView) {
    try {
      await api.stopTimer(hv.habit.id, selectedDate);
      await refresh();
    } catch (e) {
      onError(String(e));
    }
  }

  async function handleCancelTimer(hv: HabitTodayView) {
    try {
      await api.cancelTimer(hv.habit.id);
      await refresh();
    } catch (e) {
      onError(String(e));
    }
  }

  function progressPct(hv: HabitTodayView): number {
    if (hv.habit.target_value <= 0) return 0;
    return Math.min(100, Math.round((hv.today_value / hv.habit.target_value) * 100));
  }

  function formatNumber(n: number): string {
    return Number.isInteger(n) ? String(n) : n.toFixed(1);
  }
</script>

<div class="card">
  <div class="between">
    <button class="btn btn-sm" onclick={() => onDateChange(shiftIsoDate(selectedDate, -1))}>
      ◀
    </button>
    <div style="text-align: center;">
      <div style="font-weight: 700; font-size: 1.02rem;">
        {selectedDate === todayIsoDate() ? "Today" : selectedDate}
      </div>
      {#if dashboard}
        <div class="small muted">
          {dashboard.completed_due_count} / {dashboard.due_count} due habits done
        </div>
      {/if}
    </div>
    <div class="row">
      {#if selectedDate !== todayIsoDate()}
        <button class="btn btn-sm" onclick={() => onDateChange(todayIsoDate())}>Now</button>
      {/if}
      <button class="btn btn-sm" onclick={() => onDateChange(shiftIsoDate(selectedDate, 1))}>
        ▶
      </button>
    </div>
  </div>
</div>

<div class="card">
  <div class="between" style="margin-bottom: 10px;">
    <h2 class="card-title" style="margin: 0;">Daily Mood &amp; Energy</h2>
    {#if savingCheckin}
      <span class="pill pill-accent">Saving…</span>
    {/if}
  </div>

  <div style="display: flex; flex-direction: column; gap: 10px;">
    <div>
      <div class="small muted" style="margin-bottom: 5px;">Mood</div>
      <div class="row" style="display: grid; grid-template-columns: repeat(5, 1fr); gap: 6px;">
        {#each [1, 2, 3, 4, 5] as lvl}
          <button
            class="btn btn-sm"
            style={moodDraft === lvl
              ? "background: var(--accent-soft); border-color: var(--accent); color: #fff;"
              : ""}
            onclick={() => saveCheckin(moodDraft === lvl ? null : lvl, energyDraft, summaryDraft)}
          >
            {moodLabels[lvl - 1]} {lvl}
          </button>
        {/each}
      </div>
    </div>

    <div>
      <div class="small muted" style="margin-bottom: 5px;">Energy</div>
      <div class="row" style="display: grid; grid-template-columns: repeat(5, 1fr); gap: 6px;">
        {#each [1, 2, 3, 4, 5] as lvl}
          <button
            class="btn btn-sm"
            style={energyDraft === lvl
              ? "background: var(--success-soft); border-color: var(--success); color: #fff;"
              : ""}
            onclick={() => saveCheckin(moodDraft, energyDraft === lvl ? null : lvl, summaryDraft)}
          >
            {energyLabels[lvl]}
          </button>
        {/each}
      </div>
    </div>

    <div class="row">
      <input
        class="input"
        placeholder="Quick reflection for the day…"
        bind:value={summaryDraft}
        onblur={() => saveCheckin(moodDraft, energyDraft, summaryDraft)}
        onkeydown={(e) => {
          if (e.key === "Enter") saveCheckin(moodDraft, energyDraft, summaryDraft);
        }}
      />
      <button class="btn btn-sm" onclick={() => onOpenNewNote(selectedDate, null)}>+ Note</button>
    </div>
  </div>
</div>

{#if loading && !dashboard}
  <div class="card muted">Loading habits…</div>
{:else if dashboard && dashboard.habits.length === 0}
  <div class="card" style="text-align: center; padding: 24px 16px;">
    <div style="font-weight: 600; margin-bottom: 6px;">No habits yet</div>
    <div class="small muted">Open the Habits tab below to create your first boolean, numeric, or timer habit.</div>
  </div>
{:else if dashboard}
  {#each dashboard.habits as hv (hv.habit.id)}
    <div
      class="card"
      style={`border-left: 4px solid ${hv.habit.color || "#6366f1"}; opacity: ${hv.due_today ? 1 : 0.72};`}
    >
      <div class="between">
        <div style="min-width: 0; flex: 1;">
          <div class="row wrap">
            <span style="font-weight: 700; font-size: 0.98rem;">{hv.habit.name}</span>
            {#if hv.current_streak > 0}
              <span class="pill pill-warning">🔥 {hv.current_streak}d</span>
            {/if}
            {#if !hv.due_today}
              <span class="pill">Rest day</span>
            {/if}
          </div>
          {#if hv.habit.description}
            <div class="small muted" style="margin-top: 2px;">{hv.habit.description}</div>
          {/if}
        </div>

        {#if hv.habit.kind === "boolean"}
          <button
            class="btn"
            style={hv.completed_today
              ? "background: var(--success); border-color: var(--success); color: #052e16; min-width: 78px;"
              : "min-width: 78px;"}
            onclick={() => toggleBoolean(hv)}
          >
            {hv.completed_today ? "✓ Done" : "Check"}
          </button>
        {:else}
          <button
            class="btn btn-sm"
            title="Write a note linked to this habit"
            onclick={() => onOpenNewNote(selectedDate, hv.habit.id)}
          >
            📝
          </button>
        {/if}
      </div>

      {#if hv.habit.kind === "numeric"}
        <div style="margin-top: 10px;">
          <div class="between small muted" style="margin-bottom: 5px;">
            <span>
              {formatNumber(hv.today_value)} / {formatNumber(hv.habit.target_value)} {hv.habit.unit}
            </span>
            <span>{progressPct(hv)}%</span>
          </div>
          <div
            style="height: 8px; background: var(--bg-input); border-radius: 999px; overflow: hidden; margin-bottom: 10px;"
          >
            <div
              style={`height: 100%; width: ${progressPct(hv)}%; background: ${hv.completed_today ? "var(--success)" : hv.habit.color}; transition: width 0.2s;`}
            ></div>
          </div>
          <div class="row wrap">
            <button class="btn btn-sm" onclick={() => addNumeric(hv, 1)}>+1</button>
            <button
              class="btn btn-sm"
              onclick={() => addNumeric(hv, Math.max(1, Math.round(hv.habit.target_value / 4)))}
            >
              +{Math.max(1, Math.round(hv.habit.target_value / 4))}
            </button>
            <input
              class="input"
              style="max-width: 92px; padding: 5px 8px; font-size: 0.82rem;"
              type="number"
              min="0"
              step="any"
              placeholder="Amount"
              bind:value={customAmounts[hv.habit.id]}
            />
            <button
              class="btn btn-sm btn-primary"
              onclick={() => addNumeric(hv, Number(customAmounts[hv.habit.id]))}
            >
              Add
            </button>
            {#if hv.today_value > 0}
              <button class="btn btn-sm" onclick={() => resetTodayHabit(hv)}>Reset</button>
            {/if}
          </div>
        </div>
      {:else if hv.habit.kind === "timer"}
        <div style="margin-top: 10px;">
          <div class="between small muted" style="margin-bottom: 6px;">
            <span>
              Logged: {formatDuration(hv.today_duration_secs)} ({formatNumber(hv.today_value)} / {formatNumber(hv.habit.target_value)} {hv.habit.unit || "min"})
            </span>
            <span>{progressPct(hv)}%</span>
          </div>
          <div
            style="height: 8px; background: var(--bg-input); border-radius: 999px; overflow: hidden; margin-bottom: 10px;"
          >
            <div
              style={`height: 100%; width: ${progressPct(hv)}%; background: ${hv.completed_today ? "var(--success)" : hv.habit.color};`}
            ></div>
          </div>

          {#if hv.active_timer_started_at !== null}
            <div class="between" style="background: var(--bg-input); padding: 8px 10px; border-radius: 10px;">
              <span style="font-family: ui-monospace, monospace; font-weight: 700; font-size: 1.05rem; color: #86efac;">
                ⏱ {formatDuration(nowEpoch - hv.active_timer_started_at)}
              </span>
              <div class="row">
                <button class="btn btn-sm btn-success" onclick={() => handleStopTimer(hv)}>
                  Stop &amp; Log
                </button>
                <button class="btn btn-sm btn-danger" onclick={() => handleCancelTimer(hv)}>
                  Cancel
                </button>
              </div>
            </div>
          {:else}
            <div class="row wrap">
              <button class="btn btn-sm btn-primary" onclick={() => handleStartTimer(hv)}>
                ▶ Start Timer
              </button>
              <button
                class="btn btn-sm"
                onclick={() => api.logHabit(hv.habit.id, selectedDate, 5, 300, null).then(refresh)}
              >
                +5 min
              </button>
              {#if hv.today_duration_secs > 0}
                <button class="btn btn-sm" onclick={() => resetTodayHabit(hv)}>Reset</button>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/each}
{/if}
