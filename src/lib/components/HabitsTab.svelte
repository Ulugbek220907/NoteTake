<script lang="ts">
  import { api, formatMediumDate, formatNumber, isoWeekday, shiftIsoDate } from "$lib/api";
  import type { Habit, HabitKind, HabitTodayView, HeatmapDay, ScheduleKind } from "$lib/types";
  import { confirmAction, showError, showToast } from "$lib/ui.svelte";
  import { untrack } from "svelte";
  import Icon from "./Icon.svelte";
  import NavHeader from "./NavHeader.svelte";
  import Segmented from "./Segmented.svelte";
  import Sheet from "./Sheet.svelte";

  interface Props {
    today: string;
  }

  let { today }: Props = $props();

  const PALETTE = ["#007AFF", "#34C759", "#FF9500", "#FF2D55", "#AF52DE", "#5AC8FA", "#FFCC00", "#FF3B30"];
  const DAY_SHORT = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
  const DAY_LETTER = ["M", "T", "W", "T", "F", "S", "S"];
  const WEEKS = 13;
  const KIND_ICON: Record<HabitKind, string> = { boolean: "check", numeric: "hash", timer: "timer" };

  let habits = $state<Habit[]>([]);
  let views = $state<Record<string, HabitTodayView>>({});
  let heatmap = $state<HeatmapDay[]>([]);
  let selectedDay = $state<HeatmapDay | null>(null);
  let filter = $state<"active" | "archived">("active");
  let loaded = $state(false);

  // Editor
  let editorOpen = $state(false);
  let editing = $state<Habit | null>(null);
  let name = $state("");
  let description = $state("");
  let kind = $state<HabitKind>("boolean");
  let targetValue = $state("1");
  let unit = $state("");
  let scheduleType = $state<"daily" | "weekdays" | "times_per_week">("daily");
  let weekdays = $state<number[]>([1, 2, 3, 4, 5]);
  let timesPerWeek = $state(3);
  let color = $state(PALETTE[0]);
  let saving = $state(false);

  const visibleHabits = $derived(habits.filter((h) => (filter === "archived" ? h.archived : !h.archived)));
  const archivedCount = $derived(habits.filter((h) => h.archived).length);
  const activeCount = $derived(habits.length - archivedCount);

  const grid = $derived.by(() => {
    // Columns are weeks (oldest first), rows are Monday..Sunday.
    const byDate = new Map(heatmap.map((d) => [d.date, d]));
    const lastMonday = shiftIsoDate(today, -(isoWeekday(today) - 1));
    const firstMonday = shiftIsoDate(lastMonday, -(WEEKS - 1) * 7);
    const cols: { date: string; day: HeatmapDay | null; future: boolean }[][] = [];
    for (let w = 0; w < WEEKS; w++) {
      const col = [];
      for (let d = 0; d < 7; d++) {
        const date = shiftIsoDate(firstMonday, w * 7 + d);
        col.push({ date, day: byDate.get(date) ?? null, future: date > today });
      }
      cols.push(col);
    }
    return cols;
  });

  const stats = $derived.by(() => {
    const counted = heatmap.filter((d) => d.due_count > 0);
    const perfect = counted.filter((d) => d.ratio >= 1).length;
    const avg = counted.length ? counted.reduce((s, d) => s + d.ratio, 0) / counted.length : 0;
    const best = Object.values(views).reduce((m, v) => Math.max(m, v.current_streak), 0);
    return { perfect, avg, best };
  });

  $effect(() => {
    const t = today;
    untrack(() => refresh(t));
  });

  async function refresh(t = today) {
    try {
      const span = (WEEKS - 1) * 7 + isoWeekday(t);
      const [h, hm, dash] = await Promise.all([
        api.listHabits(true),
        api.getHeatmap(t, span),
        api.getTodayDashboard(t),
      ]);
      habits = h;
      heatmap = hm;
      const map: Record<string, HabitTodayView> = {};
      for (const v of dash.habits) map[v.habit.id] = v;
      views = map;
      selectedDay = hm.find((d) => d.date === (selectedDay?.date ?? t)) ?? hm[hm.length - 1] ?? null;
    } catch (e) {
      showError(e);
    } finally {
      loaded = true;
    }
  }

  function cellColor(day: HeatmapDay | null, future: boolean): string {
    if (future) return "transparent";
    if (!day || day.due_count === 0) return "var(--fill)";
    if (day.ratio <= 0) return "var(--fill-strong)";
    const pct = Math.round(30 + day.ratio * 70);
    return `color-mix(in srgb, var(--green) ${pct}%, transparent)`;
  }

  function openCreate() {
    editing = null;
    name = "";
    description = "";
    kind = "boolean";
    targetValue = "1";
    unit = "";
    scheduleType = "daily";
    weekdays = [1, 2, 3, 4, 5];
    timesPerWeek = 3;
    color = PALETTE[habits.length % PALETTE.length];
    editorOpen = true;
  }

  function openEdit(h: Habit) {
    editing = h;
    name = h.name;
    description = h.description;
    kind = h.kind;
    targetValue = String(h.target_value);
    unit = h.unit;
    color = h.color || PALETTE[0];
    weekdays = [1, 2, 3, 4, 5];
    timesPerWeek = 3;
    if (h.schedule.type === "weekdays") {
      scheduleType = "weekdays";
      weekdays = [...h.schedule.days];
    } else if (h.schedule.type === "times_per_week") {
      scheduleType = "times_per_week";
      timesPerWeek = h.schedule.target_count;
    } else {
      scheduleType = "daily";
    }
    editorOpen = true;
  }

  function setKind(k: HabitKind) {
    kind = k;
    if (k === "timer") {
      targetValue = "25";
      unit = "min";
    } else if (k === "numeric") {
      targetValue = "8";
      unit = "glasses";
    } else {
      targetValue = "1";
      unit = "";
    }
  }

  function toggleWeekday(day: number) {
    if (weekdays.includes(day)) {
      if (weekdays.length > 1) weekdays = weekdays.filter((d) => d !== day);
    } else {
      weekdays = [...weekdays, day].sort((a, b) => a - b);
    }
  }

  function buildSchedule(): ScheduleKind {
    if (scheduleType === "daily") return { type: "daily" };
    if (scheduleType === "weekdays") return { type: "weekdays", days: [...weekdays].sort((a, b) => a - b) };
    return { type: "times_per_week", target_count: Math.min(7, Math.max(1, timesPerWeek)) };
  }

  const parsedTarget = $derived(Number(String(targetValue).replace(",", ".")));
  const targetValid = $derived(kind === "boolean" || (Number.isFinite(parsedTarget) && parsedTarget > 0));
  const canSave = $derived(name.trim().length > 0 && targetValid && !saving);

  async function saveHabit() {
    if (!canSave) return;
    saving = true;
    const schedule = buildSchedule();
    const target = kind === "boolean" ? 1 : parsedTarget;
    const finalUnit = kind === "timer" ? "min" : unit.trim();
    try {
      if (editing) {
        await api.updateHabit({
          id: editing.id,
          name: name.trim(),
          description: description.trim(),
          target_value: target,
          unit: finalUnit,
          schedule,
          color,
        });
      } else {
        await api.createHabit({
          name: name.trim(),
          description: description.trim(),
          kind,
          target_value: target,
          unit: finalUnit,
          schedule,
          color,
        });
        filter = "active";
      }
      editorOpen = false;
      await refresh();
    } catch (e) {
      showError(e);
    } finally {
      saving = false;
    }
  }

  async function toggleArchive(h: Habit) {
    try {
      await api.updateHabit({ id: h.id, archived: !h.archived });
      editorOpen = false;
      showToast(h.archived ? `${h.name} restored` : `${h.name} archived`);
      await refresh();
    } catch (e) {
      showError(e);
    }
  }

  async function removeHabit(h: Habit) {
    const ok = await confirmAction({
      title: `Delete "${h.name}"?`,
      message: "All of its history will be deleted. Linked notes are kept. This can't be undone.",
      confirmLabel: "Delete Habit",
      destructive: true,
    });
    if (!ok) return;
    try {
      await api.deleteHabit(h.id);
      editorOpen = false;
      showToast(`${h.name} deleted`);
      await refresh();
    } catch (e) {
      showError(e);
    }
  }

  function scheduleText(s: ScheduleKind): string {
    if (s.type === "daily") return "Every day";
    if (s.type === "times_per_week") return `${s.target_count}x a week`;
    if (s.days.length === 5 && s.days.every((d) => d <= 5)) return "Weekdays";
    if (s.days.length === 2 && s.days.includes(6) && s.days.includes(7)) return "Weekends";
    return s.days.map((d) => DAY_SHORT[d - 1]).join(", ");
  }

  function goalText(h: Habit): string {
    if (h.kind === "boolean") return scheduleText(h.schedule);
    return `${formatNumber(h.target_value)} ${h.kind === "timer" ? "min" : h.unit} · ${scheduleText(h.schedule)}`;
  }

  function moodLabel(v: number | null): string | null {
    return v ? ["Awful", "Bad", "Okay", "Good", "Great"][v - 1] : null;
  }
