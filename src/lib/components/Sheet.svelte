<script lang="ts">
  import type { Snippet } from "svelte";
  import { onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fade, fly } from "svelte/transition";

  interface Props {
    title?: string;
    onclose: () => void;
    leading?: Snippet;
    trailing?: Snippet;
    children: Snippet;
    /** Full-height page sheet (editor) instead of a content-sized sheet. */
    full?: boolean;
    /** Grouped gray background (forms) instead of plain surface. */
    grouped?: boolean;
  }

  let { title, onclose, leading, trailing, children, full = false, grouped = false }: Props =
    $props();

  onMount(() => {
    const prev = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onclose();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      document.body.style.overflow = prev;
      window.removeEventListener("keydown", onKey);
    };
  });
</script>

<div class="sheet-root">
  <button
    class="sheet-backdrop"
    aria-label="Close"
    tabindex="-1"
    transition:fade={{ duration: 200 }}
    onclick={onclose}
  ></button>
  <div
    class="sheet"
    class:full
    class:grouped
    role="dialog"
    aria-modal="true"
    aria-label={title}
    transition:fly={{ y: 600, duration: 320, easing: cubicOut, opacity: 1 }}
  >
    <div class="grabber" aria-hidden="true"></div>
    <header class="sheet-nav">
      <div class="nav-leading">{@render leading?.()}</div>
      <div class="sheet-title">{title ?? ""}</div>
      <div class="nav-trailing">{@render trailing?.()}</div>
    </header>
    <div class="sheet-body">
      {@render children()}
    </div>
  </div>
</div>

<style>
  .sheet-root {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }

  .sheet-backdrop {
    position: absolute;
    inset: 0;
    background: var(--backdrop);
    cursor: default;
  }

  .sheet {
    position: relative;
    width: 100%;
    max-width: 640px;
    max-height: calc(100dvh - env(safe-area-inset-top, 0px) - 12px);
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-radius: 12px 12px 0 0;
    box-shadow: 0 -2px 20px rgba(0, 0, 0, 0.12);
    padding-bottom: env(safe-area-inset-bottom, 0px);
  }

  .sheet.grouped {
    background: var(--bg);
  }

  @media (prefers-color-scheme: dark) {
    .sheet {
      background: var(--surface);
    }
    .sheet.grouped {
      background: #1c1c1e;
    }
    .sheet.grouped :global(.list),
    .sheet.grouped :global(.row),
    .sheet.grouped :global(.card) {
      background: #2c2c2e;
    }
  }

  .sheet.full {
    height: calc(100dvh - env(safe-area-inset-top, 0px) - 12px);
  }

  .grabber {
    width: 36px;
    height: 5px;
    border-radius: 3px;
    background: var(--label-3);
    margin: 5px auto 0;
    flex-shrink: 0;
  }

  .sheet-nav {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    height: 48px;
    padding: 0 8px;
    flex-shrink: 0;
  }

  .sheet-title {
    font-size: 17px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 52vw;
  }

  .sheet-body {
    flex: 1;
    overflow-y: auto;
    -webkit-overflow-scrolling: touch;
    overscroll-behavior: contain;
    padding: 4px 16px 24px;
  }

  @media (min-width: 700px) {
    .sheet-root {
      align-items: center;
    }
    .sheet {
      border-radius: 14px;
      max-height: 86dvh;
    }
    .sheet.full {
      height: 86dvh;
    }
  }
</style>
