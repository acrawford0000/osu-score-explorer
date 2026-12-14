<script lang="ts">
  import { ArrowLeftRight } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import {
    comparisonModes,
    formatDelta,
    formatMetric,
    modDescription,
    scoreDate,
    type ComparePage,
  } from './comparison';
  import type { ComparisonMessage, ComparisonReply } from './comparison.worker';
  import { displaySongName } from './model';
  import type { playerChoices, Score } from './model';

  let {
    scores,
    players,
    player,
    mode,
    preferRomanized,
    onOpen,
  }: {
    scores: Score[];
    players: ReturnType<typeof playerChoices>;
    player: string;
    mode: string;
    preferRomanized: boolean;
    onOpen: (score: Score) => void;
  } = $props();
  const songTitle = (score: Score) =>
    displaySongName(score.title, score.titleRomanized, preferRomanized);
  const songArtist = (score: Score) =>
    displaySongName(score.artist, score.artistRomanized, preferRomanized);

  let selectedLeft = $state('');
  let selectedRight = $state('');
  let search = $state('');
  let includeUnmatched = $state(false);
  let page = $state(0);
  let comparing = $state(false);
  let error = $state('');
  let worker = $state.raw<Worker | null>(null);
  let result = $state.raw<{ scope: string; page: ComparePage } | null>(null);
  let requestId = 0;
  let requestScope = '';
  let sentLibrary: Score[] | undefined;
  const size = 24;

  const left = $derived(
    players.find((p) => p.value === selectedLeft) ??
      players.find((p) => p.value === player) ??
      players[0],
  );
  const right = $derived(
    players.find((p) => p.value === selectedRight && p.value !== left?.value) ??
      players.find((p) => p.value !== left?.value),
  );
  const scope = $derived(JSON.stringify([left?.value, right?.value, mode]));
  const shown = $derived(result?.scope === scope ? result.page : null);
  const pageCount = $derived(Math.max(1, Math.ceil((shown?.total ?? 0) / size)));

  onMount(() => {
    try {
      const client = new Worker(new URL('./comparison.worker.ts', import.meta.url), {
        type: 'module',
      });
      client.onmessage = ({ data }: MessageEvent<ComparisonReply>) => {
        if (data.id !== requestId) return;
        result = { scope: requestScope, page: data.result };
        comparing = false;
      };
      client.onerror = () => {
        error = 'Could not compare these histories. Reopen this view to try again.';
        comparing = false;
      };
      worker = client;
      return () => client.terminate();
    } catch {
      error = 'Player comparison could not start. Reopen this view to try again.';
    }
  });

  $effect(() => {
    const client = worker;
    const a = left?.value;
    const b = right?.value;
    const rows = scores;
    const currentScope = scope;
    const id = ++requestId;
    if (!a || !b || !client) return;
    const query: ComparisonMessage = {
      type: 'compare',
      id,
      left: a,
      right: b,
      mode,
      search,
      includeUnmatched,
      page,
      size,
    };
    comparing = true;
    error = '';
    const timer = setTimeout(() => {
      try {
        requestScope = currentScope;
        if (sentLibrary !== rows) {
          client.postMessage({ type: 'library', scores: rows } satisfies ComparisonMessage);
          sentLibrary = rows;
        }
        client.postMessage(query);
      } catch {
        error = 'Could not read the imported histories for comparison.';
        comparing = false;
      }
    }, 100);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    void mode;
    page = 0;
  });

  function swapPlayers() {
    if (!left || !right) return;
    selectedLeft = right.value;
    selectedRight = left.value;
    page = 0;
  }
</script>

