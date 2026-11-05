<script lang="ts">
  // A dropdown of branches that can be typed in to search. Only a listed branch, or nothing,
  // becomes the value; other text is put back when the field settles.
  import { filterBranches, resolveBranch } from "./branchInput";

  let {
    label,
    branches,
    value = $bindable(""),
    placeholder = "Search branches",
    required = false,
  }: {
    label: string;
    branches: string[];
    value?: string;
    placeholder?: string;
    required?: boolean;
  } = $props();

  const id = $props.id();
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLUListElement>();
  let text = $derived(value);
  let open = $state(false);
  // Until something is typed, the list shows every branch rather than just the current one.
  let searching = $state(false);
  let active = $state(-1);
  let position = $state({ left: 0, width: 0, top: 0 as number | null, bottom: null as number | null });
  const matches = $derived(searching ? filterBranches(branches, text) : branches);

  // Fixed, so the list isn't clipped by a dialog that scrolls.
  function place() {
    if (!input) return;
    const rect = input.getBoundingClientRect();
    const above = rect.top;
    const below = window.innerHeight - rect.bottom;
    const up = below < 120 && above > below;
    position = {
      left: rect.left,
      width: rect.width,
      top: up ? null : rect.bottom + 2,
      bottom: up ? window.innerHeight - rect.top + 2 : null,
    };
  }

  function show() {
    if (open) return;
    place();
    searching = false;
    active = branches.indexOf(value);
    open = true;
  }

  function settle(next: string | undefined) {
    if (next === undefined) return;
    value = next;
    text = next;
    open = false;
    searching = false;
  }

  $effect(() => {
    if (!open) return;
    // Capture, because scroll events on the dialog don't bubble to the window.
    window.addEventListener("scroll", place, true);
    window.addEventListener("resize", place);
    return () => {
      window.removeEventListener("scroll", place, true);
      window.removeEventListener("resize", place);
    };
  });

  $effect(() => {
    if (open && active >= 0) list?.children[active]?.scrollIntoView({ block: "nearest" });
  });

  function typed() {
    show();
    searching = true;
    active = text.trim() && matches.length ? 0 : -1;
  }

  function move(step: number) {
    if (!open) return show();
    if (matches.length) active = (active + step + matches.length) % matches.length;
  }

  function keydown(event: KeyboardEvent) {
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        move(1);
        break;
      case "ArrowUp":
        event.preventDefault();
        move(-1);
        break;
      case "Enter":
        // With the list closed, Enter submits the form as usual.
        if (!open) break;
        event.preventDefault();
        if (active >= 0) settle(matches[active]);
        else if (!text.trim()) settle("");
        break;
      case "Tab":
        if (open && active >= 0) settle(matches[active]);
        break;
      case "Escape":
        // Closes only the list, not the dialog around it.
        if (!open) break;
        event.preventDefault();
        event.stopPropagation();
        text = value;
        open = false;
        searching = false;
        break;
    }
  }
</script>

<div>
  <label>{label}
    <span class="field">
      <input
        bind:this={input}
        bind:value={text}
        role="combobox"
        aria-expanded={open}
        aria-controls="{id}-list"
        aria-autocomplete="list"
        aria-activedescendant={open && active >= 0 ? `${id}-${active}` : undefined}
        autocomplete="off"
        spellcheck="false"
        {placeholder}
        {required}
        oninput={typed}
        onkeydown={keydown}
        onclick={(e) => { if (!open) { show(); e.currentTarget.select(); } }}
        onfocus={(e) => e.currentTarget.select()}
        onblur={() => settle(resolveBranch(branches, text, value))}
      />
      <span class="arrow" aria-hidden="true">▾</span>
    </span>
  </label>
  {#if open}
    <ul
      bind:this={list}
      id="{id}-list"
      role="listbox"
      aria-label={label}
      style:left="{position.left}px"
      style:width="{position.width}px"
      style:top={position.top === null ? undefined : `${position.top}px`}
      style:bottom={position.bottom === null ? undefined : `${position.bottom}px`}
    >
      {#each matches as branch, index (branch)}
        <li
          id="{id}-{index}"
          role="option"
          tabindex="-1"
          aria-selected={branch === value}
          class:active={index === active}
          class:current={branch === value}
          onmouseenter={() => (active = index)}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => settle(branch)}
          onkeydown={keydown}
        >{branch}</li>
      {:else}
        <li class="none" role="presentation">No matching branch</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .field {
    position: relative;
    display: block;
  }
  input {
    padding-right: 20px;
  }
  .arrow {
    position: absolute;
    top: 50%;
    right: 6px;
    transform: translateY(-50%);
    color: var(--muted);
    pointer-events: none;
  }
  ul {
    position: fixed;
    z-index: 10;
    max-height: 200px;
    margin: 0;
    padding: 2px;
    overflow-y: auto;
    list-style: none;
    font-size: 12px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  li {
    padding: 3px 6px;
    overflow: hidden;
    color: var(--text);
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
    border-radius: 3px;
  }
  li.current {
    font-weight: 600;
  }
  li.active {
    background: var(--selected);
  }
  li.none {
    color: var(--muted);
    cursor: default;
  }
</style>
