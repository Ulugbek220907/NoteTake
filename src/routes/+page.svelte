<script lang="ts">
  import { todayIsoDate } from "$lib/api";
  import BrainTab from "$lib/components/BrainTab.svelte";
  import HabitsTab from "$lib/components/HabitsTab.svelte";
  import NotesTab from "$lib/components/NotesTab.svelte";
  import SettingsTab from "$lib/components/SettingsTab.svelte";
  import TodayTab from "$lib/components/TodayTab.svelte";
  import { tick } from "svelte";

  type TabId = "today" | "habits" | "notes" | "brain" | "settings";

  let activeTab = $state<TabId>("today");
  let selectedDate = $state(todayIsoDate());
  let errorBanner = $state<string | null>(null);

  let todayRef = $state<ReturnType<typeof TodayTab> | null>(null);
  let habitsRef = $state<ReturnType<typeof HabitsTab> | null>(null);
  let notesRef = $state<ReturnType<typeof NotesTab> | null>(null);
  let brainRef = $state<ReturnType<typeof BrainTab> | null>(null);

  function showError(msg: string) {
    errorBanner = msg;
    setTimeout(() => {
      if (errorBanner === msg) errorBanner = null;
    }, 6000);
  }

  async function openNewNote(date: string, habitId: string | null = null) {
    activeTab = "notes";
    await tick();
    notesRef?.openNew(date, habitId);
  }

  async function openExistingNote(noteId: string) {
    activeTab = "notes";
    await tick();
    await notesRef?.openNoteById(noteId);
  }

  async function refreshAll() {
    await Promise.all([
      todayRef?.refresh(),
      habitsRef?.refresh(),
      notesRef?.refresh(),
      brainRef?.refresh(),
    ]);
  }
</script>

<div class="app-shell">
  <main class="content">
    {#if errorBanner}
      <div class="card" style="border-color: var(--danger); background: var(--danger-soft);">
        <div class="between">
          <span class="small">{errorBanner}</span>
          <button class="btn btn-sm" onclick={() => (errorBanner = null)}>✕</button>
        </div>
      </div>
    {/if}

    {#if activeTab === "today"}
      <TodayTab
        bind:this={todayRef}
        {selectedDate}
        onDateChange={(d) => (selectedDate = d)}
        onOpenNewNote={openNewNote}
        onError={showError}
      />
    {:else if activeTab === "habits"}
      <HabitsTab
        bind:this={habitsRef}
        onChanged={() => todayRef?.refresh()}
        onError={showError}
      />
    {:else if activeTab === "notes"}
      <NotesTab bind:this={notesRef} onError={showError} />
    {:else if activeTab === "brain"}
      <BrainTab
        bind:this={brainRef}
        onOpenNote={openExistingNote}
        onError={showError}
      />
    {:else if activeTab === "settings"}
      <SettingsTab onDataChanged={refreshAll} onError={showError} />
    {/if}
  </main>

  <nav class="bottom-nav" aria-label="Primary navigation">
    <div class="bottom-nav-inner">
      <button
        class={`nav-item ${activeTab === "today" ? "active" : ""}`}
        onclick={() => (activeTab = "today")}
      >
        <span class="nav-icon">✓</span>
        <span>Today</span>
      </button>
      <button
        class={`nav-item ${activeTab === "habits" ? "active" : ""}`}
        onclick={() => (activeTab = "habits")}
      >
        <span class="nav-icon">🔥</span>
        <span>Habits</span>
      </button>
      <button
        class={`nav-item ${activeTab === "notes" ? "active" : ""}`}
        onclick={() => (activeTab = "notes")}
      >
        <span class="nav-icon">📝</span>
        <span>Notes</span>
      </button>
      <button
        class={`nav-item ${activeTab === "brain" ? "active" : ""}`}
        onclick={() => (activeTab = "brain")}
      >
        <span class="nav-icon">🧠</span>
        <span>Brain</span>
      </button>
      <button
        class={`nav-item ${activeTab === "settings" ? "active" : ""}`}
        onclick={() => (activeTab = "settings")}
      >
        <span class="nav-icon">⚙</span>
        <span>Settings</span>
      </button>
    </div>
  </nav>
</div>
