<script lang="ts">
  import { api, todayIsoDate } from "$lib/api";
  import { renderMarkdown } from "$lib/markdown";
  import type { BrainSearchHit, Habit, Note, RelatedNote } from "$lib/types";

  interface Props {
    onError: (msg: string) => void;
  }

  let { onError }: Props = $props();

  let notes = $state<Note[]>([]);
  let searchResults = $state<BrainSearchHit[] | null>(null);
  let allTags = $state<string[]>([]);
  let habits = $state<Habit[]>([]);
  let searchQuery = $state("");
  let activeTag = $state<string | null>(null);

  let editorOpen = $state(false);
  let previewMode = $state(false);
  let editId = $state<string | null>(null);
  let editTitle = $state("");
  let editBody = $state("");
  let editTagsText = $state("");
  let editDate = $state<string>("");
  let editHabitId = $state<string>("");
  let editPinned = $state(false);
  let related = $state<RelatedNote[]>([]);
  let saving = $state(false);

  export async function refresh() {
    try {
      const [n, t, h] = await Promise.all([
        api.listNotes({ tag: activeTag, limit: 200 }),
        api.listAllTags(),
        api.listHabits(false),
      ]);
      notes = n;
      allTags = t;
      habits = h;
    } catch (e) {
      onError(String(e));
    }
  }

  $effect(() => {
    activeTag;
    refresh();
  });

  async function runSearch() {
    const q = searchQuery.trim();
    if (!q) {
      searchResults = null;
      return;
    }
    try {
      searchResults = await api.searchBrain(q, 20);
    } catch (e) {
      onError(String(e));
    }
  }

  export function openNew(date: string = todayIsoDate(), habitId: string | null = null) {
    editId = null;
    editTitle = "";
    editBody = "";
    editTagsText = "";
    editDate = date;
    editHabitId = habitId ?? "";
    editPinned = false;
    related = [];
    previewMode = false;
    editorOpen = true;
  }

  export async function openNoteById(id: string) {
    try {
      const n = await api.getNote(id);
      editId = n.id;
      editTitle = n.title;
      editBody = n.body_md;
      editTagsText = n.tags.join(", ");
      editDate = n.date ?? "";
      editHabitId = n.habit_id ?? "";
      editPinned = n.pinned;
      previewMode = true;
      editorOpen = true;
      related = await api.getRelatedNotes(n.id, 5);
    } catch (e) {
      onError(String(e));
    }
  }

  async function saveNote() {
    saving = true;
    try {
      const tags = editTagsText
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      const saved = await api.upsertNote({
        id: editId,
        title: editTitle,
        body_md: editBody,
        tags,
        date: editDate.trim() ? editDate.trim() : null,
        habit_id: editHabitId.trim() ? editHabitId.trim() : null,
        pinned: editPinned,
      });
      editId = saved.id;
      await refresh();
      related = await api.getRelatedNotes(saved.id, 5);
      if (searchQuery.trim()) await runSearch();
    } catch (e) {
      onError(String(e));
    } finally {
      saving = false;
    }
  }

  async function deleteCurrent() {
    if (!editId) return;
    try {
      await api.deleteNote(editId);
      editorOpen = false;
      await refresh();
      if (searchQuery.trim()) await runSearch();
    } catch (e) {
      onError(String(e));
    }
  }

  function habitName(id: string | null): string | null {
    if (!id) return null;
    return habits.find((h) => h.id === id)?.name ?? null;
  }
</script>

<div class="between">
  <h2 style="margin: 0; font-size: 1.15rem;">Markdown Notes</h2>
  <button class="btn btn-primary btn-sm" onclick={() => openNew()}>+ New Note</button>
</div>

<div class="row">
  <input
    class="input"
    placeholder="Hybrid search (keywords + meaning)…"
    bind:value={searchQuery}
    oninput={() => {
      if (!searchQuery.trim()) searchResults = null;
    }}
    onkeydown={(e) => {
      if (e.key === "Enter") runSearch();
    }}
  />
  <button class="btn btn-primary btn-sm" onclick={runSearch}>Search</button>
</div>

