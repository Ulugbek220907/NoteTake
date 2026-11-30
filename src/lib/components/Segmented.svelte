<script lang="ts" generics="T extends string">
  interface Option {
    value: T;
    label: string;
  }

  interface Props {
    options: Option[];
    value: T;
    disabled?: boolean;
    label?: string;
    onchange?: (value: T) => void;
  }

  let { options, value = $bindable(), disabled = false, label, onchange }: Props = $props();

  function select(v: T) {
    if (disabled || v === value) return;
    value = v;
    onchange?.(v);
  }
</script>

<div class="segmented" role="radiogroup" aria-label={label}>
  {#each options as opt (opt.value)}
    <button
      type="button"
      role="radio"
      aria-checked={opt.value === value}
      class:active={opt.value === value}
      {disabled}
      onclick={() => select(opt.value)}
    >
      {opt.label}
    </button>
  {/each}
</div>