</script>

<NavHeader title="Habits">
  {#snippet trailing()}
    <button class="nav-btn" aria-label="New habit" onclick={openCreate}>
      <Icon name="plus" size={24} />
    </button>
  {/snippet}
</NavHeader>

<div class="stack">
  {#if heatmap.length > 0}
    <section>
      <div class="stats">
        <div class="card stat">
          <div class="stat-value rounded-digits" style="color: var(--orange);">{stats.best}</div>
          <div class="muted footnote">Best current streak</div>
        </div>
        <div class="card stat">
          <div class="stat-value rounded-digits" style="color: var(--green);">{stats.perfect}</div>
          <div class="muted footnote">Perfect days</div>
        </div>
        <div class="card stat">
          <div class="stat-value rounded-digits" style="color: var(--accent);">{Math.round(stats.avg * 100)}%</div>
          <div class="muted footnote">Avg. completion</div>
        </div>
      </div>
    </section>

    <section>
      <div class="section-header">
        <span>Last {WEEKS} weeks</span>
      </div>
      <div class="card">
        <div class="heatmap">
          <div class="heat-labels" aria-hidden="true">
            {#each DAY_LETTER as l, i (i)}
              <span>{i % 2 === 0 ? l : ""}</span>
            {/each}
          </div>
          <div class="heat-grid" role="grid" aria-label="Daily completion">
            {#each grid as col, w (w)}
              <div class="heat-col" role="row">
                {#each col as cell (cell.date)}
                  <button
                    class="heat-cell"
                    class:selected={selectedDay?.date === cell.date}
                    role="gridcell"
                    disabled={cell.future}
                    aria-label={`${formatMediumDate(cell.date)}: ${cell.day?.completed_count ?? 0} of ${cell.day?.due_count ?? 0}`}
                    style={`background:${cellColor(cell.day, cell.future)}`}
                    onclick={() => cell.day && (selectedDay = cell.day)}
                  ></button>
                {/each}
              </div>
            {/each}
          </div>
        </div>
        {#if selectedDay}
          <div class="heat-detail">
            <div class="subhead" style="font-weight: 600;">{formatMediumDate(selectedDay.date)}</div>
            <div class="muted footnote">
              {selectedDay.due_count === 0
                ? "Nothing due"
                : `${selectedDay.completed_count} of ${selectedDay.due_count} done`}
              {#if moodLabel(selectedDay.mood)} · Mood {moodLabel(selectedDay.mood)}{/if}
              {#if selectedDay.energy} · Energy {selectedDay.energy}/5{/if}
            </div>
          </div>
        {/if}
      </div>
    </section>
  {/if}

  <section>
    <Segmented
      label="Habit filter"
      options={[
        { value: "active", label: `Active (${activeCount})` },
        { value: "archived", label: `Archived (${archivedCount})` },
      ]}
      bind:value={filter}
    />

    <div style="margin-top: 16px;">
      {#if !loaded}
        <div class="list"><div class="row muted">Loading...</div></div>
      {:else if visibleHabits.length === 0}
        <div class="card empty">
          {#if filter === "active"}
            <div class="empty-icon"><Icon name="flame" size={44} stroke={1.5} /></div>
            <div class="empty-title">Build your first habit</div>
            <div class="empty-body">Track a simple check, an amount like water, or time spent with a timer.</div>
            <button class="btn btn-filled" style="margin-top: 8px;" onclick={openCreate}>
              <Icon name="plus" size={16} stroke={2.6} /> New Habit
            </button>
          {:else}
            <div class="empty-icon"><Icon name="archive" size={44} stroke={1.5} /></div>
            <div class="empty-title">No archived habits</div>
            <div class="empty-body">Archived habits keep their history but stop appearing on Today.</div>
          {/if}
        </div>
      {:else}
        <div class="list">
          {#each visibleHabits as h (h.id)}
            {@const v = views[h.id]}
            <button class="row with-icon" onclick={() => openEdit(h)}>
              <span class="icon-tile" style={`background:${h.color || "var(--accent)"}`}>
                <Icon name={KIND_ICON[h.kind]} size={17} stroke={2.4} />
              </span>
              <span class="row-main">
                <span class="row-title">{h.name}</span>
                <span class="row-subtitle">{goalText(h)}</span>
              </span>
              {#if v && v.current_streak > 0}
                <span class="row-value streak-value numeric">
                  <Icon name="flame" size={15} stroke={2.2} />{v.current_streak}
                </span>
              {/if}
              <span class="row-chevron"><Icon name="chevron-right" size={18} /></span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </section>
</div>

{#if editorOpen}
  <Sheet title={editing ? "Edit Habit" : "New Habit"} grouped onclose={() => (editorOpen = false)}>
    {#snippet leading()}
      <button class="nav-btn" onclick={() => (editorOpen = false)}>Cancel</button>
    {/snippet}
    {#snippet trailing()}
      <button class="nav-btn bold" disabled={!canSave} onclick={saveHabit}>
        {editing ? "Save" : "Add"}
      </button>
    {/snippet}

    <div class="form">
      <div class="list">
        <div class="row">
          <input class="row-input" placeholder="Name" maxlength="60" bind:value={name} aria-label="Habit name" />
        </div>
        <div class="row">
          <input class="row-input" placeholder="Note or cue (optional)" maxlength="120" bind:value={description} aria-label="Note" />
        </div>
      </div>

      <div>
        <div class="section-header">Type</div>
        <Segmented
          label="Habit type"
          disabled={editing !== null}
          options={[
            { value: "boolean", label: "Check" },
            { value: "numeric", label: "Amount" },
            { value: "timer", label: "Timer" },
          ]}
          value={kind}
          onchange={setKind}
        />
        <div class="section-footer">
          {#if editing}
            The type can't be changed after a habit is created.
          {:else if kind === "boolean"}
            Mark it done once per day.
          {:else if kind === "numeric"}
            Log amounts toward a daily target, like glasses of water.
          {:else}
            Time it with a stopwatch toward a daily target in minutes.
          {/if}
        </div>
      </div>

      {#if kind !== "boolean"}
        <div>
          <div class="section-header">Daily goal</div>
          <div class="list">
            <label class="row">
              <span class="row-title" style="flex: 1;">Target</span>
              <input
                class="row-input right numeric"
                style="max-width: 120px;"
                type="text"
                inputmode="decimal"
                bind:value={targetValue}
                aria-invalid={!targetValid}
              />
            </label>
            <label class="row">
              <span class="row-title" style="flex: 1;">Unit</span>
              {#if kind === "timer"}
                <span class="row-value">minutes</span>
              {:else}
                <input class="row-input right" style="max-width: 160px;" placeholder="ml, pages, km" bind:value={unit} />
              {/if}
            </label>
          </div>
          {#if !targetValid}
            <div class="section-footer" style="color: var(--red);">Enter a target greater than zero.</div>
          {/if}
        </div>
      {/if}

      <div>
        <div class="section-header">Schedule</div>
        <Segmented
          label="Schedule"
          options={[
            { value: "daily", label: "Every day" },
            { value: "weekdays", label: "Some days" },
            { value: "times_per_week", label: "Per week" },
          ]}
          bind:value={scheduleType}
        />
        {#if scheduleType === "weekdays"}
          <div class="weekday-row" role="group" aria-label="Days">
            {#each [1, 2, 3, 4, 5, 6, 7] as d (d)}
              <button
                class="weekday"
                class:on={weekdays.includes(d)}
                aria-pressed={weekdays.includes(d)}
                aria-label={DAY_SHORT[d - 1]}
                onclick={() => toggleWeekday(d)}
              >
                {DAY_LETTER[d - 1]}
              </button>
            {/each}
          </div>
        {:else if scheduleType === "times_per_week"}
          <div class="list" style="margin-top: 12px;">
            <div class="row">
              <span class="row-title" style="flex: 1;">Times per week</span>
              <div class="stepper">
                <button aria-label="Fewer" disabled={timesPerWeek <= 1} onclick={() => (timesPerWeek = Math.max(1, timesPerWeek - 1))}>
                  <Icon name="minus" size={18} />
                </button>
                <span class="stepper-value numeric">{timesPerWeek}</span>
                <button aria-label="More" disabled={timesPerWeek >= 7} onclick={() => (timesPerWeek = Math.min(7, timesPerWeek + 1))}>
                  <Icon name="plus" size={18} />
                </button>
              </div>
            </div>
          </div>
          <div class="section-footer">Once the weekly goal is met, the habit stops showing as due that week.</div>
        {/if}
      </div>

      <div>
        <div class="section-header">Color</div>
        <div class="card swatches" role="radiogroup" aria-label="Color">
          {#each PALETTE as c (c)}
            <button
              class="swatch"
              class:selected={color.toLowerCase() === c.toLowerCase()}
              role="radio"
              aria-checked={color.toLowerCase() === c.toLowerCase()}
              aria-label={c}
              style={`--sw:${c}`}
              onclick={() => (color = c)}
            ></button>
          {/each}
        </div>
      </div>

      {#if editing}
        {@const current = editing}
        <div class="list">
          <button class="row action-row centered" onclick={() => toggleArchive(current)}>
            {current.archived ? "Restore Habit" : "Archive Habit"}
          </button>
          <button class="row destructive centered" onclick={() => removeHabit(current)}>Delete Habit</button>
        </div>
      {/if}
    </div>
  </Sheet>
{/if}

<style>
  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
  }

  .stat {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .stat-value {
    font-size: 26px;
    font-weight: 700;
    line-height: 1.1;
  }

  .heatmap {
    display: flex;
    gap: 6px;
  }

  .heat-labels {
    display: grid;
    grid-template-rows: repeat(7, 1fr);
    gap: 3px;
    font-size: 10px;
    color: var(--label-2);
    width: 10px;
  }

  .heat-labels span {
    display: flex;
    align-items: center;
  }

  .heat-grid {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(13, 1fr);
    gap: 3px;
  }

  .heat-col {
    display: grid;
    grid-template-rows: repeat(7, 1fr);
    gap: 3px;
  }

  .heat-cell {
    aspect-ratio: 1;
    border-radius: 4px;
    width: 100%;
  }

  .heat-cell.selected {
    box-shadow: 0 0 0 2px var(--label);
  }

  .heat-detail {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 0.5px solid var(--separator);
  }

  .streak-value {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    color: var(--orange);
    font-size: 15px;
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  .weekday-row {
    margin-top: 12px;
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 6px;
  }

  .weekday {
    aspect-ratio: 1;
    max-height: 44px;
    border-radius: 50%;
    background: var(--surface);
    font-size: 15px;
    font-weight: 600;
    color: var(--label);
    justify-self: center;
    width: 100%;
    max-width: 44px;
  }

  .weekday.on {
    background: var(--accent);
    color: #fff;
  }

  @media (prefers-color-scheme: dark) {
    .weekday {
      background: #2c2c2e;
    }
  }

  .stepper {
    display: flex;
    align-items: center;
    background: var(--fill);
    border-radius: 8px;
    height: 32px;
  }

  .stepper button {
    width: 44px;
    height: 32px;
    display: grid;
    place-items: center;
    color: var(--label);
  }

  .stepper button:disabled {
    color: var(--label-3);
  }

  .stepper-value {
    min-width: 28px;
    text-align: center;
    font-weight: 600;
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 10px;
    padding: 14px 16px;
  }

  .swatch {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--sw);
    transition: transform 0.15s ease;
  }

  .swatch.selected {
    box-shadow: 0 0 0 3px var(--surface), 0 0 0 5px var(--sw);
    transform: scale(0.92);
  }
</style>
