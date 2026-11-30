<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    progress: number;
    size?: number;
    stroke?: number;
    color?: string;
    children?: Snippet;
  }

  let { progress, size = 32, stroke = 4, color = "var(--accent)", children }: Props = $props();

  const radius = $derived((size - stroke) / 2);
  const circumference = $derived(2 * Math.PI * radius);
  const clamped = $derived(Math.max(0, Math.min(1, Number.isFinite(progress) ? progress : 0)));
</script>

<div class="ring" style={`width:${size}px;height:${size}px;`}>
  <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} aria-hidden="true">
    <circle
      cx={size / 2}
      cy={size / 2}
      r={radius}
      fill="none"
      stroke={color}
      stroke-opacity="0.2"
      stroke-width={stroke}
    />
    <circle
      cx={size / 2}
      cy={size / 2}
      r={radius}
      fill="none"
      stroke={color}
      stroke-width={stroke}
      stroke-linecap="round"
      stroke-dasharray={circumference}
      stroke-dashoffset={circumference * (1 - clamped)}
      transform={`rotate(-90 ${size / 2} ${size / 2})`}
      style="transition: stroke-dashoffset 0.5s cubic-bezier(0.3, 0.7, 0.4, 1);"
    />
  </svg>
  {#if children}
    <div class="ring-center">{@render children()}</div>
  {/if}
</div>

<style>
  .ring {
    position: relative;
    flex-shrink: 0;
  }
  .ring svg {
    display: block;
  }
  .ring-center {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }
</style>
