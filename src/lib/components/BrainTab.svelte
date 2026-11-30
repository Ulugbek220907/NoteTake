<script lang="ts">
  import { api, formatMediumDate } from "$lib/api";
  import type { BrainAnswer, BrainStatus, HabitInsight, InsightsReport } from "$lib/types";
  import { showError } from "$lib/ui.svelte";
  import { untrack } from "svelte";
  import Icon from "./Icon.svelte";
  import NavHeader from "./NavHeader.svelte";

  interface Props {
    today: string;
    onOpenNote: (noteId: string) => void;
  }

  let { today, onOpenNote }: Props = $props();

  const SUGGESTIONS = [
    "What habits lift my mood?",
    "How did my last week go?",
    "What did I write about sleep?",
  ];

  const MODEL_KEY = "mindhabit.brain.model";

  let status = $state<BrainStatus | null>(null);
  let report = $state<InsightsReport | null>(null);
  let question = $state("");
  let selectedModel = $state("");
  let asking = $state(false);
  let answer = $state<BrainAnswer | null>(null);
  let askedQuestion = $state("");

  const models = $derived(status?.llm_supported ? status.gguf_models : []);
  const trend = $derived(
    report ? Math.round((report.snapshot.completion_rate - report.snapshot.prev_completion_rate) * 100) : 0,
  );

  $effect(() => {
    const t = today;
    untrack(() => refresh(t));
  });

  async function refresh(t = today) {
    try {
      const [s, r] = await Promise.all([api.getBrainStatus(), api.getInsights(t)]);
      status = s;
      report = r;
      const installed = s.llm_supported ? s.gguf_models.map((m) => m.filename) : [];
      let saved = "";
      try {
        saved = localStorage.getItem(MODEL_KEY) ?? "";
      } catch {
        /* storage unavailable */
      }
      if (selectedModel && !installed.includes(selectedModel)) selectedModel = "";
      if (!selectedModel && saved && installed.includes(saved)) selectedModel = saved;
    } catch (e) {
      showError(e);
    }
  }

  function rememberModel() {
    try {
      localStorage.setItem(MODEL_KEY, selectedModel);
    } catch {
      /* storage unavailable */
    }
  }

  async function submitQuestion(text = question) {
    const trimmed = text.trim();
    if (!trimmed || asking) return;
    question = trimmed;
    asking = true;
    try {
      answer = await api.askBrain(trimmed, today, selectedModel || null);
      askedQuestion = trimmed;
    } catch (e) {
      showError(e);
    } finally {
      asking = false;
    }
  }

  function insightStyle(ins: HabitInsight): { icon: string; color: string } {
    switch (ins.category) {
      case "streak_risk":
        return { icon: "flame", color: "var(--orange)" };
      case "mood_correlation":
        return { icon: "heart", color: "var(--pink)" };
      case "energy_correlation":
        return { icon: "bolt", color: "var(--yellow)" };
      case "momentum":
        return { icon: ins.title.includes("down") ? "trend-down" : "trend-up", color: "var(--blue)" };
      default:
        return { icon: "sparkles", color: "var(--indigo)" };
    }
  }

  function fmtScore(v: number | null): string {
    return v === null ? "--" : v.toFixed(1);
  }
</script>

<NavHeader title="Brain" eyebrow="On-device and private" />

