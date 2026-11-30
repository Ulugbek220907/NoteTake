<script lang="ts">
  import { api, formatBytes } from "$lib/api";
  import type { BrainStatus, DownloadProgress } from "$lib/types";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { writeTextFile } from "@tauri-apps/plugin-fs";
  import { onDestroy, onMount } from "svelte";

  interface Props {
    onDataChanged: () => void;
    onError: (msg: string) => void;
  }

  let { onDataChanged, onError }: Props = $props();

  let status = $state<BrainStatus | null>(null);
  let busyMessage = $state<string | null>(null);
  let infoMessage = $state<string | null>(null);
  let downloadProg = $state<DownloadProgress | null>(null);
  let replaceOnImport = $state(false);
  let unlisten: UnlistenFn | null = null;

  export async function refresh() {
    try {
      status = await api.getBrainStatus();
    } catch (e) {
      onError(String(e));
    }
  }

  onMount(async () => {
    await refresh();
    unlisten = await listen<DownloadProgress>("model-download-progress", (ev) => {
      downloadProg = ev.payload;
    });
  });

  onDestroy(() => {
    if (unlisten) unlisten();
  });

  async function installMiniLm() {
    busyMessage = "Downloading all-MiniLM-L6-v2 (~23 MB)…";
    infoMessage = null;
    try {
      status = await api.downloadMinilmModel();
      infoMessage = "Neural MiniLM embeddings installed and notes re-indexed.";
    } catch (e) {
      onError(String(e));
    } finally {
      busyMessage = null;
      downloadProg = null;
    }
  }

  async function downloadPreset(preset: "smollm2-360m" | "qwen2.5-0.5b") {
    busyMessage = `Downloading ${preset} GGUF…`;
    infoMessage = null;
    try {
      const filename = await api.downloadGgufPreset(preset);
      await refresh();
      infoMessage = `Installed ${filename}. Select it in the Brain tab when needed.`;
    } catch (e) {
      onError(String(e));
    } finally {
      busyMessage = null;
      downloadProg = null;
    }
  }

  async function importGgufFromPhone() {
    try {
      const selected = await open({
        multiple: false,
        directory: false,
      });
      if (!selected || typeof selected !== "string") return;
      busyMessage = "Copying GGUF model to app storage…";
      const name = await api.importLocalGguf(selected, null);
      await refresh();
      infoMessage = `Imported ${name} for offline use.`;
    } catch (e) {
      onError(String(e));
    } finally {
      busyMessage = null;
    }
  }

  async function removeModel(filename: string) {
    try {
      await api.deleteGgufModel(filename);
      await refresh();
      infoMessage = `Deleted ${filename}.`;
    } catch (e) {
      onError(String(e));
    }
  }

  async function exportBackup() {
    try {
      const json = await api.exportBackupJson();
      const target = await save({
        defaultPath: `mindhabit-backup-${new Date().toISOString().slice(0, 10)}.json`,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (target) {
        await writeTextFile(target, json);
        infoMessage = "Backup JSON exported successfully.";
      }
    } catch (e) {
      onError(String(e));
    }
  }

  async function importBackup() {
    try {
      const selected = await open({
        multiple: false,
        directory: false,
      });
      if (!selected || typeof selected !== "string") return;
      busyMessage = "Importing backup…";
      const stats = await api.importBackupFromUri(selected, replaceOnImport);
      await refresh();
      onDataChanged();
      infoMessage = `Imported ${stats.habits} habits, ${stats.habit_logs} logs, ${stats.daily_checkins} check-ins, ${stats.notes} notes.`;
    } catch (e) {
      onError(String(e));
    } finally {
      busyMessage = null;
    }
  }

  function progPct(): number {
    if (!downloadProg?.total_bytes) return 0;
    return Math.min(100, Math.round((downloadProg.downloaded_bytes / downloadProg.total_bytes) * 100));
  }
</script>

<h2 style="margin: 0; font-size: 1.15rem;">Settings, AI Models &amp; Backup</h2>

{#if infoMessage}
  <div class="card" style="border-color: var(--success); background: var(--success-soft);">
    {infoMessage}
  </div>
{/if}

{#if busyMessage}
  <div class="card" style="border-color: var(--accent);">
    <div style="font-weight: 600; margin-bottom: 6px;">{busyMessage}</div>
    {#if downloadProg}
      <div class="small muted" style="margin-bottom: 5px;">
        {downloadProg.file}: {formatBytes(downloadProg.downloaded_bytes)}
        {#if downloadProg.total_bytes}
          / {formatBytes(downloadProg.total_bytes)} ({progPct()}%)
        {/if}
      </div>
      {#if downloadProg.total_bytes}
        <div style="height: 6px; background: var(--bg-input); border-radius: 999px; overflow: hidden;">
          <div style={`height: 100%; width: ${progPct()}%; background: var(--accent);`}></div>
        </div>
      {/if}
    {/if}
  </div>
{/if}

<div class="card">
  <h3 class="card-title">Semantic Search Engine</h3>
  {#if status}
    <div class="small muted" style="margin-bottom: 10px;">
      Active: <strong>{status.embedding_engine}</strong> · Indexed {status.indexed_notes}/{status.total_notes} notes
    </div>
  {/if}
  <button
    class="btn btn-primary"
    disabled={busyMessage !== null}
    onclick={installMiniLm}
  >
    {status?.neural_model_installed
      ? "Re-download MiniLM-L6-v2 (~23 MB)"
      : "Download MiniLM-L6-v2 Neural Brain (~23 MB)"}
  </button>
  <div class="small muted" style="margin-top: 6px;">
    Pure-Rust Candle model with mmap weights. Keeps memory low and upgrades note matching beyond keywords.
  </div>
</div>

<div class="card">
  <h3 class="card-title">On-Demand Tiny LLM (GGUF)</h3>
  <div class="small muted" style="margin-bottom: 10px;">
    Tuned for Redmi Note 10 Pro (Snapdragon 732G): loads only when you ask a question (2048 ctx, 4 threads), then unloads immediately.
  </div>

  {#if status && !status.llm_supported}
    <div class="pill pill-warning" style="margin-bottom: 8px;">
      This build excluded the native GGUF runner (`llm` feature off).
    </div>
  {/if}

  <div class="row wrap" style="margin-bottom: 10px;">
    <button
      class="btn btn-sm btn-primary"
      disabled={busyMessage !== null}
      onclick={() => downloadPreset("smollm2-360m")}
    >
      ⬇ SmolLM2-360M Q4 (~271 MB)
    </button>
    <button
      class="btn btn-sm"
      disabled={busyMessage !== null}
      onclick={() => downloadPreset("qwen2.5-0.5b")}
    >
      ⬇ Qwen2.5-0.5B Q4 (~400 MB)
    </button>
    <button
      class="btn btn-sm"
      disabled={busyMessage !== null}
      onclick={importGgufFromPhone}
    >
      📁 Import Local .gguf
    </button>
  </div>

  {#if status && status.gguf_models.length > 0}
    <div style="display: flex; flex-direction: column; gap: 6px;">
      {#each status.gguf_models as m (m.filename)}
        <div
          class="between"
          style="padding: 8px 10px; border-radius: 10px; background: var(--bg-input); border: 1px solid var(--border);"
        >
          <div>
            <div style="font-weight: 600; font-size: 0.88rem;">{m.filename}</div>
            <div class="small muted">{formatBytes(m.size_bytes)}</div>
          </div>
          <button class="btn btn-sm btn-danger" onclick={() => removeModel(m.filename)}>Delete</button>
        </div>
      {/each}
    </div>
  {:else}
    <div class="small muted">No GGUF model installed yet (Extractive Brain still works offline).</div>
  {/if}
</div>

<div class="card">
  <h3 class="card-title">Offline Backup &amp; Portability</h3>
  <div class="row wrap" style="margin-bottom: 10px;">
    <button class="btn btn-primary" onclick={exportBackup}>Export JSON Backup</button>
    <button class="btn" disabled={busyMessage !== null} onclick={importBackup}>
      Import JSON Backup
    </button>
  </div>
  <label class="row small muted" style="cursor: pointer;">
    <input type="checkbox" bind:checked={replaceOnImport} />
    Replace existing data on import (unchecked = merge)
  </label>
</div>
