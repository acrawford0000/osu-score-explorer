<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { ArrowDownToLine, CircleCheck, RefreshCw } from '@lucide/svelte';
  import { version } from '../../package.json';

  let { settings, configure }: { settings: boolean; configure: () => void } = $props();
  type Mode = 'automatic' | 'notify' | 'manual';
  type Release = { version: string; notes: string; ready: boolean };
  type Startup = { installed: boolean; release: Release | null; warning: string | null };
  const onCloseKey = 'sx-update-on-close';
  let installed = $state(false);
  let initialized = $state(false);
  let mode = $state<Mode>('manual');
  let always = $state(false);
  let remember = $state(false);
  let scheduled = $state(false);
  let dismissed = $state(false);
  let release = $state.raw<Release | null>(null);
  let action = $state('');
  let error = $state('');
  let checked = $state(false);
  let limited = $state(false);
  let downloading = $state(false);
  let cancelling = $state(false);
  let showNotice = $state(false);
  let modeKey = $derived(installed ? 'sx-update-mode' : 'sx-portable-update-mode');
  let headline = $derived(
    scheduled
      ? 'Will update when you close Score Explorer'
      : release?.ready
        ? 'Verified and ready to install'
        : release
          ? 'Update available'
          : checked
            ? 'You’re up to date'
            : '',
  );

  async function schedule(next: boolean, persist = false) {
    if (action) return;
    error = '';
    action = 'Saving…';
    try {
      await invoke('schedule_update', { scheduled: next });
      scheduled = next;
      if (persist) {
        localStorage.setItem(onCloseKey, String(next));
        always = next;
      }
      remember = false;
      dismissed = false;
    } catch (reason) {
      error = String(reason);
    } finally {
      action = '';
    }
  }

  async function setAlways(next: boolean) {
    if (release?.ready) {
      await schedule(next, true);
    } else {
      always = next;
      localStorage.setItem(onCloseKey, String(next));
    }
  }

  async function later() {
    if (scheduled) await schedule(false);
    if (!scheduled) {
      dismissed = true;
      remember = false;
    }
  }

  async function cancelDownload() {
    cancelling = true;
    try {
      await invoke('cancel_update_download');
    } catch (reason) {
      error = String(reason);
    }
  }

  async function discard() {
    try {
      await invoke('discard_update');
      release = null;
      scheduled = false;
      dismissed = true;
      checked = false;
      error = '';
    } catch (reason) {
      error = String(reason);
    }
  }

  async function download(automatic = false) {
    if (action || !installed || !release || release.ready) return;
    downloading = true;
    cancelling = false;
    action = 'Downloading and verifying…';
    error = '';
    try {
      const result = await invoke<Release | null>('download_update', { automatic });
      if (cancelling) {
        if (result) await discard();
        return;
      }
      limited = !result;
      if (result) {
        release = result;
        dismissed = false;
      }
    } catch (reason) {
      if (!cancelling) error = String(reason);
    } finally {
      downloading = false;
      cancelling = false;
      action = '';
    }
    if (release?.ready && always) await schedule(true);
  }

  async function check(background = false) {
    if (
      action ||
      !initialized ||
      release?.ready ||
      (background && (mode === 'manual' || showNotice))
    )
      return;
    action = 'Checking…';
    error = '';
    limited = false;
    checked = false;
    const previous = release?.version;
    try {
      release = await invoke<Release | null>('check_update');
      checked = true;
      if (!background || release?.version !== previous) dismissed = false;
    } catch (reason) {
      error = String(reason);
    } finally {
      action = '';
    }
    if (checked && installed && mode === 'automatic' && release && !dismissed) await download(true);
  }

  async function changeMode(next: Mode) {
    localStorage.setItem(modeKey, next);
    showNotice = false;
    mode = next;
    if (downloading) await cancelDownload();
    if (next === 'manual' && scheduled) await schedule(false, true);
    if (next !== 'manual' && !downloading) await check();
  }

  async function restart() {
    action = 'Preparing to restart…';
    error = '';
    try {
      await invoke('restart_and_update');
    } catch (reason) {
      error = String(reason);
      action = '';
    }
  }

  async function openReleases() {
    try {
      await invoke('open_releases');
    } catch {
      error = 'Visit github.com/acrawford0000/osu-score-explorer/releases/latest in your browser.';
    }
  }

  onMount(() => {
    let stopped = false;
    let unlisten: (() => void) | undefined;
    const timer = window.setInterval(() => void check(true), 24 * 60 * 60 * 1000);
    async function start() {
      unlisten = await listen<string>('update-blocked', ({ payload }) => {
        action = '';
        scheduled = false;
        dismissed = false;
        error = payload + ' You can also close now without updating.';
        document.getElementById('app-updates')?.scrollIntoView({ block: 'nearest' });
      });
      if (stopped) return unlisten();
      const initial = await invoke<Startup>('update_startup');
      if (stopped) return;
      installed = initial.installed;
      const saved = localStorage.getItem(modeKey);
      mode = saved === 'manual' || saved === 'notify' ? saved : installed ? 'automatic' : 'manual';
      always = installed && localStorage.getItem(onCloseKey) === 'true';
      showNotice = installed && !saved && !initial.release && !initial.warning;
      initialized = true;
      release = initial.release;
      if (initial.warning) error = initial.warning;
      else if (release?.ready && always) await schedule(true);
      else if (!release && !showNotice) await check(true);
    }
    void start().catch((reason) => {
      error = String(reason);
    });
    return () => {
      stopped = true;
      window.clearInterval(timer);
      unlisten?.();
    };
  });
