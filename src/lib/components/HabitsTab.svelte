<script lang="ts">
  import { api, todayIsoDate } from "$lib/api";
  import type { Habit, HabitKind, HeatmapDay, ScheduleKind } from "$lib/types";

  interface Props {
    onChanged: () => void;
    onError: (msg: string) => void;
  }

  let { onChanged, onError }: Props = $props();

  let habits = $state<Habit[]>([]);
  let heatmap = $state<HeatmapDay[]>([]);
  let selectedDay = $state<HeatmapDay | null>(null);
  let showArchived = $state(false);
  let showModal = $state(false);
  let editingId = $state<string | null>(null);

  let name = $state("");
  let description = $state("");
  let kind = $state<HabitKind>("boolean");
  let targetValue = $state(1);
  let unit = $state("");
  let scheduleType = $state<"daily" | "weekdays" | "times_per_week">("daily");
  let weekdays = $state<number[]>([1, 2, 3, 4, 5]);
  let timesPerWeek = $state(3);
  let color = $state("#6366f1");

  const palette = ["#6366f1", "#22c55e", "#3b82f6", "#f59e0b", "#ec4899", "#14b8a6"];
  const dayNames = ["M", "T", "W", "T", "F", "S", "S"];

  export async function refresh() {
    try {
      const [h, hm] = await Promise.all([
        api.listHabits(showArchived),
        api.getHeatmap(todayIsoDate(), 91),
      ]);
      habits = h;
      heatmap = hm;
      if (!selectedDay && hm.length > 0) {
        selectedDay = hm[hm.length - 1];
      }
    } catch (e) {
      onError(String(e));
    }
  }

  $effect(() => {
    showArchived;
    refresh();
  });

  function openCreate() {
    editingId = null;
    name = "";
    description = "";
    kind = "boolean";
    targetValue = 1;
    unit = "";
    scheduleType = "daily";
    weekdays = [1, 2, 3, 4, 5];
    timesPerWeek = 3;
    color = "#6366f1";
    showModal = true;
  }

  function openEdit(h: Habit) {
    editingId = h.id;
    name = h.name;
    description = h.description;
    kind = h.kind;
    targetValue = h.target_value;
    unit = h.unit;
    color = h.color || "#6366f1";
    if (h.schedule.type === "daily") {
      scheduleType = "daily";
    } else if (h.schedule.type === "weekdays") {
      scheduleType = "weekdays";
      weekdays = [...h.schedule.days];
    } else {
      scheduleType = "times_per_week";
      timesPerWeek = h.schedule.target_count;
    }
    showModal = true;
  }

  function buildSchedule(): ScheduleKind {
    if (scheduleType === "daily") return { type: "daily" };
    if (scheduleType === "weekdays") {
      const sorted = [...weekdays].sort((a, b) => a - b);
      return { type: "weekdays", days: sorted.length ? sorted : [1] };
    }
    return { type: "times_per_week", target_count: Math.min(7, Math.max(1, Number(timesPerWeek))) };
  }

  function toggleWeekday(day: number) {
    if (weekdays.includes(day)) {
      if (weekdays.length > 1) weekdays = weekdays.filter((d) => d !== day);
    } else {
      weekdays = [...weekdays, day];
    }
  }

  async function saveHabit() {
    const schedule = buildSchedule();
    const finalTarget = kind === "boolean" ? 1 : Math.max(0.1, Number(targetValue));
    const finalUnit = kind === "timer" && !unit.trim() ? "min" : unit.trim();
    try {
      if (editingId) {
        await api.updateHabit({
          id: editingId,
          name,
          description,
          target_value: finalTarget,
          unit: finalUnit,
          schedule,
          color,
        });
      } else {
        await api.createHabit({
          name,
          description,
          kind,
          target_value: finalTarget,
          unit: finalUnit,
          schedule,
          color,
        });
      }
      showModal = false;
      await refresh();
      onChanged();
    } catch (e) {
      onError(String(e));
    }
  }

  async function toggleArchive(h: Habit) {
    try {
      await api.updateHabit({ id: h.id, archived: !h.archived });
      await refresh();
      onChanged();
    } catch (e) {
      onError(String(e));
    }
  }

  async function removeHabit(h: Habit) {
    try {
      await api.deleteHabit(h.id);
      await refresh();
      onChanged();
    } catch (e) {
      onError(String(e));
    }
  }

  function scheduleText(s: ScheduleKind): string {
    if (s.type === "daily") return "Daily";
    if (s.type === "times_per_week") return `${s.target_count}x / week`;
    return s.days.map((d) => dayNames[d - 1]).join(" ");
  }

  function heatColor(ratio: number): string {
    if (ratio <= 0) return "#1b2438";
    if (ratio < 0.35) return "#1e3a5f";
    if (ratio < 0.7) return "#2563eb";
    if (ratio < 1) return "#10b981";
    return "#22c55e";
  }
</script>

<div class="between">
  <h2 style="margin: 0; font-size: 1.15rem;">Habits &amp; Consistency</h2>
  <button class="btn btn-primary btn-sm" onclick={openCreate}>+ New Habit</button>
</div>

