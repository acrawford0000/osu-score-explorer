<script lang="ts">
  import { ArrowUpRight, FolderOpen } from '@lucide/svelte';
  import { openReplay, replayTargets, revealReplay, type ReplayDestination } from './replayActions';

  let { path, desktop }: { path: string; desktop: boolean } = $props();

  let pending = $state(false);
  let feedback = $state<{ path: string; text: string; failed: boolean } | null>(null);
  let showFeedback = $derived(feedback?.path === path ? feedback : null);

  async function run(action: 'open' | 'reveal', destination?: ReplayDestination) {
    if (!desktop || pending) return;

    const saved = path;
    pending = true;
    feedback = null;
    try {
      if (action === 'reveal') await revealReplay(saved);
      else await openReplay(saved, destination);
      feedback = {
        path: saved,
        text: action === 'open' ? 'Replay sent to the selected app.' : 'Opened the replay folder.',
        failed: false,
      };
    } catch (error) {
      feedback = { path: saved, text: String(error), failed: true };
    } finally {
      pending = false;
    }
  }
</script>

{#if desktop && path}
  <div class="replay-actions">
    <div class="setting-actions">
      <button class="button small" type="button" disabled={pending} onclick={() => run('reveal')}>
        <FolderOpen size={14} /> Show in folder
      </button>
      <button class="button small" type="button" disabled={pending} onclick={() => run('open')}>
        <ArrowUpRight size={14} /> Open in osu!
      </button>
      <details>
        <summary>Open with</summary>
        <div class="setting-actions">
          {#each replayTargets as target (target.value)}
            <button
              class="button small"
              type="button"
              disabled={pending}
              onclick={() => run('open', target.value)}>{target.label}</button
            >
          {/each}
        </div>
      </details>
    </div>
    {#if showFeedback}
      <p class="muted" role={showFeedback.failed ? 'alert' : 'status'}>{showFeedback.text}</p>
    {/if}
  </div>
{/if}

<style>
  .replay-actions {
    margin: 0.25rem 0 0.6rem;
  }
  .replay-actions p {
    margin: 0.25rem 0;
    overflow-wrap: anywhere;
  }
  summary {
    padding-block: 0.25rem;
    color: var(--muted);
    cursor: pointer;
    font-size: 0.75rem;
  }
</style>
