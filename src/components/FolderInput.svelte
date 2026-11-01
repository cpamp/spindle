<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";

  let { label, value = $bindable(""), placeholder = "", required = false }: {
    label: string;
    value?: string;
    placeholder?: string;
    required?: boolean;
  } = $props();

  // The path stays editable; Browse only fills it. A cancelled picker returns null.
  async function browse() {
    const picked = await open({ directory: true, defaultPath: value.trim() || undefined, title: label });
    if (typeof picked === "string") value = picked;
  }
</script>

<label>{label}
  <span class="row">
    <input bind:value {placeholder} {required} spellcheck="false" />
    <button type="button" onclick={browse}>Browse…</button>
  </span>
</label>

<style>
  .row {
    display: flex;
    gap: 6px;
  }
  .row input {
    flex: 1;
    min-width: 0;
  }
</style>
