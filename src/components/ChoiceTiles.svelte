<script lang="ts" module>
  export interface Choice<Id extends string> {
    id: Id;
    label: string;
    /** Path data for a 24x24 outline icon. */
    icon: string;
    title?: string;
    disabled?: boolean;
  }
</script>

<script lang="ts" generics="T extends string">
  // A radio group drawn as a row of square icon tiles.
  let {
    label,
    name,
    choices,
    value,
    onchange,
  }: {
    label: string;
    name: string;
    choices: Choice<T>[];
    value: T;
    onchange: (id: T) => void;
  } = $props();
</script>

<div class="tiles" role="radiogroup" aria-label={label}>
  {#each choices as choice (choice.id)}
    <label class="tile" class:selected={value === choice.id} class:locked={choice.disabled} title={choice.title}>
      <input type="radio" {name} value={choice.id} checked={value === choice.id} disabled={choice.disabled} onchange={() => onchange(choice.id)} />
      <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><path d={choice.icon} /></svg>
      {choice.label}
    </label>
  {/each}
</div>

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }
  .tile {
    position: relative;
    align-items: center;
    justify-content: center;
    gap: 6px;
    aspect-ratio: 1;
    font-size: 12px;
    color: var(--text);
    text-align: center;
    cursor: pointer;
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  .tile:hover {
    background: var(--hover);
  }
  .tile.selected {
    background: var(--selected);
    border-color: var(--accent);
  }
  .tile:focus-within {
    outline: 1px solid var(--accent);
  }
  .tile.locked {
    cursor: default;
    background: none;
    opacity: 0.5;
  }
  .tile.locked.selected {
    background: var(--selected);
    opacity: 1;
  }
  /* Still the real radio, for keyboard use and screen readers. */
  .tile input {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
