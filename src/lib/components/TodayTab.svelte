<script lang="ts">
  import {
    api,
    formatDuration,
    formatLongDate,
    formatNumber,
    isoFromEpoch,
    parseIso,
    relativeDayLabel,
    shiftIsoDate,
    weekDates,
  } from "$lib/api";
  import type { HabitTodayView, HeatmapDay, TodayDashboard } from "$lib/types";
  import { confirmAction, haptic, showError } from "$lib/ui.svelte";
  import { onMount, untrack } from "svelte";
  import Icon from "./Icon.svelte";
  import NavHeader from "./NavHeader.svelte";
  import Ring from "./Ring.svelte";
  import Sheet from "./Sheet.svelte";

  interface Props {
    today: string;
    selectedDate: string;
    onOpenNewNote: (date: string, habitId?: string | null) => void;
  }

  let { today, selectedDate = $bindable(), onOpenNewNote }: Props = $props();

  const MOODS = [
    { value: 1, label: "Awful", color: "var(--red)" },
    { value: 2, label: "Bad", color: "var(--orange)" },
    { value: 3, label: "Okay", color: "var(--yellow)" },
    { value: 4, label: "Good", color: "var(--teal)" },
    { value: 5, label: "Great", color: "var(--green)" },
  ];
  const ENERGY_LABELS = ["Drained", "Low", "Steady", "High", "Charged"];
  const DOW = ["M", "T", "W", "T", "F", "S", "S"];

  let dashboard = $state<TodayDashboard | null>(null);
  let weekDays = $state<Record<string, HeatmapDay>>({});
  let loading = $state(true);
  let summaryDraft = $state("");
  let nowEpoch = $state(Math.floor(Date.now() / 1000));
  let sheetHabitId = $state<string | null>(null);
  let customAmount = $state("");
  let busy = $state(false);
  let reqId = 0;

  const isToday = $derived(selectedDate === today);
  const week = $derived(weekDates(selectedDate));
  const canGoForward = $derived(week[6] < today);
  const dueHabits = $derived(dashboard?.habits.filter((h) => h.due_today) ?? []);
  const otherHabits = $derived(dashboard?.habits.filter((h) => !h.due_today) ?? []);
  const sheetHabit = $derived(dashboard?.habits.find((h) => h.habit.id === sheetHabitId) ?? null);
  const focusSecs = $derived(
    dashboard?.habits.reduce((sum, h) => sum + (h.habit.kind === "timer" ? h.today_duration_secs : 0), 0) ??
      0,
  );
  const hasTimers = $derived(dashboard?.habits.some((h) => h.habit.kind === "timer") ?? false);

  $effect(() => {
    const date = selectedDate;
    const t = today;
    untrack(() => load(date, t));
  });

  onMount(() => {
    const timer = setInterval(() => (nowEpoch = Math.floor(Date.now() / 1000)), 1000);
    return () => clearInterval(timer);
  });

  async function load(date: string, t: string) {
    const id = ++reqId;
    try {
      const days = weekDates(date);
      const end = days[6] < t ? days[6] : t;
      const span = Math.max(1, Math.round((parseIso(end).getTime() - parseIso(days[0]).getTime()) / 86_400_000) + 1);
      const [data, heat] = await Promise.all([
        api.getTodayDashboard(date),
        api.getHeatmap(end, 7),
      ]);
      if (id !== reqId) return;
      dashboard = data;
      summaryDraft = data.checkin.summary;
      const map: Record<string, HeatmapDay> = {};
      for (const d of heat.slice(-span)) map[d.date] = d;
      weekDays = map;
    } catch (e) {
      if (id === reqId) showError(e);
    } finally {
      if (id === reqId) loading = false;
    }
  }

  function refresh() {
    return load(selectedDate, today);
  }

  function selectDate(date: string) {
    if (date > today) return;
    selectedDate = date;
  }

  function shiftWeek(delta: number) {
    const next = shiftIsoDate(selectedDate, delta * 7);
    selectDate(next > today ? today : next);
  }

  async function saveCheckin(mood: number | null, energy: number | null, summary: string) {
    if (!dashboard) return;
    const prev = dashboard.checkin;
    dashboard.checkin = { ...prev, mood, energy, summary };
    try {
      dashboard.checkin = await api.upsertCheckin(selectedDate, mood, energy, summary);
    } catch (e) {
      if (dashboard) dashboard.checkin = prev;
      showError(e);
    }
  }

  function setMood(v: number) {
    if (!dashboard) return;
    haptic();
    const c = dashboard.checkin;
    saveCheckin(c.mood === v ? null : v, c.energy, c.summary);
  }

  function setEnergy(v: number) {
    if (!dashboard) return;
    haptic();
    const c = dashboard.checkin;
    saveCheckin(c.mood, c.energy === v ? null : v, c.summary);
  }

  function commitSummary() {
    if (!dashboard) return;
    const text = summaryDraft.trim();
    if (text === dashboard.checkin.summary) return;
    saveCheckin(dashboard.checkin.mood, dashboard.checkin.energy, text);
  }

  async function run(action: () => Promise<unknown>) {
    if (busy) return;
    busy = true;
    try {
      await action();
      await refresh();
    } catch (e) {
      showError(e);
    } finally {
      busy = false;
    }
  }

  function toggleBoolean(hv: HabitTodayView) {
    if (busy) return;
    haptic();
    // Optimistic flip so the check feels instant.
    hv.completed_today = !hv.completed_today;
    run(() => api.toggleBooleanHabit(hv.habit.id, selectedDate));
  }

  function addAmount(hv: HabitTodayView, amount: number) {
    if (!Number.isFinite(amount) || amount <= 0) return;
    haptic();
    const secs = hv.habit.kind === "timer" ? Math.round(amount * 60) : 0;
    run(() => api.logHabit(hv.habit.id, selectedDate, amount, secs, null));
  }

  function addCustom(hv: HabitTodayView) {
    const amount = Number(customAmount.replace(",", "."));
    if (!Number.isFinite(amount) || amount <= 0) {
      showError("Enter an amount greater than zero");
      return;
    }
    customAmount = "";
    addAmount(hv, amount);
  }

  function startTimer(hv: HabitTodayView) {
    haptic();
    run(() => api.startTimer(hv.habit.id));
  }

  function stopTimer(hv: HabitTodayView) {
    if (hv.active_timer_started_at === null) return;
    haptic();
    // Log to the day the timer was started, not whichever day is on screen.
    const day = isoFromEpoch(hv.active_timer_started_at);
    run(() => api.stopTimer(hv.habit.id, day > today ? today : day));
  }

  async function discardTimer(hv: HabitTodayView) {
    const ok = await confirmAction({
      title: "Discard this timer?",
      message: "The running time will not be logged.",
      confirmLabel: "Discard Timer",
      destructive: true,
    });
    if (ok) run(() => api.cancelTimer(hv.habit.id));
  }

  async function resetDay(hv: HabitTodayView) {
    const ok = await confirmAction({
      title: `Reset ${hv.habit.name}?`,
      message: `Removes everything logged on ${formatLongDate(selectedDate)}.`,
      confirmLabel: "Reset Day",
      destructive: true,
    });
    if (ok) run(() => api.clearHabitLogsForDate(hv.habit.id, selectedDate));
  }

  function openSheet(hv: HabitTodayView) {
    customAmount = "";
    sheetHabitId = hv.habit.id;
  }

  function quickStep(target: number): number {
    const steps = [1, 2, 5, 10, 20, 25, 50, 100, 250, 500, 1000, 2500, 5000];
    const ideal = target / 8;
    let best = 1;
    for (const s of steps) if (s <= ideal) best = s;
    return best;
  }

  function quickAmounts(hv: HabitTodayView): number[] {
    if (hv.habit.kind === "timer") return [5, 10, 15, 30];
    const step = quickStep(hv.habit.target_value);
    return [step, step * 2, step * 4];
  }

  function progress(hv: HabitTodayView): number {
    if (hv.habit.kind === "timer" && hv.active_timer_started_at !== null) {
      const live = hv.today_value + Math.max(0, nowEpoch - hv.active_timer_started_at) / 60;
      return live / hv.habit.target_value;
    }
    return hv.habit.target_value > 0 ? hv.today_value / hv.habit.target_value : 0;
  }

  function unitLabel(hv: HabitTodayView): string {
    return hv.habit.kind === "timer" ? "min" : hv.habit.unit;
  }

  function streakLabel(hv: HabitTodayView): string | null {
    if (hv.current_streak <= 0) return null;
    const unit = hv.habit.schedule.type === "times_per_week" ? "week" : "day";
    return `${hv.current_streak}-${unit} streak`;
  }

  function detailLabel(hv: HabitTodayView): string {
    const h = hv.habit;
    if (h.kind === "timer" && hv.active_timer_started_at !== null) {
      return `Running ${formatDuration(nowEpoch - hv.active_timer_started_at)}`;
    }
    if (h.kind === "boolean") {
      if (h.schedule.type === "times_per_week") {
        return `${hv.weekly_completions} of ${h.schedule.target_count} this week`;
      }
      return hv.completed_today ? "Done" : "Not done yet";
    }
    return `${formatNumber(hv.today_value)} / ${formatNumber(h.target_value)} ${unitLabel(hv)}`.trim();
  }

  function moodColor(v: number | null): string {
    return MOODS.find((m) => m.value === v)?.color ?? "var(--fill-strong)";
  }
