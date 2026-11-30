<script lang="ts">
  import type { Snippet } from "svelte";
  import { onMount } from "svelte";

  interface Props {
    title: string;
    eyebrow?: string;
    leading?: Snippet;
    trailing?: Snippet;
  }

  let { title, eyebrow, leading, trailing }: Props = $props();

  let scrolled = $state(false);

  onMount(() => {
    const onScroll = () => {
      scrolled = window.scrollY > 36;
    };
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  });
</script>

<div class="nav-bar" class:scrolled>
  <div class="nav-bar-inner">
    <div class="nav-leading">{@render leading?.()}</div>
    <div class="nav-bar-title" aria-hidden="true">{title}</div>
    <div class="nav-trailing">{@render trailing?.()}</div>
  </div>
</div>

<div class="large-title-block">
  {#if eyebrow}
    <div class="eyebrow">{eyebrow}</div>
  {/if}
  <h1 class="large-title">{title}</h1>
</div>