{#if allTags.length > 0 && !searchResults}
  <div class="row wrap">
    <button
      class="pill"
      style={activeTag === null ? "background: var(--accent); color: #fff;" : ""}
      onclick={() => (activeTag = null)}
    >
      All
    </button>
    {#each allTags as tag}
      <button
        class="pill"
        style={activeTag === tag ? "background: var(--accent); color: #fff;" : ""}
        onclick={() => (activeTag = activeTag === tag ? null : tag)}
      >
        #{tag}
      </button>
    {/each}
  </div>
{/if}

{#if searchResults !== null}
  <div class="between small muted">
    <span>{searchResults.length} hybrid match(es)</span>
    <button
      class="btn btn-sm"
      onclick={() => {
        searchQuery = "";
        searchResults = null;
      }}
    >
      Clear
    </button>
  </div>
  {#each searchResults as hit (hit.note.id)}
    <button class="card" style="text-align: left; width: 100%;" onclick={() => openNoteById(hit.note.id)}>
      <div class="between">
        <strong>{hit.note.title}</strong>
        <span class="pill pill-accent">{hit.matched_via} · {(hit.score * 100).toFixed(0)}%</span>
      </div>
      <div class="small muted" style="margin-top: 4px;">
        {hit.note.body_md.slice(0, 140)}{hit.note.body_md.length > 140 ? "…" : ""}
      </div>
    </button>
  {/each}
{:else if notes.length === 0}
  <div class="card muted" style="text-align: center; padding: 24px 16px;">
    No notes yet. Capture ideas, reflections, or habit logs in Markdown.
  </div>
{:else}
  {#each notes as note (note.id)}
    <button class="card" style="text-align: left; width: 100%;" onclick={() => openNoteById(note.id)}>
      <div class="between">
        <div class="row wrap">
          {#if note.pinned}<span>📌</span>{/if}
          <strong>{note.title}</strong>
        </div>
        {#if note.date}
          <span class="small muted">{note.date}</span>
        {/if}
      </div>
      {#if note.body_md}
        <div class="small muted" style="margin-top: 4px;">
          {note.body_md.slice(0, 140)}{note.body_md.length > 140 ? "…" : ""}
        </div>
      {/if}
      {#if note.tags.length > 0 || note.habit_id}
        <div class="row wrap" style="margin-top: 8px;">
          {#if habitName(note.habit_id)}
            <span class="pill pill-success">🔗 {habitName(note.habit_id)}</span>
          {/if}
          {#each note.tags as t}
            <span class="pill">#{t}</span>
          {/each}
        </div>
      {/if}
    </button>
  {/each}
{/if}

{#if editorOpen}
  <div class="modal-backdrop" role="presentation" onclick={() => (editorOpen = false)}>
    <div class="modal-sheet" role="dialog" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
      <div class="between">
        <div class="row">
          <button
            class="btn btn-sm"
            style={!previewMode ? "background: var(--accent);" : ""}
            onclick={() => (previewMode = false)}
          >
            Edit
          </button>
          <button
            class="btn btn-sm"
            style={previewMode ? "background: var(--accent);" : ""}
            onclick={() => (previewMode = true)}
          >
            Preview
          </button>
          <button
            class="btn btn-sm"
            style={editPinned ? "background: var(--warning-soft);" : ""}
            onclick={() => (editPinned = !editPinned)}
          >
            {editPinned ? "📌 Pinned" : "Pin"}
          </button>
        </div>
        <button class="btn btn-sm" onclick={() => (editorOpen = false)}>✕</button>
      </div>

      {#if !previewMode}
        <input class="input" placeholder="Note title" bind:value={editTitle} />
        <textarea
          class="textarea"
          style="min-height: 200px; font-family: ui-monospace, monospace; font-size: 0.88rem;"
          placeholder="# Heading&#10;Write Markdown notes here..."
          bind:value={editBody}
        ></textarea>
        <input
          class="input"
          placeholder="Tags (comma-separated, e.g. focus, sleep, rust)"
          bind:value={editTagsText}
        />
        <div class="row">
          <input class="input" type="date" bind:value={editDate} />
          <select class="select" bind:value={editHabitId}>
            <option value="">No linked habit</option>
            {#each habits as h}
              <option value={h.id}>{h.name}</option>
            {/each}
          </select>
        </div>
      {:else}
        <h3 style="margin: 0;">{editTitle || "Untitled Note"}</h3>
        <div class="markdown-body">
          {@html renderMarkdown(editBody || "*Empty note*")}
        </div>
      {/if}

      <div class="between">
        {#if editId}
          <button class="btn btn-sm btn-danger" onclick={deleteCurrent}>Delete</button>
        {:else}
          <span></span>
        {/if}
        <button class="btn btn-primary" disabled={saving} onclick={saveNote}>
          {saving ? "Saving…" : "Save Note"}
        </button>
      </div>

      {#if related.length > 0}
        <div style="border-top: 1px solid var(--border); padding-top: 10px;">
          <div class="small muted" style="margin-bottom: 6px;">🧠 Related Notes in Your Brain</div>
          <div class="row wrap">
            {#each related as rel (rel.note_id)}
              <button class="pill pill-accent" onclick={() => openNoteById(rel.note_id)}>
                {rel.title} ({Math.round(rel.similarity * 100)}%)
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}