<div class="card">
  <div class="between" style="margin-bottom: 8px;">
    <span class="card-title" style="margin: 0;">91-Day Heatmap</span>
    {#if selectedDay}
      <span class="small muted">
        {selectedDay.date}: {selectedDay.completed_count}/{selectedDay.due_count}
        {#if selectedDay.mood}· 😊{selectedDay.mood}{/if}
        {#if selectedDay.energy}· ⚡{selectedDay.energy}{/if}
      </span>
    {/if}
  </div>

  <div
    style="display: grid; grid-template-columns: repeat(13, minmax(0, 1fr)); gap: 4px;"
  >
    {#each heatmap as day (day.date)}
      <button
        aria-label={day.date}
        title={`${day.date}: ${day.completed_count}/${day.due_count}`}
        style={`aspect-ratio: 1; border-radius: 4px; background: ${heatColor(day.ratio)}; border: ${selectedDay?.date === day.date ? "1px solid #fff" : "1px solid transparent"};`}
        onclick={() => (selectedDay = day)}
      ></button>
    {/each}
  </div>
</div>

<div class="between">
  <span class="small muted">{habits.length} habit(s)</span>
  <label class="row small muted" style="cursor: pointer;">
    <input type="checkbox" bind:checked={showArchived} /> Show archived
  </label>
</div>

{#each habits as h (h.id)}
  <div class="card" style={`border-left: 4px solid ${h.color || "#6366f1"};`}>
    <div class="between">
      <div>
        <div class="row wrap">
          <strong style={h.archived ? "text-decoration: line-through; opacity: 0.6;" : ""}>
            {h.name}
          </strong>
          <span class="pill">{h.kind}</span>
          <span class="pill pill-accent">{scheduleText(h.schedule)}</span>
        </div>
        {#if h.kind !== "boolean"}
          <div class="small muted" style="margin-top: 3px;">
            Target: {h.target_value} {h.unit}
          </div>
        {/if}
      </div>
      <div class="row">
        <button class="btn btn-sm" onclick={() => openEdit(h)}>Edit</button>
        <button class="btn btn-sm" onclick={() => toggleArchive(h)}>
          {h.archived ? "Restore" : "Archive"}
        </button>
        <button class="btn btn-sm btn-danger" onclick={() => removeHabit(h)}>Del</button>
      </div>
    </div>
  </div>
{/each}

{#if showModal}
  <div class="modal-backdrop" role="presentation" onclick={() => (showModal = false)}>
    <div class="modal-sheet" role="dialog" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
      <div class="between">
        <h3 style="margin: 0;">{editingId ? "Edit Habit" : "New Habit"}</h3>
        <button class="btn btn-sm" onclick={() => (showModal = false)}>✕</button>
      </div>

      <input class="input" placeholder="Habit name (e.g. Deep Work, Water, Run)" bind:value={name} />
      <input class="input" placeholder="Optional note / cue" bind:value={description} />

      {#if !editingId}
        <div>
          <div class="small muted" style="margin-bottom: 5px;">Type</div>
          <div class="row" style="display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px;">
            {#each ["boolean", "numeric", "timer"] as k}
              <button
                class="btn btn-sm"
                style={kind === k ? "background: var(--accent); border-color: var(--accent);" : ""}
                onclick={() => {
                  kind = k as HabitKind;
                  if (k === "timer") {
                    targetValue = 25;
                    unit = "min";
                  } else if (k === "numeric") {
                    targetValue = 2000;
                    unit = "ml";
                  } else {
                    targetValue = 1;
                    unit = "";
                  }
                }}
              >
                {k === "boolean" ? "Check" : k === "numeric" ? "Numeric" : "Timer"}
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if kind !== "boolean"}
        <div class="row">
          <div style="flex: 1;">
            <div class="small muted">Target</div>
            <input class="input" type="number" min="0.1" step="any" bind:value={targetValue} />
          </div>
          <div style="flex: 1;">
            <div class="small muted">Unit</div>
            <input class="input" placeholder="min / ml / pages" bind:value={unit} />
          </div>
        </div>
      {/if}

      <div>
        <div class="small muted" style="margin-bottom: 5px;">Schedule</div>
        <div class="row" style="display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px;">
          <button
            class="btn btn-sm"
            style={scheduleType === "daily" ? "background: var(--accent);" : ""}
            onclick={() => (scheduleType = "daily")}
          >
            Daily
          </button>
          <button
            class="btn btn-sm"
            style={scheduleType === "weekdays" ? "background: var(--accent);" : ""}
            onclick={() => (scheduleType = "weekdays")}
          >
            Weekdays
          </button>
          <button
            class="btn btn-sm"
            style={scheduleType === "times_per_week" ? "background: var(--accent);" : ""}
            onclick={() => (scheduleType = "times_per_week")}
          >
            X / Week
          </button>
        </div>

        {#if scheduleType === "weekdays"}
          <div class="row" style="margin-top: 8px; display: grid; grid-template-columns: repeat(7, 1fr); gap: 4px;">
            {#each [1, 2, 3, 4, 5, 6, 7] as d}
              <button
                class="btn btn-sm"
                style={weekdays.includes(d) ? "background: var(--accent);" : ""}
                onclick={() => toggleWeekday(d)}
              >
                {dayNames[d - 1]}
              </button>
            {/each}
          </div>
        {:else if scheduleType === "times_per_week"}
          <div class="row" style="margin-top: 8px;">
            <span class="small muted">Times per week:</span>
            <input
              class="input"
              style="max-width: 90px;"
              type="number"
              min="1"
              max="7"
              bind:value={timesPerWeek}
            />
          </div>
        {/if}
      </div>

      <div class="row">
        <span class="small muted">Color:</span>
        {#each palette as c}
          <button
            aria-label={c}
            style={`width: 24px; height: 24px; border-radius: 999px; background: ${c}; border: ${color === c ? "2px solid #fff" : "none"};`}
            onclick={() => (color = c)}
          ></button>
        {/each}
      </div>

      <button class="btn btn-primary" onclick={saveHabit}>Save Habit</button>
    </div>
  </div>
{/if}
