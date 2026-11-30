<script lang="ts">
  import { todayIsoDate } from "$lib/api";
  import BrainTab from "$lib/components/BrainTab.svelte";
  import HabitsTab from "$lib/components/HabitsTab.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import NotesTab from "$lib/components/NotesTab.svelte";
  import SettingsTab from "$lib/components/SettingsTab.svelte";
  import TodayTab from "$lib/components/TodayTab.svelte";
  import { dismissToast, resolveConfirm, ui } from "$lib/ui.svelte";
  import { onMount, tick } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fade, fly } from "svelte/transition";

  type TabId = "today" | "habits" | "notes" | "brain" | "settings";

  const tabs: { id: TabId; label: string; icon: string }[] = [
    { id: "today", label: "Today", icon: "today" },
    { id: "habits", label: "Habits", icon: "flame" },
    { id: "notes", label: "Notes", icon: "notes" },
    { id: "brain", label: "Brain", icon: "sparkles" },
    { id: "settings", label: "Settings", icon: "gear" },
  ];

  let activeTab = $state<TabId>("today");
  let today = $state(todayIsoDate());
  let selectedDate = $state(todayIsoDate());
  let notesRef = $state<ReturnType<typeof NotesTab> | null>(null);

  onMount(() => {
    // Roll over to the new day if the app stays open past midnight.
    const checkDay = () => {
      const now = todayIsoDate();
      if (now !== today) {
        if (selectedDate === today) selectedDate = now;
        today = now;
      }
    };
    const interval = setInterval(checkDay, 30_000);
    document.addEventListener("visibilitychange", checkDay);
    return () => {
      clearInterval(interval);
      document.removeEventListener("visibilitychange", checkDay);
    };
  });

  function selectTab(id: TabId) {
    if (id === activeTab) {
      window.scrollTo({ top: 0, behavior: "smooth" });
      return;
    }
    activeTab = id;
    window.scrollTo(0, 0);
  }

  async function openNewNote(date: string, habitId: string | null = null) {
    selectTab("notes");
    await tick();
    notesRef?.openNew(date, habitId);
  }

  async function openExistingNote(noteId: string) {
    selectTab("notes");
    await tick();
    await notesRef?.openNoteById(noteId);
  }
</script>

<div class="app-shell">
  <main class="content">
    {#if activeTab === "today"}
      <TodayTab {today} bind:selectedDate onOpenNewNote={openNewNote} />
    {:else if activeTab === "habits"}
      <HabitsTab {today} />
    {:else if activeTab === "notes"}
      <NotesTab bind:this={notesRef} {today} />
    {:else if activeTab === "brain"}
      <BrainTab {today} onOpenNote={openExistingNote} />
    {:else if activeTab === "settings"}
      <SettingsTab />
    {/if}
  </main>

  <nav class="tab-bar" aria-label="Primary">
    <div class="tab-bar-inner">
      {#each tabs as tab (tab.id)}
        <button
          class="tab-item"
          class:active={activeTab === tab.id}
          aria-current={activeTab === tab.id ? "page" : undefined}
          onclick={() => selectTab(tab.id)}
        >
          <Icon name={tab.icon} size={25} stroke={activeTab === tab.id ? 2.2 : 1.8} />
          <span>{tab.label}</span>
        </button>
      {/each}
    </div>
  </nav>
</div>

{#if ui.toast}
  {#key ui.toast.id}
    <div class="toast-wrap" role="status" aria-live="polite" transition:fly={{ y: -40, duration: 260, easing: cubicOut }}>
      <button class="toast" class:error={ui.toast.kind === "error"} onclick={dismissToast}>
        <Icon name={ui.toast.kind === "error" ? "info" : "check"} size={18} stroke={2.4} />
        <span>{ui.toast.text}</span>
      </button>
    </div>
  {/key}
{/if}

{#if ui.confirm}
  <div class="action-root">
    <button
      class="action-backdrop"
      aria-label="Cancel"
      tabindex="-1"
      transition:fade={{ duration: 180 }}
      onclick={() => resolveConfirm(false)}
    ></button>
    <div
      class="action-sheet"
      role="alertdialog"
      aria-modal="true"
      transition:fly={{ y: 300, duration: 280, easing: cubicOut, opacity: 1 }}
    >
      <div class="action-group">
        {#if ui.confirm.title || ui.confirm.message}
          <div class="action-header">
            {#if ui.confirm.title}<div class="action-title">{ui.confirm.title}</div>{/if}
            {#if ui.confirm.message}<div class="action-message">{ui.confirm.message}</div>{/if}
          </div>
        {/if}
        <button
          class="action-btn"
          class:destructive={ui.confirm.destructive}
          onclick={() => resolveConfirm(true)}
        >
          {ui.confirm.confirmLabel}
        </button>
      </div>
      <button class="action-btn cancel" onclick={() => resolveConfirm(false)}>Cancel</button>
    </div>
  </div>
{/if}

<style>
  .toast-wrap {
    position: fixed;
    top: calc(env(safe-area-inset-top, 0px) + 8px);
    left: 0;
    right: 0;
    z-index: 90;
    display: flex;
    justify-content: center;
    padding: 0 16px;
    pointer-events: none;
  }

  .toast {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 440px;
    padding: 11px 16px;
    border-radius: 999px;
    background: var(--surface-elevated);
    color: var(--label);
    font-size: 15px;
    font-weight: 500;
    text-align: left;
    box-shadow: 0 8px 28px rgba(0, 0, 0, 0.16), 0 0 0 0.5px var(--separator);
  }

  .toast :global(svg) {
    color: var(--green);
  }

  .toast.error :global(svg) {
    color: var(--red);
  }

  .action-root {
    position: fixed;
    inset: 0;
    z-index: 80;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }

  .action-backdrop {
    position: absolute;
    inset: 0;
    background: var(--backdrop);
    cursor: default;
  }

  .action-sheet {
    position: relative;
    width: 100%;
    max-width: 440px;
    padding: 0 8px calc(env(safe-area-inset-bottom, 0px) + 8px);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .action-group {
    border-radius: 14px;
    overflow: hidden;
    background: var(--bar-bg);
    -webkit-backdrop-filter: saturate(180%) blur(30px);
    backdrop-filter: saturate(180%) blur(30px);
  }

  .action-header {
    padding: 14px 16px;
    text-align: center;
    box-shadow: 0 0.5px 0 var(--separator);
  }

  .action-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--label-2);
  }

  .action-message {
    font-size: 13px;
    color: var(--label-2);
    margin-top: 2px;
  }

  .action-btn {
    width: 100%;
    height: 57px;
    font-size: 20px;
    color: var(--accent);
    background: transparent;
  }

  .action-btn:active {
    background: var(--fill-strong);
  }

  .action-btn.destructive {
    color: var(--red);
  }

  .action-btn.cancel {
    border-radius: 14px;
    font-weight: 600;
    background: var(--surface-elevated);
  }
</style>
