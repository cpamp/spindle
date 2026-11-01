<script lang="ts">
  import type { ChangedFile } from "../../services/git";
  let { files }: { files: ChangedFile[] } = $props();
</script>
<ul aria-label="Changed files">
  {#each files as file, i (i)}
    <li><code title="Index / working tree status; ? untracked, ! ignored">{file.status}</code><span>{file.originalPath ? `${file.originalPath} → ` : ""}{file.path}</span></li>
  {/each}
</ul>
<style>
  ul { list-style: none; padding: 0; margin: 4px 0; overflow: auto; max-height: 240px; }
  li { display: flex; gap: 10px; font-size: 12px; }
  code { color: var(--warn); min-width: 2ch; }
  span { white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
