<script lang="ts">
  // The open context menu (ui.menu). Closes on Escape, outside clicks, blur and scrolling.
  import { ui, type MenuSpec } from "../state/ui.svelte";

  let { menu }: { menu: MenuSpec } = $props();
  let element: HTMLDivElement;
  let position = $state({ left: 0, top: 0 });

  const buttons = () => [...element.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];

  $effect(() => {
    // Keep the menu inside the window.
    const { width, height } = element.getBoundingClientRect();
    position = {
      left: Math.max(4, Math.min(menu.x, window.innerWidth - width - 4)),
      top: Math.max(4, Math.min(menu.y, window.innerHeight - height - 4)),
    };
    buttons()[0]?.focus();
    const close = () => (ui.menu = null);
    const outside = (event: PointerEvent) => {
      if (!element.contains(event.target as Node)) close();
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    document.addEventListener("scroll", close, true);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
      document.removeEventListener("scroll", close, true);
    };
  });

  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      ui.menu = null;
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const list = buttons();
    const index = list.indexOf(document.activeElement as HTMLButtonElement);
    const step = event.key === "ArrowDown" ? 1 : -1;
    list[(index + step + list.length) % list.length]?.focus();
  }
</script>

<div
  class="menu"
  role="menu"
  tabindex="-1"
  bind:this={element}
  style:left="{position.left}px"
  style:top="{position.top}px"
  onkeydown={keydown}
>
  {#each menu.items as item, i (i)}
    {#if item === "separator"}
      <hr />
    {:else}
      <button
        role={item.checked === undefined ? "menuitem" : "menuitemradio"}
        aria-checked={item.checked}
        class:danger={item.danger}
        class:choice={item.checked !== undefined}
        disabled={item.disabled}
        title={item.title}
        onclick={() => {
          ui.menu = null;
          item.action();
        }}
        >{#if item.checked !== undefined}<span class="check" aria-hidden="true">{item.checked ? "✓" : ""}</span>{/if}{item.label}</button
      >
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 10;
    min-width: 190px;
    padding: 4px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 5px;
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.45);
  }
  button {
    display: block;
    width: 100%;
    padding: 4px 10px;
    text-align: left;
    background: none;
    border: 0;
    border-radius: 3px;
  }
  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--selected);
    outline: none;
  }
  /* Override the global button.danger fill from app.css; menu items only tint the text. */
  button.danger {
    color: var(--danger);
    background: none;
    border-color: transparent;
    filter: none;
  }
  button.danger:hover:not(:disabled),
  button.danger:focus-visible {
    background: var(--selected);
    filter: none;
  }
  .check {
    display: inline-block;
    width: 1.2em;
    margin-left: -2px;
  }
  hr {
    margin: 4px 2px;
    border: 0;
    border-top: 1px solid var(--border);
  }
</style>