<div class="stack">
  {#if report}
    <section>
      <div class="section-header prominent">Last 7 days</div>
      <div class="highlights">
        <div class="card highlight">
          <div class="hl-label" style="color: var(--green);"><Icon name="today" size={15} stroke={2.4} /> Completion</div>
          <div class="hl-value rounded-digits">{Math.round(report.snapshot.completion_rate * 100)}<span class="hl-unit">%</span></div>
          <div class="hl-foot footnote" class:up={trend > 0} class:down={trend < 0}>
            {#if trend !== 0}
              <Icon name={trend > 0 ? "trend-up" : "trend-down"} size={14} stroke={2.4} />
              {Math.abs(trend)}% vs prior week
            {:else}
              Same as prior week
            {/if}
          </div>
        </div>
        <div class="card highlight">
          <div class="hl-label" style="color: var(--orange);"><Icon name="timer" size={15} stroke={2.4} /> Focus</div>
          <div class="hl-value rounded-digits">{report.snapshot.focus_minutes}<span class="hl-unit">min</span></div>
          <div class="hl-foot footnote">{report.snapshot.notes_written} notes written</div>
        </div>
        <div class="card highlight">
          <div class="hl-label" style="color: var(--pink);"><Icon name="heart" size={15} stroke={2.4} /> Mood</div>
          <div class="hl-value rounded-digits">{fmtScore(report.snapshot.avg_mood)}<span class="hl-unit">/5</span></div>
          <div class="hl-foot footnote">Average check-in</div>
        </div>
        <div class="card highlight">
          <div class="hl-label" style="color: var(--yellow);"><Icon name="bolt" size={15} stroke={2.4} /> Energy</div>
          <div class="hl-value rounded-digits">{fmtScore(report.snapshot.avg_energy)}<span class="hl-unit">/5</span></div>
          <div class="hl-foot footnote">Average check-in</div>
        </div>
      </div>
    </section>
  {/if}

  <section>
    <div class="section-header prominent">Ask</div>
    <div class="card ask">
      <form
        class="ask-field"
        onsubmit={(e) => {
          e.preventDefault();
          submitQuestion();
        }}
      >
        <input
          placeholder="Ask about your habits or notes"
          aria-label="Question"
          enterkeyhint="send"
          bind:value={question}
          disabled={asking}
        />
        <button class="send" type="submit" aria-label="Ask" disabled={asking || !question.trim()}>
          {#if asking}
            <span class="spinner" aria-hidden="true"></span>
          {:else}
            <Icon name="arrow-up" size={18} stroke={2.8} />
          {/if}
        </button>
      </form>

      <div class="chip-scroll suggestions">
        {#each SUGGESTIONS as s (s)}
          <button class="chip" disabled={asking} onclick={() => submitQuestion(s)}>{s}</button>
        {/each}
      </div>

      <label class="model-row">
        <span class="muted subhead">Answer with</span>
        <span class="model-select">
          <select bind:value={selectedModel} onchange={rememberModel} aria-label="Answer engine">
            <option value="">Quick summary</option>
            {#each models as m (m.filename)}
              <option value={m.filename}>{m.filename.replace(/\.gguf$/i, "")}</option>
            {/each}
          </select>
          <Icon name="chevron-down" size={14} stroke={2.4} />
        </span>
      </label>
      {#if asking && selectedModel}
        <div class="footnote muted">Loading the model on this device. This can take a little while.</div>
      {/if}
    </div>

    {#if answer}
      <div class="card answer">
        <div class="answer-head caption muted">
          <span>{answer.used_llm ? answer.model_name?.replace(/\.gguf$/i, "") : "Quick summary"}</span>
          <span class="numeric elapsed">{answer.elapsed_ms < 1000 ? `${answer.elapsed_ms} ms` : `${(answer.elapsed_ms / 1000).toFixed(1)} s`}</span>
        </div>
        <div class="answer-q">{askedQuestion}</div>
        <div class="answer-text">{answer.answer}</div>
      </div>
      {#if answer.sources.length > 0}
        <div class="section-header" style="margin-top: 20px;">Sources</div>
        <div class="list">
          {#each answer.sources as src (src.note.id)}
            <button class="row with-icon" onclick={() => onOpenNote(src.note.id)}>
              <span class="icon-tile" style="background: var(--yellow);"><Icon name="doc" size={16} /></span>
              <span class="row-main">
                <span class="row-title">{src.note.title}</span>
                <span class="row-subtitle">{src.note.date ? formatMediumDate(src.note.date) : "Undated"}</span>
              </span>
              <span class="row-chevron"><Icon name="chevron-right" size={18} /></span>
            </button>
          {/each}
        </div>
      {/if}
    {/if}
  </section>

  <section>
    <div class="section-header prominent">Patterns</div>
    {#if !report || report.insights.length === 0}
      <div class="card empty">
        <div class="empty-icon"><Icon name="sparkles" size={40} stroke={1.5} /></div>
        <div class="empty-title">Nothing to show yet</div>
        <div class="empty-body">Log habits and daily mood and energy for a week or so. Patterns and streak alerts appear here.</div>
      </div>
    {:else}
      <div class="list">
        {#each report.insights as ins, i (i)}
          {@const st = insightStyle(ins)}
          <div class="row with-icon insight">
            <span class="icon-tile" style={`background:${st.color}`}><Icon name={st.icon} size={16} stroke={2.2} /></span>
            <span class="row-main">
              <span class="row-title strong wrap-title">{ins.title}</span>
              <span class="row-subtitle wrap">{ins.message}</span>
            </span>
          </div>
        {/each}
      </div>
    {/if}
    {#if status}
      <div class="section-footer">
        Search uses {status.neural_model_installed ? "the MiniLM neural model" : "the built-in instant engine"}.
        {status.indexed_notes} of {status.total_notes} notes indexed.
      </div>
    {/if}
  </section>
</div>

<style>
  .highlights {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .highlight {
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .hl-label {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 13px;
    font-weight: 600;
  }

  .hl-value {
    font-size: 30px;
    font-weight: 700;
    line-height: 1.15;
  }

  .hl-unit {
    font-size: 15px;
    font-weight: 600;
    color: var(--label-2);
    margin-left: 2px;
  }

  .hl-foot {
    display: flex;
    align-items: center;
    gap: 3px;
    color: var(--label-2);
  }

  .hl-foot.up {
    color: var(--green);
  }

  .hl-foot.down {
    color: var(--red);
  }

  .ask {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .ask-field {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 42px;
    padding: 0 5px 0 14px;
    border-radius: 21px;
    border: 1px solid var(--separator);
    background: var(--surface);
  }

  .ask-field input {
    flex: 1;
    min-width: 0;
    font-size: 17px;
    height: 100%;
  }

  .send {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--accent);
    color: #fff;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .send:disabled {
    background: var(--fill-strong);
    color: var(--label-3);
  }

  .spinner {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 2px solid var(--label-3);
    border-top-color: var(--label);
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .suggestions {
    margin: 0;
    padding: 0;
    flex-wrap: wrap;
    overflow: visible;
  }

  .elapsed {
    text-transform: none;
  }

  .suggestions .chip {
    background: var(--fill);
    font-size: 14px;
    height: 30px;
  }

  .model-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding-top: 10px;
    border-top: 0.5px solid var(--separator);
  }

  .model-select {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--accent);
  }

  .model-select select {
    appearance: none;
    -webkit-appearance: none;
    font-size: 15px;
    color: var(--accent);
    text-align: right;
    text-align-last: right;
    max-width: 200px;
    cursor: pointer;
  }

  .answer {
    margin-top: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .answer-head {
    display: flex;
    justify-content: space-between;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    font-weight: 600;
  }

  .answer-q {
    font-size: 17px;
    font-weight: 600;
  }

  .answer-text {
    white-space: pre-wrap;
    font-size: 16px;
    line-height: 1.45;
  }

  .insight {
    align-items: flex-start;
  }

  .insight .icon-tile {
    margin-top: 2px;
  }

  .wrap-title {
    white-space: normal;
  }
</style>