</script>

{#if settings || (release && !dismissed) || (showNotice && !dismissed)}
  <section id="app-updates" class="updates" aria-label="App updates">
    {#if settings}
      <div class="row">
        <RefreshCw size={17} />
        <h2>App updates</h2>
        <span class="version"
          >v{version}{initialized && !installed ? ' · Portable / standalone' : ''}</span
        >
        <button class="text-button push" onclick={openReleases}>GitHub Releases ↗</button>
      </div>
      {#if initialized}
        <div class="row">
          <label
            >Update mode
            <select
              value={mode}
              disabled={(!!action && !downloading) || cancelling}
              onchange={(event) => changeMode(event.currentTarget.value as Mode)}
            >
              {#if installed}<option value="automatic">Automatic (recommended)</option>{/if}
              <option value="notify">Notify only</option>
              <option value="manual">Manual</option>
            </select>
          </label>
          {#if installed}
            <label
              ><input
                type="checkbox"
                checked={always}
                disabled={!!action}
                onchange={(event) => setAlways(event.currentTarget.checked)}
              />Always update when I close</label
            >
          {/if}
          {#if !release?.ready}
            <button class="button small push" disabled={!!action} onclick={() => check()}
              >Check for updates</button
            >
          {/if}
        </div>
        <p>
          {#if mode === 'automatic'}
            Check GitHub on launch and daily while open. Download signed updates automatically on
            unmetered connections.
          {:else if mode === 'notify'}
            Check GitHub on launch and daily while open. You choose when to download.
          {:else}
            Check GitHub only when you ask.
          {/if}
          {#if installed}
            {always
              ? 'Verified updates install on close without reopening the app.'
              : 'You choose when to install.'}
          {:else}
            To update, extract the new portable archive into a fresh folder. Your library stays on
            this device.
          {/if}
        </p>
      {/if}
    {:else if showNotice && !release}
      <div class="row">
        <ArrowDownToLine size={17} />
        <div class="intro">
          <strong>Automatic updates</strong>
          <p>
            Score Explorer can download signed updates on unmetered connections. You choose when to
            install.
          </p>
        </div>
        <button class="text-button" onclick={configure}>Update settings</button>
        <button class="button small" onclick={() => changeMode('automatic')}>Got it</button>
      </div>
    {/if}
    {#if showNotice && settings}
      <button class="button small" onclick={() => changeMode(mode)}>Save update preference</button>
    {/if}
    {#if release || action || (settings && checked && !error)}
      <div class="row" role="status">
        {#if release?.ready}<CircleCheck size={17} />{:else if release}<ArrowDownToLine
            size={17}
          />{/if}
        {#if release}<strong>v{release.version}</strong>{/if}
        <span>{action || headline}</span>
        {#if release && !settings}<button class="text-button push" onclick={configure}
            >Update settings</button
          >{/if}
      </div>
    {/if}
    {#if release}
      {#if limited}<p>
          Windows reports a metered or unknown connection. Download manually to continue.
        </p>{/if}
      {#if release.notes}<details>
          <summary>What's new?</summary>
          <p class="notes">{release.notes}</p>
        </details>{/if}
      <div class="row">
        {#if release.ready}
          {#if scheduled}
            <button class="button small" disabled={!!action} onclick={later}>Skip this close</button
            >
          {:else}
            <button
              class="button primary small"
              disabled={!!action}
              onclick={() => schedule(true, remember)}>Update when I close</button
            >
            {#if !always}<label
                ><input type="checkbox" disabled={!!action} bind:checked={remember} />Remember my
                choice</label
              >{/if}
          {/if}
          <button class="button small" disabled={!!action} onclick={restart}
            >Restart and update</button
          >
          {#if settings}
            <button class="text-button" disabled={!!action} onclick={discard}
              >Discard download</button
            >
          {/if}
        {:else if downloading}
          <button class="button small" disabled={cancelling} onclick={cancelDownload}
            >Cancel download</button
          >
        {:else if installed}
          <button class="button primary small" disabled={!!action} onclick={() => download()}
            >Download update</button
          >
        {:else}
          <button class="button small" onclick={openReleases}>Get portable archive ↗</button>
        {/if}
        {#if !scheduled && !dismissed && !downloading}<button
            class="text-button"
            disabled={!!action}
            onclick={later}>Later</button
          >{/if}
        {#if dismissed}<span>Remind me next launch</span>{/if}
      </div>
    {/if}
    {#if error}<div class="row" role="alert">
        {error}
        <button class="text-button" onclick={openReleases}>Open releases ↗</button>
      </div>{/if}
  </section>
{/if}

<style>
  .updates {
    display: grid;
    gap: 12px;
    margin: 0 0 20px;
    padding: 17px 20px;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 9px;
    font-size: 12px;
  }
  .row,
  label {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 15px;
  }
  label {
    gap: 8px;
  }
  .intro {
    flex: 1 1 300px;
  }
  .push {
    margin-left: auto;
  }
  .row :global(svg),
  summary,
  [role='alert'] {
    color: var(--accent);
  }
  h2 {
    font-size: 16px;
  }
  .version,
  p {
    color: var(--muted);
  }
  p {
    font-size: 12px;
    line-height: 1.65;
    margin: 0;
  }
  input[type='checkbox'] {
    width: 15px;
    height: 15px;
    accent-color: var(--accent);
  }
  summary {
    cursor: pointer;
  }
  .notes {
    white-space: pre-wrap;
    max-height: 11em;
    overflow: auto;
    overflow-wrap: anywhere;
    margin-top: 8px;
  }
</style>
