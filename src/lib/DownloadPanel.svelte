<script lang="ts">
  import type { DownloadStatus } from './backend';
  let {
    automatic = $bindable(false),
    songs = $bindable(''),
    connectApi,
    folders,
    player,
    status,
    disabled,
    desktop,
    choose,
    start,
    pause,
  }: {
    automatic: boolean;
    songs: string;
    connectApi: () => void;
    folders: string[];
    player: string;
    status: DownloadStatus | null;
    disabled: boolean;
    desktop: boolean;
    choose: () => void;
    start: (action: 'new' | 'resume') => void;
    pause: () => void;
  } = $props();
  let batch = $derived(status?.batch);
  let confirming = $state(false);
  let blocked = $derived(!desktop || disabled || !!status?.running);
  let savedDestination = $derived(
    batch?.songs.replace(/^\\\\\?\\UNC\\/i, '\\\\').replace(/^\\\\\?\\/, ''),
  );
</script>

<details class="download-options">
  <summary>Missing beatmaps{batch?.resumable ? ' · saved batch' : ''}</summary>
  <label class="download-toggle"
    ><input type="checkbox" bind:checked={automatic} />Automatically download missing beatmaps after
    import · no video</label
  >
  <p class="muted">
    New batches use scores for {player || 'all players'}. Downloads include music and artwork.
    Scores and PP update as each mapset finishes.
  </p>
  <p class="muted">
    PP requires the exact version played. A mirror may only have a newer revision; those scores stay
    marked unavailable.
  </p>
  <label class="form-label"
    >Download to Songs folder
    <div class="path-input">
      <input
        aria-label="Beatmap download Songs folder"
        bind:value={songs}
        placeholder="Choose a stable Songs folder"
        disabled={status?.running}
      /><button class="button small" disabled={!desktop || status?.running} onclick={choose}
        >Choose folder</button
      >
    </div>
  </label>
  {#if folders.length}<label class="form-label"
      >Use a connected Songs folder
      <select
        aria-label="Connected download destination"
        value=""
        disabled={status?.running}
        onchange={(e) => {
          if (e.currentTarget.value) songs = e.currentTarget.value;
        }}
        ><option value="">Select a folder…</option>{#each folders as folder}<option value={folder}
            >{folder}</option
          >{/each}</select
      >
    </label>{/if}
  <p class="muted">
    Your osu!.db catalog is checked first. Connect the API to find beatmap IDs missing from the
    catalog.
  </p>
  <a
    href="#osu-api-settings"
    onclick={(e) => {
      e.preventDefault();
      connectApi();
    }}>Connect API</a
  >

  {#if batch}
    <p class="muted">
      {status?.running ? 'Current batch' : batch.resumable ? 'Saved batch' : 'Last batch'}
      · {batch.legacy
        ? 'Older queue with unknown player selection'
        : batch.playerLabel || batch.player || 'All players'}
      · <span style="overflow-wrap: anywhere">{savedDestination}</span>
    </p>
    {#if batch.legacy && batch.resumable}
      <p class="muted">Resuming this older queue can include maps for multiple players.</p>
    {/if}
    {#if automatic && batch.resumable && !status?.running}
      <p class="muted">Automatic downloads wait while a saved batch can be resumed.</p>
    {/if}
  {/if}

  <div class="setting-actions">
    {#if status?.running}
      <button class="button" onclick={pause}>Pause downloads</button>
    {:else if batch?.resumable}
      <button class="button" disabled={blocked} onclick={() => start('resume')}
        >Resume saved batch</button
      >
      <button
        class="button"
        disabled={blocked || !songs.trim()}
        aria-expanded={confirming}
        onclick={() => (confirming = !confirming)}>Start new batch…</button
      >
    {:else}
      <button class="button" disabled={blocked || !songs.trim()} onclick={() => start('new')}
        >Download missing beatmaps</button
      >
    {/if}
  </div>
  {#if batch?.resumable && confirming && !status?.running}
    <p>
      Start a batch for {player || 'all players'} in {songs}? This replaces the saved batch and
      keeps maps already installed.
    </p>
    <div class="setting-actions">
      <button
        class="button"
        disabled={blocked || !songs.trim()}
        onclick={() => {
          confirming = false;
          start('new');
        }}>Replace saved batch</button
      >
      <button class="button" onclick={() => (confirming = false)}>Keep saved batch</button>
    </div>
  {/if}
  {#if status?.message}<p role="status">{status.message}</p>{/if}
  {#if status?.running || status?.downloadedSets}<p class="muted">
      {status?.activeDownloads ?? 0} / 3 downloads active · {status?.downloadedSets ?? 0} downloaded ·
      {status?.installedSets ?? 0} installed this session
    </p>{/if}
  {#if status?.total}<p class="muted">
      {status.completed.toLocaleString()} ready · {status.pending.toLocaleString()} queued · {status.unavailable.toLocaleString()}
      unavailable or need API lookup
    </p>{/if}
  {#if status?.bytes}<p class="muted">
      {(status.bytes / 1048576).toFixed(1)} MiB{status.totalBytes
        ? ` / ${(status.totalBytes / 1048576).toFixed(1)} MiB`
        : ''}
    </p>{/if}
  {#if status?.issues.length}<ul class="download-issues">
      {#each status.issues as issue}<li>{issue}</li>{/each}
    </ul>{/if}
</details>