</script>

<NavHeader
  title={isToday ? "Today" : relativeDayLabel(selectedDate, today)}
  eyebrow={formatLongDate(selectedDate)}
>
  {#snippet trailing()}
    {#if !isToday}
      <button class="nav-btn" onclick={() => selectDate(today)}>Today</button>
    {/if}
  {/snippet}
</NavHeader>

<div class="stack">
  <!-- Week strip -->
  <div class="week-strip" aria-label="Choose a day">
    <button class="week-nav" aria-label="Previous week" onclick={() => shiftWeek(-1)}>
      <Icon name="chevron-left" size={20} />
    </button>
    {#each week as day, i (day)}
      {@const info = weekDays[day]}
      {@const future = day > today}
      <button
        class="day"
        class:selected={day === selectedDate}
        class:is-today={day === today}
        disabled={future}
        aria-label={formatLongDate(day)}
        aria-pressed={day === selectedDate}
        onclick={() => selectDate(day)}
      >
        <span class="dow">{DOW[i]}</span>
        <span class="day-ring">
          <Ring
            progress={info && info.due_count > 0 ? info.ratio : 0}
            size={38}
            stroke={3}
            color={info && info.ratio >= 1 ? "var(--green)" : "var(--accent)"}
          >
            <span class="day-num numeric">{parseIso(day).getDate()}</span>
          </Ring>
        </span>
      </button>
    {/each}
    <button class="week-nav" aria-label="Next week" disabled={!canGoForward} onclick={() => shiftWeek(1)}>
      <Icon name="chevron-right" size={20} />
    </button>
  </div>

  <!-- Summary -->
  {#if dashboard && dashboard.habits.length > 0}
    {@const ratio = dashboard.due_count ? dashboard.completed_due_count / dashboard.due_count : 0}
    <div class="card summary">
      <Ring progress={ratio} size={72} stroke={9} color={ratio >= 1 ? "var(--green)" : "var(--accent)"} />
      <div class="summary-text">
        {#if dashboard.due_count === 0}
          <div class="summary-big">Rest day</div>
          <div class="muted subhead">Nothing scheduled for this day.</div>
        {:else}
          <div class="summary-big rounded-digits">
            {dashboard.completed_due_count}<span class="muted">&nbsp;/&nbsp;{dashboard.due_count}</span>
          </div>
          <div class="muted subhead">
            {ratio >= 1
              ? "Every habit done. Nice work."
              : `${dashboard.due_count - dashboard.completed_due_count} habit${dashboard.due_count - dashboard.completed_due_count === 1 ? "" : "s"} left`}
          </div>
        {/if}
        {#if hasTimers}
          <div class="summary-meta footnote">
            <Icon name="timer" size={14} />
            {Math.round(focusSecs / 60)} min focused
          </div>
        {/if}
      </div>
    </div>
  {/if}

  <!-- Habits -->
  <section>
    <div class="section-header prominent">Habits</div>
    {#if loading && !dashboard}
      <div class="list"><div class="row muted">Loading...</div></div>
    {:else if dashboard && dashboard.habits.length === 0}
      <div class="card empty">
        <div class="empty-icon"><Icon name="flame" size={44} stroke={1.5} /></div>
        <div class="empty-title">No habits yet</div>
        <div class="empty-body">Create your first habit in the Habits tab. It will show up here every day it's due.</div>
      </div>
    {:else if dashboard}
      {#if dueHabits.length > 0}
        <div class="list">
          {#each dueHabits as hv (hv.habit.id)}
            {@render habitRow(hv)}
          {/each}
        </div>
      {/if}
      {#if otherHabits.length > 0}
        <div class="section-header" style="margin-top: 20px;">Not due this day</div>
        <div class="list">
          {#each otherHabits as hv (hv.habit.id)}
            {@render habitRow(hv)}
          {/each}
        </div>
      {/if}
    {/if}
  </section>

  <!-- Check-in -->
  {#if dashboard}
    <section>
      <div class="section-header prominent">Check-in</div>
      <div class="card checkin">
        <div class="checkin-label">
          <span class="card-title">Mood</span>
          <span class="muted footnote">
            {MOODS.find((m) => m.value === dashboard?.checkin.mood)?.label ?? "Not set"}
          </span>
        </div>
        <div class="mood-row" role="radiogroup" aria-label="Mood">
          {#each MOODS as m (m.value)}
            {@const active = dashboard.checkin.mood === m.value}
            <button
              class="mood"
              class:active
              role="radio"
              aria-checked={active}
              aria-label={m.label}
              style={`--mood:${m.color}`}
              onclick={() => setMood(m.value)}
            >
              <span class="mood-dot">
                {#if active}<Icon name="check" size={18} stroke={3} />{/if}
              </span>
              <span class="mood-label">{m.label}</span>
            </button>
          {/each}
        </div>

        <div class="divider"></div>

        <div class="checkin-label">
          <span class="card-title">Energy</span>
          <span class="muted footnote">
            {dashboard.checkin.energy ? ENERGY_LABELS[dashboard.checkin.energy - 1] : "Not set"}
          </span>
        </div>
        <div class="energy-row" role="radiogroup" aria-label="Energy">
          {#each [1, 2, 3, 4, 5] as lvl (lvl)}
            {@const filled = (dashboard.checkin.energy ?? 0) >= lvl}
            <button
              class="energy"
              class:filled
              role="radio"
              aria-checked={dashboard.checkin.energy === lvl}
              aria-label={`${ENERGY_LABELS[lvl - 1]} energy`}
              onclick={() => setEnergy(lvl)}
            >
              <span class="bar" style={`height:${10 + lvl * 6}px`}></span>
            </button>
          {/each}
        </div>

        <div class="divider"></div>

        <input
          class="reflection"
          placeholder="Add a short reflection"
          enterkeyhint="done"
          bind:value={summaryDraft}
          onblur={commitSummary}
          onkeydown={(e) => {
            if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
          }}
        />
      </div>
      <div class="list" style="margin-top: 12px;">
        <button class="row action-row with-icon" onclick={() => onOpenNewNote(selectedDate, null)}>
          <span class="icon-tile" style="background: var(--orange);"><Icon name="compose" size={18} /></span>
          <span class="row-main"><span class="row-title" style="color: var(--label);">Write a Note for This Day</span></span>
          <span class="row-chevron"><Icon name="chevron-right" size={18} /></span>
        </button>
      </div>
    </section>
  {/if}
</div>

{#snippet habitRow(hv: HabitTodayView)}
  {@const color = hv.habit.color || "var(--accent)"}
  {@const streak = streakLabel(hv)}
  <div class="row with-lead habit-row" class:dim={!hv.due_today && !hv.completed_today}>
    <button
      class="habit-main"
      aria-label={hv.habit.kind === "boolean"
        ? `${hv.habit.name}: ${hv.completed_today ? "done, tap to undo" : "tap to complete"}`
        : `${hv.habit.name}: open log`}
      onclick={() => (hv.habit.kind === "boolean" ? toggleBoolean(hv) : openSheet(hv))}
    >
      <span class="lead">
        {#if hv.habit.kind === "boolean"}
          <span
            class="check-circle"
            class:done={hv.completed_today}
            style={`--c:${color}`}
          >
            {#if hv.completed_today}<Icon name="check" size={18} stroke={3} />{/if}
          </span>
        {:else}
          <Ring progress={progress(hv)} size={34} stroke={4.5} {color}>
            {#if hv.completed_today}
              <span style={`color:${color}`}><Icon name="check" size={14} stroke={3.2} /></span>
            {/if}
          </Ring>
        {/if}
      </span>
      <span class="row-main">
        <span class="row-title" class:struck={hv.habit.kind === "boolean" && hv.completed_today}>
          {hv.habit.name}
        </span>
        <span class="row-subtitle detail">
          <span class:live={hv.active_timer_started_at !== null} class="numeric">{detailLabel(hv)}</span>
          {#if streak}
            <span class="streak"><Icon name="flame" size={13} stroke={2.2} />{streak}</span>
          {/if}
        </span>
      </span>
    </button>

    {#if hv.habit.kind === "numeric"}
      {@const step = quickStep(hv.habit.target_value)}
      <button
        class="circle-btn"
        style={`color:${color}`}
        aria-label={`Add ${step} ${hv.habit.unit}`}
        disabled={busy}
        onclick={() => addAmount(hv, step)}
      >
        <Icon name="plus" size={18} stroke={2.6} />
      </button>
    {:else if hv.habit.kind === "timer"}
      {#if hv.active_timer_started_at !== null}
        <button class="circle-btn filled" style="background: var(--red);" aria-label="Stop and log" disabled={busy} onclick={() => stopTimer(hv)}>
          <Icon name="stop" size={14} />
        </button>
      {:else}
        <button class="circle-btn" style={`color:${color}`} aria-label="Start timer" disabled={busy} onclick={() => startTimer(hv)}>
          <Icon name="play" size={15} />
        </button>
      {/if}
    {/if}
  </div>
{/snippet}

{#if sheetHabit}
  {@const hv = sheetHabit}
  {@const color = hv.habit.color || "var(--accent)"}
  <Sheet title={hv.habit.name} grouped onclose={() => (sheetHabitId = null)}>
    {#snippet trailing()}
      <button class="nav-btn bold" onclick={() => (sheetHabitId = null)}>Done</button>
    {/snippet}

    <div class="log-hero">
      <Ring progress={progress(hv)} size={148} stroke={14} {color}>
        <div class="log-hero-center">
          <div class="log-value rounded-digits">
            {#if hv.habit.kind === "timer" && hv.active_timer_started_at !== null}
              {formatDuration(nowEpoch - hv.active_timer_started_at)}
            {:else}
              {formatNumber(hv.today_value)}
            {/if}
          </div>
          <div class="muted footnote">of {formatNumber(hv.habit.target_value)} {unitLabel(hv)}</div>
        </div>
      </Ring>
      <div class="muted footnote">{relativeDayLabel(selectedDate, today)}{streakLabel(hv) ? ` · ${streakLabel(hv)}` : ""}</div>
    </div>

    {#if hv.habit.kind === "timer"}
      <div class="list">
        {#if hv.active_timer_started_at !== null}
          <button class="row action-row" disabled={busy} onclick={() => stopTimer(hv)}>
            <Icon name="stop" size={18} /> <span class="row-title">Stop and Log Time</span>
          </button>
          <button class="row destructive" disabled={busy} onclick={() => discardTimer(hv)}>
            <Icon name="x" size={18} /> <span class="row-title">Discard Timer</span>
          </button>
        {:else}
          <button class="row action-row" disabled={busy} onclick={() => startTimer(hv)}>
            <Icon name="play" size={18} /> <span class="row-title">Start Timer</span>
          </button>
        {/if}
      </div>
      <div class="section-footer">The timer keeps running if you leave the app.</div>
    {/if}

    <div class="section-header" style="margin-top: 22px;">Add</div>
    <div class="quick-grid">
      {#each quickAmounts(hv) as amt (amt)}
        <button class="quick" disabled={busy} onclick={() => addAmount(hv, amt)}>
          +{formatNumber(amt)} <span class="muted">{unitLabel(hv)}</span>
        </button>
      {/each}
    </div>
    <div class="list" style="margin-top: 12px;">
      <div class="row">
        <input
          class="row-input"
          type="text"
          inputmode="decimal"
          placeholder={`Custom amount (${unitLabel(hv) || "units"})`}
          bind:value={customAmount}
          onkeydown={(e) => {
            if (e.key === "Enter") addCustom(hv);
          }}
        />
        <button class="btn btn-filled" disabled={busy || !customAmount.trim()} onclick={() => addCustom(hv)}>Add</button>
      </div>
    </div>

    <div class="list" style="margin-top: 22px;">
      <button
        class="row action-row"
        onclick={() => {
          sheetHabitId = null;
          onOpenNewNote(selectedDate, hv.habit.id);
        }}
      >
        <Icon name="compose" size={18} /> <span class="row-title">Write a Linked Note</span>
      </button>
      <button
        class="row destructive"
        disabled={busy || (hv.today_value <= 0 && hv.today_duration_secs <= 0)}
        onclick={() => resetDay(hv)}
      >
        <Icon name="reset" size={18} /> <span class="row-title">Reset This Day</span>
      </button>
    </div>
  </Sheet>
{/if}

<style>
  .week-strip {
    display: grid;
    grid-template-columns: 28px repeat(7, 1fr) 28px;
    align-items: center;
    gap: 2px;
    margin: -4px -8px 0;
  }

  .week-nav {
    height: 44px;
    display: grid;
    place-items: center;
    color: var(--accent);
  }

  .week-nav:disabled {
    color: var(--label-3);
  }

  .day {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 4px 0;
    border-radius: 12px;
  }

  .day:disabled {
    opacity: 0.35;
  }

  .dow {
    font-size: 11px;
    font-weight: 600;
    color: var(--label-2);
  }

  .day-ring {
    border-radius: 50%;
    transition: background-color 0.2s ease;
  }

  .day-num {
    font-size: 15px;
    font-weight: 500;
  }

  .day.is-today .day-num {
    color: var(--red);
    font-weight: 700;
  }

  .day.selected .day-ring {
    background: var(--label);
  }

  .day.selected .day-num {
    color: var(--bg);
    font-weight: 700;
  }

  .summary {
    display: flex;
    align-items: center;
    gap: 18px;
  }

  .summary-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .summary-big {
    font-size: 28px;
    font-weight: 700;
    line-height: 1.1;
  }

  .summary-meta {
    margin-top: 6px;
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--label-2);
  }

  .habit-row {
    padding: 0 12px 0 0;
    gap: 8px;
  }

  .habit-row.dim .habit-main {
    opacity: 0.55;
  }

  .habit-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 0 10px 14px;
    min-height: 60px;
    text-align: left;
  }

  .habit-main:active {
    opacity: 0.6;
  }

  .lead {
    width: 34px;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .check-circle {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    border: 2px solid var(--c);
    display: grid;
    place-items: center;
    color: #fff;
    transition: background-color 0.18s ease, transform 0.18s ease;
  }

  .check-circle.done {
    background: var(--c);
    transform: scale(1.04);
  }

  .struck {
    color: var(--label-2);
  }

  .detail {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .detail .live {
    color: var(--red);
    font-weight: 500;
  }

  .streak {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    color: var(--orange);
    font-size: 13px;
    font-weight: 500;
  }

  .checkin {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .checkin-label {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }

  .checkin-label .card-title {
    margin: 0;
  }

  .divider {
    height: 0.5px;
    background: var(--separator);
    margin: 2px 0;
  }

  .mood-row {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 4px;
  }

  .mood {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .mood-dot {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--mood) 22%, transparent);
    display: grid;
    place-items: center;
    color: #fff;
    transition: background-color 0.18s ease, transform 0.18s ease;
  }

  .mood.active .mood-dot {
    background: var(--mood);
    transform: scale(1.08);
  }

  .mood-label {
    font-size: 12px;
    color: var(--label-2);
  }

  .mood.active .mood-label {
    color: var(--label);
    font-weight: 600;
  }

  .energy-row {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 8px;
    align-items: end;
    height: 44px;
  }

  .energy {
    height: 100%;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }

  .energy .bar {
    width: 100%;
    max-width: 48px;
    border-radius: 6px;
    background: var(--fill-strong);
    transition: background-color 0.18s ease;
  }

  .energy.filled .bar {
    background: var(--green);
  }

  .reflection {
    width: 100%;
    font-size: 17px;
    padding: 4px 0;
  }

  .log-hero {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 8px 0 22px;
  }

  .log-hero-center {
    text-align: center;
  }

  .log-value {
    font-size: 30px;
    font-weight: 700;
    line-height: 1.1;
  }

  .quick-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(80px, 1fr));
    gap: 8px;
  }

  .quick {
    height: 48px;
    border-radius: 12px;
    background: var(--surface);
    font-size: 17px;
    font-weight: 600;
    color: var(--accent);
  }

  .quick .muted {
    font-weight: 400;
    font-size: 14px;
  }

  .quick:active {
    opacity: 0.6;
  }

  @media (prefers-color-scheme: dark) {
    .quick {
      background: #2c2c2e;
    }
  }
</style>
