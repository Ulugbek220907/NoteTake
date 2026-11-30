<script lang="ts">
  import { api, todayIsoDate } from "$lib/api";
  import type { BrainAnswer, BrainStatus, InsightsReport } from "$lib/types";

  interface Props {
    onOpenNote: (noteId: string) => void;
    onError: (msg: string) => void;
  }

  let { onOpenNote, onError }: Props = $props();

  let status = $state<BrainStatus | null>(null);
  let report = $state<InsightsReport | null>(null);
  let question = $state("");
  let selectedModel = $state<string>("");
  let asking = $state(false);
  let answer = $state<BrainAnswer | null>(null);

  const quickPrompts = [
    "What habits boost my mood and energy?",
    "Summarize my last 7 days",
    "What notes mention focus or sleep?",
  ];

  export async function refresh() {
    try {
      const [s, r] = await Promise.all([
        api.getBrainStatus(),
        api.getInsights(todayIsoDate()),
      ]);
      status = s;
      report = r;
      if (!selectedModel && s.gguf_models.length > 0 && s.llm_supported) {
        selectedModel = s.gguf_models[0].filename;
      }
    } catch (e) {
      onError(String(e));
    }
  }

  $effect(() => {
    refresh();
  });

  async function submitQuestion(qText = question) {
    const trimmed = qText.trim();
    if (!trimmed) return;
    question = trimmed;
    asking = true;
    try {
      answer = await api.askBrain(
        trimmed,
        todayIsoDate(),
        selectedModel ? selectedModel : null,
      );
    } catch (e) {
      onError(String(e));
    } finally {
      asking = false;
    }
  }

  function categoryBadge(cat: string): string {
    if (cat === "streak_risk") return "pill-warning";
    if (cat === "mood_correlation" || cat === "energy_correlation") return "pill-success";
    return "pill-accent";
  }
</script>

<div class="between">
  <h2 style="margin: 0; font-size: 1.15rem;">Offline Brain</h2>
  {#if status}
    <span class="pill pill-accent">
      {status.neural_model_installed ? "🧠 MiniLM Neural" : "⚡ Instant Hash"} · {status.indexed_notes}/{status.total_notes}
    </span>
  {/if}
</div>

{#if report}
  <div style="display: grid; grid-template-columns: repeat(2, 1fr); gap: 8px;">
    <div class="card">
      <div class="small muted">7-Day Habits</div>
      <div style="font-size: 1.35rem; font-weight: 700;">
        {Math.round(report.snapshot.completion_rate * 100)}%
      </div>
      <div class="small muted">
        prev: {Math.round(report.snapshot.prev_completion_rate * 100)}%
      </div>
    </div>
    <div class="card">
      <div class="small muted">Mood / Energy</div>
      <div style="font-size: 1.35rem; font-weight: 700;">
        {report.snapshot.avg_mood ? report.snapshot.avg_mood.toFixed(1) : "–"} /
        {report.snapshot.avg_energy ? report.snapshot.avg_energy.toFixed(1) : "–"}
      </div>
      <div class="small muted">
        {report.snapshot.focus_minutes}m focus · {report.snapshot.notes_written} notes
      </div>
    </div>
  </div>
{/if}

<div class="card">
  <div class="between" style="margin-bottom: 8px;">
    <h3 class="card-title" style="margin: 0;">Ask Your Second Brain</h3>
    <select class="select" style="max-width: 210px; padding: 5px 8px; font-size: 0.78rem;" bind:value={selectedModel}>
      <option value="">Instant Extractive (0 MB RAM)</option>
      {#if status?.llm_supported}
        {#each status.gguf_models as m}
          <option value={m.filename}>🤖 {m.filename}</option>
        {/each}
      {/if}
    </select>
  </div>

  <div class="row" style="margin-bottom: 8px;">
    <input
      class="input"
      placeholder="Ask about your habits, mood, or notes…"
      bind:value={question}
      onkeydown={(e) => {
        if (e.key === "Enter") submitQuestion();
      }}
    />
    <button class="btn btn-primary" disabled={asking} onclick={() => submitQuestion()}>
      {asking ? "Thinking…" : "Ask"}
    </button>
  </div>

  <div class="row wrap">
    {#each quickPrompts as qp}
      <button class="pill" onclick={() => submitQuestion(qp)}>{qp}</button>
    {/each}
  </div>

  {#if answer}
    <div
      style="margin-top: 12px; padding: 12px; border-radius: 12px; background: var(--bg-input); border: 1px solid var(--border);"
    >
      <div class="between" style="margin-bottom: 6px;">
        <span class="pill pill-accent">
          {answer.used_llm ? `🤖 ${answer.model_name}` : "⚡ Grounded Synthesis"}
        </span>
        <span class="small muted">{answer.elapsed_ms} ms</span>
      </div>
      <div style="white-space: pre-wrap; font-size: 0.92rem;">{answer.answer}</div>

      {#if answer.sources.length > 0}
        <div class="small muted" style="margin-top: 10px; margin-bottom: 5px;">Sources:</div>
        <div class="row wrap">
          {#each answer.sources as src (src.note.id)}
            <button class="pill" onclick={() => onOpenNote(src.note.id)}>
              📄 {src.note.title}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>

<div class="card">
  <h3 class="card-title">Pattern Insights (Zero-Heat Analytics)</h3>
  {#if !report || report.insights.length === 0}
    <div class="small muted">
      Log a few days of habits plus mood/energy check-ins and MindHabit will surface correlations and streak alerts here.
    </div>
  {:else}
    <div style="display: flex; flex-direction: column; gap: 8px;">
      {#each report.insights as ins}
        <div
          style="padding: 10px; border-radius: 10px; background: var(--bg-input); border: 1px solid var(--border);"
        >
          <div class="between" style="margin-bottom: 4px;">
            <strong style="font-size: 0.9rem;">{ins.title}</strong>
            <span class={`pill ${categoryBadge(ins.category)}`}>{ins.category.replace("_", " ")}</span>
          </div>
          <div class="small muted">{ins.message}</div>
        </div>
      {/each}
    </div>
  {/if}
</div>
