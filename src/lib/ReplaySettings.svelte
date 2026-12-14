<script lang="ts">
  import { onMount } from 'svelte';
  import {
    chooseReplayLauncher,
    clearReplayLauncher,
    displayReplayPath,
    getReplayLaunchers,
    replayTargets,
    setReplayPreference,
    type ReplayDestination,
    type ReplayLaunchers,
  } from './replayActions';

  let { desktop, autoReveal = $bindable(false) }: { desktop: boolean; autoReveal: boolean } =
    $props();
  const clients = [
    { value: 'stable', label: 'osu!stable' },
    { value: 'lazer', label: 'osu!lazer' },
  ] as const;

  let settings = $state<ReplayLaunchers | null>(null);
  let pending = $state(false);
  let error = $state('');

  async function save(action: () => Promise<ReplayLaunchers>) {
    if (!desktop || pending) return;

    pending = true;
    error = '';
    try {
      settings = await action();
    } catch (reason) {
      error = String(reason);
    } finally {
      pending = false;
    }
  }

  onMount(() => {
    void save(getReplayLaunchers);
  });

  async function prefer(event: Event & { currentTarget: HTMLSelectElement }) {
    const destination = event.currentTarget.value as ReplayDestination;
    event.currentTarget.value = settings?.preferred ?? 'default';
    await save(() => setReplayPreference(destination));
  }
</script>

<details class="replay-settings">
  <summary>Replay actions</summary>
  <label class="reveal-option">
    <input type="checkbox" bind:checked={autoReveal} disabled={!desktop} />
    Show in folder after exporting a replay
  </label>

  {#if desktop && settings}
    <label class="launcher-option">
      Open in osu! uses
      <select value={settings.preferred} onchange={prefer} disabled={pending}>
        {#each replayTargets as target (target.value)}
          <option
            value={target.value}
            disabled={target.value !== 'default' && !settings[target.value]}>{target.label}</option
          >
        {/each}
      </select>
    </label>
    <p class="muted">
      System default uses your .osr file association. Set a launcher below to choose a specific
      client. On macOS or Linux, stable needs a Wine launcher that accepts an absolute replay path.
    </p>
    <div class="launcher-list">
      {#each clients as client (client.value)}
        {@const launcher = settings[client.value]}
        <div class="launcher-row">
          <div>
            <strong>{client.label}</strong>
            {#if launcher}
              <code>{displayReplayPath(launcher)}</code>
            {:else}
              <span class="muted">No launcher selected</span>
            {/if}
          </div>
          <div class="setting-actions">
            <button
              class="button small"
              type="button"
              aria-label={launcher
                ? 'Change ' + client.label + ' launcher'
                : 'Choose ' + client.label + ' launcher'}
              disabled={pending}
              onclick={() => save(() => chooseReplayLauncher(client.value))}
              >{launcher ? 'Change' : 'Choose'}</button
            >
            {#if launcher}
              <button
                class="text-button"
                type="button"
                aria-label={'Clear ' + client.label + ' launcher'}
                disabled={pending}
                onclick={() => save(() => clearReplayLauncher(client.value))}>Clear</button
              >
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {:else if desktop && pending}
    <p role="status">Loading replay settings…</p>
  {:else if !desktop}
    <p class="muted">Replay actions are available in the desktop app.</p>
  {/if}

  {#if error}
    <p role="alert">{error}</p>
    {#if !settings}
      <button type="button" class="text-button" onclick={() => save(getReplayLaunchers)}>
        Retry loading replay settings
      </button>
    {/if}
  {/if}
</details>

<style>
  .replay-settings {
    margin-block: 0.75rem;
    padding-block: 0.65rem;
    border-block-start: 1px solid var(--border);
  }
  summary {
    cursor: pointer;
    font-weight: 650;
  }
  .reveal-option,
  .launcher-option {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin-block: 0.65rem;
  }
  .launcher-list {
    display: grid;
    gap: 0.5rem;
  }
  .launcher-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.45rem;
    padding: 0.5rem;
    border: 1px solid var(--border);
    border-radius: 0.35rem;
  }
  .launcher-row code,
  .launcher-row span {
    display: block;
    overflow-wrap: anywhere;
    font-size: 0.75em;
  }
  .launcher-row .setting-actions {
    margin: 0;
  }
</style>
