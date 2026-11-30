<script lang="ts">
  import { api, formatBytes } from "$lib/api";
  import type { BrainStatus, DownloadProgress } from "$lib/types";
  import { confirmAction, showError, showToast } from "$lib/ui.svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { writeTextFile } from "@tauri-apps/plugin-fs";
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import NavHeader from "./NavHeader.svelte";

  const PRESETS = [
    {
      id: "smollm2-360m",
      name: "SmolLM2 360M",
      detail: "271 MB · Fastest",
      filename: "SmolLM2-360M-Instruct-Q4_K_M.gguf",
    },
    {
      id: "qwen2.5-0.5b",
      name: "Qwen2.5 0.5B",
      detail: "400 MB · Smarter",
      filename: "qwen2.5-0.5b-instruct-q4_k_m.gguf",
    },
  ] as const;

  let status = $state<BrainStatus | null>(null);
  let busy = $state<string | null>(null);
  let busyLabel = $state("");
  let progress = $state<DownloadProgress | null>(null);
  let replaceOnImport = $state(false);

  const installed = $derived(new Set(status?.gguf_models.map((m) => m.filename) ?? []));
  const pct = $derived(
    progress?.total_bytes ? Math.min(100, Math.round((progress.downloaded_bytes / progress.total_bytes) * 100)) : null,
  );

  onMount(() => {
    let unlisten: UnlistenFn | null = null;
    let disposed = false;
    refresh();
    listen<DownloadProgress>("model-download-progress", (ev) => {
      progress = ev.payload;
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  async function refresh() {
    try {
      status = await api.getBrainStatus();
    } catch (e) {
      showError(e);
    }
  }

  async function withBusy(key: string, label: string, action: () => Promise<void>) {
    if (busy) return;
    busy = key;
    busyLabel = label;
    progress = null;
    try {
      await action();
    } catch (e) {
      showError(e);
    } finally {
      busy = null;
      progress = null;
    }
  }

  function installMiniLm() {
    return withBusy("minilm", "Downloading MiniLM", async () => {
      status = await api.downloadMinilmModel();
      showToast("Neural search installed. Notes re-indexed.");
    });
  }

  function downloadPreset(preset: (typeof PRESETS)[number]) {
    return withBusy(preset.id, `Downloading ${preset.name}`, async () => {
      await api.downloadGgufPreset(preset.id);
      await refresh();
      showToast(`${preset.name} is ready in Brain`);
    });
  }

  async function importGguf() {
    if (busy) return;
    let selected: string | null = null;
    try {
      const picked = await open({ multiple: false, directory: false });
      selected = typeof picked === "string" ? picked : null;
    } catch (e) {
      showError(e);
      return;
    }
    if (!selected) return;
    const source = selected;
    await withBusy("import-gguf", "Copying model", async () => {
      const name = await api.importLocalGguf(source, null);
      await refresh();
      showToast(`Imported ${name}`);
    });
  }

  async function removeModel(filename: string) {
    const ok = await confirmAction({
      title: `Delete ${filename}?`,
      message: "You can download or import it again later.",
      confirmLabel: "Delete Model",
      destructive: true,
    });
    if (!ok) return;
    try {
      await api.deleteGgufModel(filename);
      await refresh();
    } catch (e) {
      showError(e);
    }
  }

  async function exportBackup() {
    if (busy) return;
    try {
      const target = await save({
        defaultPath: `mindhabit-backup-${new Date().toISOString().slice(0, 10)}.json`,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!target) return;
      await withBusy("export", "Exporting backup", async () => {
        const json = await api.exportBackupJson();
        await writeTextFile(target, json);
        showToast("Backup exported");
      });
    } catch (e) {
      showError(e);
    }
  }

  async function importBackup() {
    if (busy) return;
    let source: string | null = null;
    try {
      const picked = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      source = typeof picked === "string" ? picked : null;
    } catch (e) {
      showError(e);
      return;
    }
    if (!source) return;
    if (replaceOnImport) {
      const ok = await confirmAction({
        title: "Replace all data?",
        message: "Your current habits, history, check-ins and notes will be erased and replaced by the backup.",
        confirmLabel: "Erase and Import",
        destructive: true,
      });
      if (!ok) return;
    }
    const file = source;
    await withBusy("import", "Importing backup", async () => {
      const stats = await api.importBackupFromUri(file, replaceOnImport);
      await refresh();
      showToast(
        `Imported ${stats.habits} habits, ${stats.habit_logs} logs, ${stats.daily_checkins} check-ins, ${stats.notes} notes`,
      );
    });
  }
</script>

<NavHeader title="Settings" />

<div class="stack">
  {#if busy}
    <div class="card busy" role="status" aria-live="polite">
      <div class="busy-head">
        <span class="spinner" aria-hidden="true"></span>
        <span class="subhead" style="font-weight: 600;">{busyLabel}</span>
        {#if pct !== null}<span class="muted subhead numeric" style="margin-left: auto;">{pct}%</span>{/if}
      </div>
      {#if progress}
        <div class="progress-track" style="margin-top: 10px;">
          <div class="progress-fill" style={`width:${pct ?? 0}%`}></div>
        </div>
        <div class="muted caption numeric" style="margin-top: 6px;">
          {progress.file} · {formatBytes(progress.downloaded_bytes)}{progress.total_bytes
            ? ` of ${formatBytes(progress.total_bytes)}`
            : ""}
        </div>
      {/if}
    </div>
  {/if}

  <section>
    <div class="section-header">Search</div>
    <div class="list">
      <div class="row with-icon">
        <span class="icon-tile" style="background: var(--indigo);"><Icon name="search" size={16} stroke={2.4} /></span>
        <span class="row-title" style="flex: 1;">Engine</span>
        <span class="row-value">{status ? (status.neural_model_installed ? "MiniLM neural" : "Instant") : "--"}</span>
      </div>
      <div class="row with-icon">
        <span class="icon-tile" style="background: var(--teal);"><Icon name="database" size={16} /></span>
        <span class="row-title" style="flex: 1;">Indexed notes</span>
        <span class="row-value numeric">{status ? `${status.indexed_notes} of ${status.total_notes}` : "--"}</span>
      </div>
      <button class="row with-icon" disabled={busy !== null} onclick={installMiniLm}>
        <span class="icon-tile" style="background: var(--blue);"><Icon name="download" size={16} stroke={2.4} /></span>
        <span class="row-main">
          <span class="row-title" style="color: var(--accent);">
            {status?.neural_model_installed ? "Re-download MiniLM" : "Download MiniLM"}
          </span>
        </span>
        <span class="row-value">23 MB</span>
      </button>
    </div>
    <div class="section-footer">
      MiniLM understands meaning, not just keywords, so related notes are found even when the words differ. It runs fully on this device.
    </div>
  </section>

  <section>
    <div class="section-header">On-device language model</div>
    <div class="list">
      {#each PRESETS as p (p.id)}
        {@const has = installed.has(p.filename)}
        <div class="row with-icon">
          <span class="icon-tile" style="background: var(--purple);"><Icon name="cpu" size={16} /></span>
          <span class="row-main">
            <span class="row-title">{p.name}</span>
            <span class="row-subtitle">{p.detail}</span>
          </span>
          {#if has}
            <span class="installed"><Icon name="check" size={16} stroke={2.8} /> Installed</span>
          {:else}
            <button
              class="btn get-btn"
              disabled={busy !== null || (status !== null && !status.llm_supported)}
              onclick={() => downloadPreset(p)}
            >
              {busy === p.id ? "..." : "Get"}
            </button>
          {/if}
        </div>
      {/each}
      <button class="row with-icon" disabled={busy !== null} onclick={importGguf}>
        <span class="icon-tile" style="background: var(--gray);"><Icon name="folder" size={16} /></span>
        <span class="row-title" style="color: var(--accent);">Import .gguf File</span>
      </button>
    </div>
    <div class="section-footer">
      {#if status && !status.llm_supported}
        This build doesn't include the language model runtime. Quick summaries still work.
      {:else}
        The model loads only while answering a question, then frees memory right away. Pick it under Brain, Ask.
      {/if}
    </div>
  </section>

  {#if status && status.gguf_models.length > 0}
    <section>
      <div class="section-header">Installed models</div>
      <div class="list">
        {#each status.gguf_models as m (m.filename)}
          <div class="row">
            <span class="row-main">
              <span class="row-title">{m.filename.replace(/\.gguf$/i, "")}</span>
              <span class="row-subtitle numeric">{formatBytes(m.size_bytes)}</span>
            </span>
            <button class="circle-btn" style="color: var(--red);" aria-label={`Delete ${m.filename}`} onclick={() => removeModel(m.filename)}>
              <Icon name="trash" size={17} />
            </button>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <section>
    <div class="section-header">Backup</div>
    <div class="list">
      <button class="row with-icon" disabled={busy !== null} onclick={exportBackup}>
        <span class="icon-tile" style="background: var(--green);"><Icon name="share" size={16} stroke={2.4} /></span>
        <span class="row-title" style="color: var(--accent);">Export Backup</span>
      </button>
      <button class="row with-icon" disabled={busy !== null} onclick={importBackup}>
        <span class="icon-tile" style="background: var(--orange);"><Icon name="download" size={16} stroke={2.4} /></span>
        <span class="row-title" style="color: var(--accent);">Import Backup</span>
      </button>
      <label class="row with-icon">
        <span class="icon-tile" style="background: var(--red);"><Icon name="reset" size={16} stroke={2.4} /></span>
        <span class="row-title" style="flex: 1;">Replace existing data</span>
        <input class="switch" type="checkbox" bind:checked={replaceOnImport} />
      </label>
    </div>
    <div class="section-footer">
      Off: the backup is merged with what's here. On: everything is erased first, then the backup is restored.
    </div>
  </section>

  <section>
    <div class="list">
      <div class="row with-icon">
        <span class="icon-tile" style="background: var(--gray);"><Icon name="info" size={16} /></span>
        <span class="row-title" style="flex: 1;">Version</span>
        <span class="row-value">0.1.0</span>
      </div>
      <div class="row with-icon">
        <span class="icon-tile" style="background: var(--blue);"><Icon name="lock" size={16} /></span>
        <span class="row-title" style="flex: 1;">Privacy</span>
        <span class="row-value">Stays on device</span>
      </div>
    </div>
    <div class="section-footer">
      MindHabit works offline. Nothing leaves your phone unless you download a model or export a backup.
    </div>
  </section>
</div>

<style>
  .busy-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .spinner {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 2px solid var(--fill-strong);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
    flex-shrink: 0;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .get-btn {
    min-width: 64px;
    min-height: 30px;
    padding: 5px 14px;
    font-weight: 700;
  }

  .installed {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--label-2);
    font-size: 15px;
  }
</style>