{#snippet resultCell(score: Score | undefined, name: string)}
  {#if score}
    <button
      type="button"
      class="score-button"
      disabled={comparing}
      aria-label={`Open ${name}’s score on ${songTitle(score)} played ${scoreDate(score)} UTC`}
      onclick={() => onOpen(score)}
    >
      <strong>{formatMetric(score.pp, 1, ' PP')}</strong>
      <span
        >{formatMetric(score.accuracy, 2, '%')} · {score.misses}× miss{score.fc
          ? ' · FC'
          : ''}</span
      >
      <span>{scoreDate(score)} UTC · {score.sources?.join(' + ') || score.source}</span>
    </button>
  {:else}
    <span class="muted">No matching score</span>
  {/if}
{/snippet}

<section class="analysis-panel player-comparison" aria-labelledby="player-comparison-title">
  <div class="panel-heading">
    <div>
      <h2 id="player-comparison-title">Shared maps</h2>
      <p>
        Compare imported scores on the same map revision, ruleset, mods, rate and gameplay settings.
        Each player’s highest calculated PP is used when available, with accuracy breaking ties.
      </p>
    </div>
  </div>
  {#if !left || !right}
    <p class="comparison-empty muted">
      Import scores from at least two players to compare their histories.
    </p>
  {:else}
    <div class="compare-controls">
      <label>
        First player
        <select
          value={left.value}
          onchange={(event) => {
            selectedLeft = event.currentTarget.value;
            page = 0;
          }}
        >
          {#each players as option (option.value)}
            <option value={option.value} disabled={option.value === right.value}
              >{option.label}</option
            >
          {/each}
        </select>
      </label>
      <button type="button" class="button swap" onclick={swapPlayers}>
        <ArrowLeftRight size={15} />Swap players
      </button>
      <label>
        Second player
        <select
          value={right.value}
          onchange={(event) => {
            selectedRight = event.currentTarget.value;
            page = 0;
          }}
        >
          {#each players as option (option.value)}
            <option value={option.value} disabled={option.value === left.value}
              >{option.label}</option
            >
          {/each}
        </select>
      </label>
      <label class="compare-search">
        Find a map
        <input
          type="search"
          placeholder="Title, artist or difficulty"
          bind:value={search}
          oninput={() => (page = 0)}
        />
      </label>
    </div>
    <label class="checkbox">
      <input type="checkbox" bind:checked={includeUnmatched} onchange={() => (page = 0)} />
      Include results with no compatible score from the other player
    </label>
    <div class="comparison-summary muted" role="status">
      {#if error}
        {error}
      {:else if comparing}
        Comparing scores…
      {:else if shown}
        {shown.shared.toLocaleString()} shared · {shown.onlyA.toLocaleString()} only for {left.label}
        · {shown.onlyB.toLocaleString()} only for {right.label}
      {/if}
    </div>
    {#if !error && shown}
      {#if !shown.total}
        <p class="comparison-empty muted">
          {search.trim()
            ? 'No results match this map search.'
            : 'These players have no compatible results in this ruleset.'}
          {#if !includeUnmatched && shown.onlyA + shown.onlyB > 0}
            You can include one-sided results above.{/if}
        </p>
      {:else}
        <div class="table-wrap" aria-busy={comparing}>
          <table aria-label="Scores on shared maps">
            <thead>
              <tr>
                <th scope="col">Map and settings</th>
                <th scope="col">{left.label} <span>(first)</span></th>
                <th scope="col">{right.label} <span>(second)</span></th>
                <th scope="col">PP difference <span>(first − second)</span></th>
              </tr>
            </thead>
            <tbody>
              {#each shown.rows as row (row.key)}
                {@const map = row.a || row.b}
                {#if map}
                  <tr>
                    <th scope="row" class="map-cell">
                      <strong>{songTitle(map) || 'Unmatched beatmap'}</strong>
                      <span
                        >{[
                          songArtist(map),
                          map.difficulty,
                          mode === '' ? comparisonModes[map.mode] : '',
                        ]
                          .filter(Boolean)
                          .join(' · ')}</span
                      >
                      <span>{modDescription(map)}</span>
                    </th>
                    <td>{@render resultCell(row.a, left.label)}</td>
                    <td>{@render resultCell(row.b, right.label)}</td>
                    <td class="numeric-accent"
                      >{formatDelta(row.a?.pp ?? null, row.b?.pp ?? null, 1)}</td
                    >
                  </tr>
                {/if}
              {/each}
            </tbody>
          </table>
        </div>
        {#if pageCount > 1}
          <nav aria-label="Shared map result pages" class="compare-pages">
            <button
              type="button"
              class="button small"
              disabled={comparing || shown.page < 1}
              onclick={() => (page = shown.page - 1)}>Previous page</button
            >
            <span class="muted">Page {shown.page + 1} of {pageCount}</span>
            <button
              type="button"
              class="button small"
              disabled={comparing || shown.page >= pageCount - 1}
              onclick={() => (page = shown.page + 1)}>Next page</button
            >
          </nav>
        {/if}
      {/if}
    {/if}
  {/if}
</section>

<style>
  .compare-controls {
    display: flex;
    align-items: end;
    flex-wrap: wrap;
    gap: 10px;
    margin: 18px 0 12px;
  }
  .compare-controls label {
    display: grid;
    gap: 6px;
    color: var(--muted);
    font-size: 11px;
    flex: 1 0 135px;
    min-width: 0;
  }
  .swap {
    min-height: 36px;
  }
  .player-comparison .checkbox {
    display: flex;
    flex-direction: row;
    gap: 6px;
    align-items: center;
    font-size: 11px;
    color: var(--muted);
    width: fit-content;
  }
  .comparison-summary,
  .comparison-empty,
  .compare-pages {
    font-size: 11px;
    margin-top: 13px;
  }
  .comparison-summary {
    margin-bottom: 13px;
  }
  .map-cell {
    white-space: normal;
    min-width: 150px;
    background: transparent;
    border-top: 1px solid var(--border);
  }
  .map-cell strong,
  .score-button strong {
    display: block;
    color: var(--text);
    font-weight: 600;
    font-size: 11px;
    margin-bottom: 3px;
  }
  .map-cell span,
  .score-button span {
    display: block;
    font-size: 10px;
    color: var(--muted);
    line-height: 1.4;
  }
  th[scope='col'] span {
    color: var(--muted);
    font-size: 9px;
  }
  .score-button {
    text-align: left;
    padding: 0;
  }
  .score-button:hover strong {
    color: var(--accent);
    text-decoration: underline;
  }
  .compare-pages {
    display: flex;
    gap: 10px;
    align-items: center;
    justify-content: end;
  }
</style>
