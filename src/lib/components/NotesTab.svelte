<script lang="ts">
  import { api, formatFullTimestamp, formatMediumDate, formatNoteTimestamp } from "$lib/api";
  import { plainPreview, renderMarkdown } from "$lib/markdown";
  import type { BrainSearchHit, Habit, Note, RelatedNote } from "$lib/types";
  import { confirmAction, showError, showToast } from "$lib/ui.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { onDestroy, tick, untrack } from "svelte";
  import Icon from "./Icon.svelte";
  import NavHeader from "./NavHeader.svelte";
  import Sheet from "./Sheet.svelte";

  interface Props {
    today: string;
  }

  let { today }: Props = $props();

  let notes = $state<Note[]>([]);
  let allTags = $state<string[]>([]);
  let habits = $state<Habit[]>([]);
  let activeTag = $state<string | null>(null);
  let loaded = $state(false);

  let searchQuery = $state("");
  let searchResults = $state<BrainSearchHit[] | null>(null);
  let searching = $state(false);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let searchReq = 0;

  // Editor
  let editorOpen = $state(false);
  let previewMode = $state(false);
  let editId = $state<string | null>(null);
  let editTitle = $state("");
  let editBody = $state("");
  let editTagsText = $state("");
  let editDate = $state("");
  let editHabitId = $state("");
  let editPinned = $state(false);
  let editUpdatedAt = $state<number | null>(null);
  let related = $state<RelatedNote[]>([]);
  let dirty = $state(false);
  let saveState = $state<"idle" | "saving" | "saved">("idle");
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let savePromise: Promise<void> | null = null;
  let bodyEl = $state<HTMLTextAreaElement | null>(null);

  const pinned = $derived(notes.filter((n) => n.pinned));
  const unpinned = $derived(notes.filter((n) => !n.pinned));
  const habitNames = $derived(new Map(habits.map((h) => [h.id, h.name])));

  $effect(() => {
    const tag = activeTag;
    untrack(() => refresh(tag));
  });

  onDestroy(() => {
    if (searchTimer) clearTimeout(searchTimer);
    if (saveTimer) clearTimeout(saveTimer);
  });

  export async function refresh(tag: string | null = activeTag) {
    try {
      const [n, t, h] = await Promise.all([
        api.listNotes({ tag, limit: 500 }),
        api.listAllTags(),
        api.listHabits(true),
      ]);
      notes = n;
      allTags = t;
      habits = h;
      if (tag && !t.includes(tag)) activeTag = null;
    } catch (e) {
      showError(e);
    } finally {
      loaded = true;
    }
  }

  function onSearchInput() {
    if (searchTimer) clearTimeout(searchTimer);
    const q = searchQuery.trim();
    if (!q) {
      searchReq++;
      searchResults = null;
      searching = false;
      return;
    }
    searching = true;
    searchTimer = setTimeout(() => runSearch(q), 250);
  }

  async function runSearch(q = searchQuery.trim()) {
    if (!q) return;
    const id = ++searchReq;
    try {
      const hits = await api.searchBrain(q, 25);
      if (id === searchReq) searchResults = hits;
    } catch (e) {
      if (id === searchReq) showError(e);
    } finally {
      if (id === searchReq) searching = false;
    }
  }

  function clearSearch() {
    searchQuery = "";
    onSearchInput();
  }

  function resetEditor() {
    if (saveTimer) clearTimeout(saveTimer);
    dirty = false;
    saveState = "idle";
    related = [];
  }

  export function openNew(date: string = today, habitId: string | null = null) {
    resetEditor();
    editId = null;
    editTitle = "";
    editBody = "";
    editTagsText = "";
    editDate = date;
    editHabitId = habitId ?? "";
    editPinned = false;
    editUpdatedAt = null;
    previewMode = false;
    editorOpen = true;
  }

  export async function openNoteById(id: string) {
    try {
      const n = await api.getNote(id);
      if (editorOpen) await closeEditor(false);
      resetEditor();
      editId = n.id;
      editTitle = n.title;
      editBody = n.body_md;
      editTagsText = n.tags.join(", ");
      editDate = n.date ?? "";
      editHabitId = n.habit_id ?? "";
      editPinned = n.pinned;
      editUpdatedAt = n.updated_at;
      previewMode = n.body_md.trim().length > 0;
      editorOpen = true;
      loadRelated(n.id);
    } catch (e) {
      showError(e);
    }
  }

  async function loadRelated(id: string) {
    try {
      const rel = await api.getRelatedNotes(id, 5);
      if (editId === id) related = rel;
    } catch {
      related = [];
    }
  }

  function markDirty() {
    dirty = true;
    saveState = "idle";
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => void saveNow(), 900);
  }

  function hasContent() {
    return editTitle.trim().length > 0 || editBody.trim().length > 0;
  }

  /** Saves pending edits. Serialized so a new note never gets created twice. */
  async function saveNow(): Promise<void> {
    if (saveTimer) clearTimeout(saveTimer);
    if (savePromise) await savePromise;
    if (!dirty || !hasContent()) return;

    dirty = false;
    saveState = "saving";
    const payload = {
      id: editId,
      title: editTitle,
      body_md: editBody,
      tags: editTagsText
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
      date: editDate.trim() || null,
      habit_id: editHabitId.trim() || null,
      pinned: editPinned,
    };

    savePromise = (async () => {
      try {
        const saved = await api.upsertNote(payload);
        if (editorOpen && (editId === null || editId === saved.id)) {
          editId = saved.id;
          editUpdatedAt = saved.updated_at;
          saveState = "saved";
          loadRelated(saved.id);
        }
      } catch (e) {
        dirty = true;
        saveState = "idle";
        showError(e);
      }
    })();
    await savePromise;
    savePromise = null;
  }

  async function closeEditor(refreshAfter = true) {
    await saveNow();
    const id = editId;
    const empty = !hasContent();
    editorOpen = false;
    if (empty && id) {
      // Like iOS Notes: an emptied note is removed instead of kept blank.
      try {
        await api.deleteNote(id);
      } catch (e) {
        showError(e);
      }
    }
    if (refreshAfter) {
      await refresh();
      if (searchQuery.trim()) await runSearch();
    }
  }

  async function deleteCurrent() {
    if (!editId) {
      editorOpen = false;
      return;
    }
    const ok = await confirmAction({
      title: "Delete this note?",
      message: "This can't be undone.",
      confirmLabel: "Delete Note",
      destructive: true,
    });
    if (!ok) return;
    try {
      if (saveTimer) clearTimeout(saveTimer);
      if (savePromise) await savePromise;
      await api.deleteNote(editId);
      dirty = false;
      editorOpen = false;
      showToast("Note deleted");
      await refresh();
      if (searchQuery.trim()) await runSearch();
    } catch (e) {
      showError(e);
    }
  }

  function togglePin() {
    editPinned = !editPinned;
    markDirty();
  }

  async function togglePreview() {
    previewMode = !previewMode;
    if (!previewMode) {
      await tick();
      autoGrow();
    }
  }

  function autoGrow() {
    if (!bodyEl) return;
    bodyEl.style.height = "auto";
    bodyEl.style.height = `${Math.max(220, bodyEl.scrollHeight)}px`;
  }

  $effect(() => {
    if (bodyEl && editorOpen && !previewMode) untrack(autoGrow);
  });

  function handlePreviewClick(e: MouseEvent) {
    const link = (e.target as HTMLElement).closest("a");
    if (!link) return;
    e.preventDefault();
    const href = link.getAttribute("href");
    if (href && /^https?:\/\//.test(href)) openUrl(href).catch(showError);
  }

  function noteSubtitle(n: Note): string {
    const preview = plainPreview(n.body_md, 90);
    return preview || "No additional text";
  }
</script>

<NavHeader title="Notes">
  {#snippet trailing()}
    <button class="nav-btn" aria-label="New note" onclick={() => openNew()}>
      <Icon name="compose" size={23} />
    </button>
  {/snippet}
</NavHeader>

<div class="stack">
  <div class="search-block">
    <div class="search-field">
      <Icon name="search" size={17} stroke={2.2} />
      <input
        type="search"
        placeholder="Search by words or meaning"
        enterkeyhint="search"
        aria-label="Search notes"
        bind:value={searchQuery}
        oninput={onSearchInput}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            if (searchTimer) clearTimeout(searchTimer);
            runSearch();
          }
        }}
      />
      {#if searchQuery}
        <button class="clear-btn" aria-label="Clear search" onclick={clearSearch}>
          <Icon name="x" size={12} stroke={3} />
        </button>
      {/if}
    </div>

    {#if allTags.length > 0 && searchResults === null && !searching}
      <div class="chip-scroll" style="margin-top: 12px;" role="tablist" aria-label="Filter by tag">
        <button class="chip" class:selected={activeTag === null} role="tab" aria-selected={activeTag === null} onclick={() => (activeTag = null)}>
          All
        </button>
        {#each allTags as tag (tag)}
          <button
            class="chip"
            class:selected={activeTag === tag}
            role="tab"
            aria-selected={activeTag === tag}
            onclick={() => (activeTag = activeTag === tag ? null : tag)}
          >
            #{tag}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if searchQuery.trim()}
    <section>
      <div class="section-header">
        <span>{searching ? "Searching..." : `${searchResults?.length ?? 0} results`}</span>
      </div>
      {#if searchResults && searchResults.length > 0}
        <div class="list">
          {#each searchResults as hit (hit.note.id)}
            {@render noteRow(hit.note)}
          {/each}
        </div>
      {:else if !searching}
        <div class="card empty">
          <div class="empty-icon"><Icon name="search" size={40} stroke={1.5} /></div>
          <div class="empty-title">No results</div>
          <div class="empty-body">Nothing matched "{searchQuery.trim()}". Try other words.</div>
        </div>
      {/if}
    </section>
  {:else if loaded && notes.length === 0}
    <div class="card empty">
      <div class="empty-icon"><Icon name="notes" size={44} stroke={1.5} /></div>
      <div class="empty-title">{activeTag ? `No notes tagged #${activeTag}` : "No notes yet"}</div>
      <div class="empty-body">Capture ideas, reflections and habit logs. Markdown is supported.</div>
      <button class="btn btn-filled" style="margin-top: 8px;" onclick={() => openNew()}>
        <Icon name="compose" size={16} /> New Note
      </button>
    </div>
  {:else}
    {#if pinned.length > 0}
      <section>
        <div class="section-header prominent">Pinned</div>
        <div class="list">
          {#each pinned as note (note.id)}
            {@render noteRow(note)}
          {/each}
        </div>
      </section>
    {/if}
    {#if unpinned.length > 0}
      <section>
        <div class="section-header prominent">{pinned.length > 0 ? "Notes" : activeTag ? `#${activeTag}` : "All Notes"}</div>
        <div class="list">
          {#each unpinned as note (note.id)}
            {@render noteRow(note)}
          {/each}
        </div>
      </section>
    {/if}
    {#if notes.length > 0}
      <div class="muted footnote" style="text-align: center;">
        {notes.length} {notes.length === 1 ? "Note" : "Notes"}
      </div>
    {/if}
  {/if}
</div>

{#snippet noteRow(note: Note)}
  <button class="row note-row" onclick={() => openNoteById(note.id)}>
    <span class="row-main">
      <span class="row-title strong">{note.title}</span>
      <span class="row-subtitle">
        <span class="note-time">{formatNoteTimestamp(note.updated_at)}</span>
        {noteSubtitle(note)}
      </span>
      {#if note.tags.length > 0 || (note.habit_id && habitNames.get(note.habit_id))}
        <span class="note-meta">
          {#if note.habit_id && habitNames.get(note.habit_id)}
            <span class="meta-habit"><Icon name="link" size={12} stroke={2.4} />{habitNames.get(note.habit_id)}</span>
          {/if}
          {#each note.tags.slice(0, 4) as t (t)}
            <span class="meta-tag">#{t}</span>
          {/each}
        </span>
      {/if}
    </span>
  </button>
{/snippet}

{#if editorOpen}
  <Sheet full onclose={() => closeEditor()}>
    {#snippet leading()}
      <button class="nav-btn" onclick={() => closeEditor()}>
        <Icon name="chevron-left" size={22} stroke={2.4} /> Notes
      </button>
    {/snippet}
    {#snippet trailing()}
      <button class="nav-btn" aria-label={editPinned ? "Unpin" : "Pin"} aria-pressed={editPinned} onclick={togglePin}>
        <Icon name={editPinned ? "pin-fill" : "pin"} size={21} />
      </button>
      <button class="nav-btn" aria-label={previewMode ? "Edit" : "Preview"} onclick={togglePreview}>
        <Icon name={previewMode ? "pencil" : "eye"} size={21} />
      </button>
    {/snippet}

    <div class="editor">
      <div class="editor-meta caption muted">
        {#if saveState === "saving"}
          Saving...
        {:else if editUpdatedAt}
          {formatFullTimestamp(editUpdatedAt)}
        {:else}
          New note
        {/if}
      </div>

      {#if previewMode}
        <h2 class="editor-title-static">{editTitle.trim() || "Untitled Note"}</h2>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="markdown-body preview" onclick={handlePreviewClick}>
          {#if editBody.trim()}
            {@html renderMarkdown(editBody)}
          {:else}
            <p class="muted">Empty note. Tap the pencil to write.</p>
          {/if}
        </div>
      {:else}
        <input
          class="editor-title"
          placeholder="Title"
          aria-label="Title"
          bind:value={editTitle}
          oninput={markDirty}
          onkeydown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              bodyEl?.focus();
            }
          }}
        />
        <textarea
          class="editor-body"
          placeholder="Start writing. Markdown works: # heading, - list, - [ ] task, **bold**"
          aria-label="Note body"
          bind:this={bodyEl}
          bind:value={editBody}
          oninput={() => {
            markDirty();
            autoGrow();
          }}
        ></textarea>
      {/if}

      <div class="section-header" style="margin-top: 28px;">Details</div>
      <div class="list details">
        <label class="row with-icon">
          <span class="icon-tile" style="background: var(--gray);"><Icon name="tag" size={16} /></span>
          <input class="row-input" placeholder="Tags, comma separated" bind:value={editTagsText} oninput={markDirty} />
        </label>
        <label class="row with-icon">
          <span class="icon-tile" style="background: var(--red);"><Icon name="calendar" size={16} /></span>
          <span class="row-title" style="flex: 1;">Day</span>
          <input class="row-input right" style="max-width: 170px;" type="date" bind:value={editDate} onchange={markDirty} />
        </label>
        <label class="row with-icon">
          <span class="icon-tile" style="background: var(--orange);"><Icon name="link" size={16} /></span>
          <span class="row-title" style="flex: 1;">Habit</span>
          <select class="row-input" style="max-width: 190px;" bind:value={editHabitId} onchange={markDirty}>
            <option value="">None</option>
            {#each habits as h (h.id)}
              <option value={h.id}>{h.name}{h.archived ? " (archived)" : ""}</option>
            {/each}
          </select>
        </label>
      </div>
      {#if editDate}
        <div class="section-footer">Shows up with {formatMediumDate(editDate)} in your history.</div>
      {/if}

      {#if related.length > 0}
        <div class="section-header" style="margin-top: 28px;">Related notes</div>
        <div class="list details">
          {#each related as rel (rel.note_id)}
            <button class="row" onclick={() => openNoteById(rel.note_id)}>
              <span class="row-main">
                <span class="row-title">{rel.title}</span>
                <span class="row-subtitle">
                  {Math.round(rel.similarity * 100)}% similar{rel.date ? ` · ${formatMediumDate(rel.date)}` : ""}
                </span>
              </span>
              <span class="row-chevron"><Icon name="chevron-right" size={18} /></span>
            </button>
          {/each}
        </div>
      {/if}

      {#if editId}
        <div class="list details" style="margin-top: 28px;">
          <button class="row destructive centered" onclick={deleteCurrent}>Delete Note</button>
        </div>
      {/if}
    </div>
  </Sheet>
{/if}

<style>
  .search-block {
    margin-top: -4px;
  }

  .note-row {
    padding-top: 10px;
    padding-bottom: 10px;
  }

  .note-time {
    color: var(--label);
    margin-right: 6px;
    opacity: 0.75;
  }

  .note-meta {
    display: flex;
    gap: 8px;
    margin-top: 2px;
    font-size: 13px;
    overflow: hidden;
    white-space: nowrap;
  }

  .meta-habit {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--orange);
  }

  .meta-tag {
    color: var(--accent);
  }

  .editor {
    padding-bottom: 24px;
  }

  .editor-meta {
    text-align: center;
    margin-bottom: 10px;
  }

  .editor-title,
  .editor-title-static {
    width: 100%;
    font-size: 28px;
    font-weight: 700;
    line-height: 34px;
    margin: 0 0 8px;
    padding: 0;
  }

  .editor-body {
    width: 100%;
    min-height: 220px;
    resize: none;
    font-size: 17px;
    line-height: 1.45;
    padding: 0;
    overflow: hidden;
  }

  .preview {
    min-height: 120px;
  }

  .details {
    background: var(--surface-2);
  }

  .details :global(.row) {
    background: var(--surface-2);
  }

  @media (prefers-color-scheme: dark) {
    .details,
    .details :global(.row) {
      background: #2c2c2e;
    }
  }
</style>
