<script lang="ts">
  import { onMount } from 'svelte';
  import { ArrowDown, ArrowUp, Check, Plus, X } from '@lucide/svelte';
  import { displaySongName, gainLabel, attemptKey, scoreMods, type Score } from './model';
  import { formatMetric } from './comparison';
  import {
    emptyRetryList,
    pinRetry,
    retryScope,
    type RetryListState,
    type RetryLists,
    type RetryOptions,
    type RetryPin,
    type RetryReport,
  } from './retry';
  import type { RetryRequest, RetryResponse } from './retry.worker';

  let {
    scores,
    player,
    mode,
    sample,
    preferRomanized,
    lists = $bindable(),
    onOpen,
  }: {
    scores: Score[];
    player: string;
    mode: string;
    sample: boolean;
    preferRomanized: boolean;
    lists: RetryLists;
    onOpen: (score: Score) => void;
  } = $props();

  let scope = $derived(retryScope(player, mode, sample));
  const songTitle = (song: Pick<Score, 'title' | 'titleRomanized'>) =>
    displaySongName(song.title, song.titleRomanized, preferRomanized);
  let list = $derived(lists[scope] ?? emptyRetryList);
  let report = $state.raw<RetryReport | null>(null);
  let reportScope = $state('');
  let worker = $state.raw<Worker | null>(null);
  let failure = $state(false);
  let feedback = $state('');
  let undo = $state.raw<{ scope: string; apply: (list: RetryListState) => RetryListState } | null>(
    null,
  );

  type Pending = { scope: string; scores: Score[]; options: RetryOptions };
  let pending: Pending | null = null;
  let active: { id: number; scope: string } | null = null;
  let previousScores: Score[] | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let nextId = 0;

  function scoreChanges(next: Score[]): Pick<RetryRequest, 'scores' | 'changes'> {
    const previous = previousScores;
    previousScores = next;
    if (next === previous) return {};
    if (!previous || previous.length !== next.length) return { scores: next };
    const changes: NonNullable<RetryRequest['changes']> = [];
    for (const [index, score] of next.entries()) {
      if (previous[index] !== score) changes.push([index, score]);
      if (changes.length > next.length / 4) return { scores: next };
    }
    return { changes };
  }

  function schedule() {
    if (active || timer !== undefined || !pending || !worker) return;
    timer = setTimeout(() => {
      timer = undefined;
      if (!pending || !worker) return;
      const next = pending;
      pending = null;
      active = { id: ++nextId, scope: next.scope };
      const request: RetryRequest = {
        id: active.id,
        options: next.options,
        ...scoreChanges(next.scores),
      };
      worker.postMessage(request);
    }, 360);
  }

  onMount(() => {
    const background = new Worker(new URL('./retry.worker.ts', import.meta.url), {
      type: 'module',
    });
    worker = background;
    background.onmessage = ({ data }: MessageEvent<RetryResponse>) => {
      if (data.id !== active?.id) return;
      reportScope = active.scope;
      report = data.report;
      active = null;
      schedule();
    };
    background.onerror = () => {
      failure = true;
      report = null;
      active = null;
      background.terminate();
      worker = null;
    };
    return () => {
      clearTimeout(timer);
      background.terminate();
    };
  });

  // Notes and manual checkmarks persist immediately without reranking the library.
  const rankingOptions = $derived(
    JSON.stringify({ ...list, pins: list.pins.map((pin) => ({ ...pin, note: '', done: false })) }),
  );
  $effect(() => {
    if (!worker || !player || mode === '') return;
    pending = {
      scope,
      scores,
      options: { player, mode, sample, now: Date.now(), list: JSON.parse(rankingOptions) },
    };
    schedule();
  });

  const current = $derived(reportScope === scope ? report : null);
  const pinsByKey = $derived(new Map(current?.pins.map((pin) => [pin.key, pin])));
  const suggestions = $derived(
    current?.suggestions.filter(
      ({ score }) =>
        !list.pins.some((pin) => pin.key === attemptKey(score)) &&
        !list.dismissed.includes(attemptKey(score, true)),
    ) ?? [],
  );
  const calibrated = $derived(current?.bands.filter((band) => band.ceiling !== null) ?? []);

  function changeList(next: RetryListState) {
    lists = { ...lists, [scope]: next };
  }

  function editPin(pin: RetryPin, updates: Partial<RetryPin>) {
    changeList({
      ...list,
      pins: list.pins.map((row) => (row.key === pin.key ? { ...row, ...updates } : row)),
    });
  }

  function add(score: Score) {
    lists = pinRetry(lists, score, sample);
    feedback = 'Added ' + songTitle(score) + '.';
  }

  function remove(pin: RetryPin, index: number) {
    changeList({ ...list, pins: list.pins.filter((row) => row.key !== pin.key) });
    undo = {
      scope,
      apply: (current) => {
        if (current.pins.some((row) => row.key === pin.key)) return current;
        const pins = current.pins.slice();
        pins.splice(index, 0, pin);
        return { ...current, pins };
      },
    };
    feedback = 'Removed ' + songTitle(pin) + '.';
  }

  function dismiss(score: Score) {
    const key = attemptKey(score, true);
    changeList({ ...list, dismissed: [...list.dismissed, key] });
    undo = {
      scope,
      apply: (current) => ({ ...current, dismissed: current.dismissed.filter((id) => id !== key) }),
    };
    feedback = 'Dismissed ' + songTitle(score) + '.';
  }

  function undoChange() {
    if (undo?.scope !== scope) return;
    changeList(undo.apply(list));
    undo = null;
    feedback = 'Restored.';
  }

  function move(index: number, offset: number) {
    const pins = list.pins.slice();
    [pins[index], pins[index + offset]] = [pins[index + offset], pins[index]];
    changeList({ ...list, pins });
    feedback = 'Moved ' + songTitle(pins[index + offset]) + (offset < 0 ? ' up.' : ' down.');
  }

  function dateLabel(date: string): string {
    return new Date(date).toLocaleDateString(undefined, {
      timeZone: 'UTC',
      month: 'short',
      day: 'numeric',
      year: 'numeric',
    });
  }

  function difficultyLabel(stars: number): string {
    return stars.toLocaleString(undefined, { maximumFractionDigits: 2 }) + '★';
  }
</script>

{#if !player || mode === ''}
  <div class="retry-empty">Choose a player and mode to see their retry list.</div>
{:else}
  <div class="retry-layout">
    <section class="retry-panel" aria-labelledby="retry-suggestions-title">
      <div class="retry-heading">
        <h2 id="retry-suggestions-title">Suggested retries</h2>
        <p>Close plays that fit your recent results.</p>
      </div>
      <div class="retry-controls">
        <label class="star-limit">
          Maximum stars
          <input
            type="number"
            min="0.1"
            step="0.1"
            placeholder="Automatic"
            value={list.maxStars ?? ''}
            oninput={(event) => {
              const value = event.currentTarget.valueAsNumber;
              if (Number.isFinite(value) && value > 0) changeList({ ...list, maxStars: value });
              else if (!event.currentTarget.value) changeList({ ...list, maxStars: null });
            }}
          />
        </label>
        <label class="completion-option">
          <input
            type="checkbox"
            checked={list.anyMods}
            onchange={(event) => changeList({ ...list, anyMods: event.currentTarget.checked })}
          />
          Count FCs with any mods
        </label>
      </div>
      {#if failure}
        <div class="retry-empty">Suggestions could not load. Reopen Retry list to try again.</div>
      {:else if !current}
        <div class="retry-empty" role="status">Checking your recent scores…</div>
      {:else}
        <details class="retry-details">
          <summary>How difficulty is estimated</summary>
          <p>
            Recent close plays and FCs with at least 94% accuracy set a conservative ceiling using
            distinct maps from the last 120 days. Each speed and difficulty group needs six
            comparable maps. We use the 70th percentile of each map’s typical stars plus 0.15★. If
            six or more maps from the last 30 days give a lower limit, we use that instead. Two
            recent rough runs after a close play can also pause a suggestion. Already cleared maps
            stay off the suggestions list. A manual limit can lower the ceiling or provide one where
            the history is sparse.
          </p>
        </details>
        {#if calibrated.length}
          <div class="recent-form" aria-label="Recent form">
            {#each calibrated as band (band)}
              <div>
                <span>{band.label} · {band.maps} maps</span>
                <span
                  ><strong>{difficultyLabel(band.comfortable!)}</strong> comfortable · up to {difficultyLabel(
                    Math.min(band.ceiling!, list.maxStars ?? Infinity),
                  )}</span
                >
              </div>
            {/each}
          </div>
        {/if}
        {#if suggestions.length}
          <ol class="retry-items">
            {#each suggestions as item (item.score.id)}
              {@const score = item.score}
              <li class="retry-row">
                <div class="retry-copy">
                  <button class="retry-title" onclick={() => onOpen(score)}
                    >{songTitle(score)}</button
                  >
                  <p>{score.difficulty} · {scoreMods(score)} · {difficultyLabel(score.stars!)}</p>
                  <p>
                    {dateLabel(score.date)} UTC · {formatMetric(score.accuracy, 2, '%')}
                  </p>
                  <p>
                    Original play <strong>{formatMetric(score.pp, 1, ' pp')}</strong>
                    · FC estimate <strong>{formatMetric(score.fcPp, 1, ' pp')}</strong>
                    {#if Number.isFinite(score.pp) && Number.isFinite(score.fcPp)}
                      ({gainLabel(score)} pp)
                    {/if}
                  </p>
                  <p>
                    {score.misses
                      ? score.misses + ' ' + (score.misses === 1 ? 'miss' : 'misses')
                      : 'Combo break'} · {item.attempts} close {item.attempts === 1
                      ? 'play'
                      : 'plays'} · up to {difficultyLabel(item.ceiling)}
                    {item.manualLimit ? 'with your limit' : 'from recent plays'}
                  </p>
                </div>
                <div class="retry-actions">
                  <button
                    class="button small"
                    onclick={() => add(score)}
                    aria-label={'Add ' + songTitle(score) + ' to retry list'}
                    ><Plus size={15} /> Add</button
                  >
                  <button
                    class="icon-button"
                    onclick={() => dismiss(score)}
                    title="Dismiss"
                    aria-label={'Dismiss ' + songTitle(score)}><X size={16} /></button
                  >
                </div>
              </li>
            {/each}
          </ol>
        {:else if !calibrated.length && list.maxStars === null}
          <div class="retry-empty">
            Recent scores cover too few comparable maps. Set a comfortable star limit or add a score
            manually.
          </div>
        {:else}
          <div class="retry-empty">
            No close plays currently fit this difficulty and FC setting.
          </div>
        {/if}
      {/if}
      {#if list.dismissed.length}
        <button
          class="text-button restore-dismissed"
          onclick={() => {
            const dismissed = list.dismissed;
            changeList({ ...list, dismissed: [] });
            undo = {
              scope,
              apply: (current) => ({
                ...current,
                dismissed: [...new Set([...dismissed, ...current.dismissed])],
              }),
            };
            feedback = 'Restored dismissed suggestions.';
          }}>Restore dismissed</button
        >
      {/if}
    </section>

    <section class="retry-panel" aria-labelledby="retry-pins-title">
      <div class="retry-heading">
        <h2 id="retry-pins-title">My retry list <span>{list.pins.length}</span></h2>
        <p>Save specific maps and keep track of what you want to play.</p>
      </div>
      {#if list.pins.length}
        <ol class="retry-items">
          {#each list.pins as pin, index (pin.key)}
            {@const status = pinsByKey.get(pin.key)}
            {@const target = status?.target}
            {@const clear = status?.fc}
            {@const title = songTitle(target || pin)}
            <li class="retry-row pin-row">
              <div class="retry-copy">
                {#if target}
                  <button class="retry-title" onclick={() => onOpen(target)}>{title}</button>
                  <p>
                    {target.difficulty} · {scoreMods(target)}{target.stars === null
                      ? ''
                      : ' · ' + difficultyLabel(target.stars)}
                  </p>
                {:else}
                  <strong class="retry-title">{title}</strong>
                  <p>{pin.difficulty}{current ? ' · Score unavailable in this library' : ''}</p>
                {/if}
                {#if clear}<p class="retry-finish">
                    <Check size={14} /> FC recorded on {dateLabel(clear.date)} UTC · {scoreMods(
                      clear,
                    )}
                  </p>{/if}
                {#if pin.done}<p class="retry-finish"><Check size={14} /> Marked done</p>{/if}
              </div>
              <div class="retry-actions">
                <button
                  class="icon-button"
                  disabled={index === 0}
                  onclick={() => move(index, -1)}
                  title="Move up"
                  aria-label={'Move ' + title + ' up'}><ArrowUp size={16} /></button
                >
                <button
                  class="icon-button"
                  disabled={index === list.pins.length - 1}
                  onclick={() => move(index, 1)}
                  title="Move down"
                  aria-label={'Move ' + title + ' down'}><ArrowDown size={16} /></button
                >
                <button
                  class="icon-button"
                  onclick={() => remove(pin, index)}
                  title="Remove"
                  aria-label={'Remove ' + title + ' from retry list'}><X size={16} /></button
                >
              </div>
              <div class="pin-footer">
                <input
                  aria-label={'Note for ' + title}
                  placeholder="Add a note"
                  maxlength={160}
                  value={pin.note}
                  oninput={(event) => editPin(pin, { note: event.currentTarget.value })}
                />
                <button class="button small" onclick={() => editPin(pin, { done: !pin.done })}>
                  {pin.done ? 'Mark active' : 'Mark done'}
                </button>
              </div>
            </li>
          {/each}
        </ol>
      {:else}
        <div class="retry-empty">Add a suggestion here or save any map from its score details.</div>
      {/if}
    </section>
  </div>
  {#if feedback && (!undo || undo.scope === scope)}
    <div class="retry-feedback">
      <span role="status">{feedback}</span>
      {#if undo?.scope === scope}<button class="text-button" onclick={undoChange}>Undo</button>{/if}
    </div>
  {/if}
{/if}

<style>
  .retry-layout {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 18px;
    align-items: start;
  }
  .retry-panel {
    padding: 20px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--panel);
    min-width: 0;
  }
  .retry-heading h2 {
    font-size: 1.2rem;
  }
  .retry-heading h2 span {
    color: var(--accent);
    margin-left: 4px;
    font-size: 0.85rem;
  }
  .retry-heading p,
  .retry-copy p,
  .retry-details,
  .retry-empty {
    color: var(--muted);
    font-size: 0.875rem;
    line-height: 1.45;
  }
  .retry-heading p {
    margin-top: 5px;
  }
  .retry-controls,
  .retry-actions,
  .pin-footer,
  .retry-feedback {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .retry-controls {
    flex-wrap: wrap;
    margin: 18px 0 12px;
    gap: 10px 16px;
  }
  .star-limit {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.85rem;
  }
  .star-limit input {
    width: 110px;
  }
  .completion-option {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.85rem;
  }
  .completion-option input {
    accent-color: var(--accent);
  }
  .retry-details {
    margin: 0 0 12px;
  }
  .retry-details summary {
    cursor: pointer;
  }
  .retry-details p {
    margin-top: 8px;
  }
  .recent-form {
    border-block: 1px solid var(--border);
    padding: 9px 0;
    font-size: 0.8rem;
    line-height: 1.6;
    color: var(--muted);
  }
  .recent-form > div {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    column-gap: 10px;
  }
  .recent-form strong {
    color: var(--accent);
  }
  .retry-items {
    list-style: none;
    margin: 14px 0 0;
    padding: 0;
  }
  .retry-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px;
    padding: 12px 0;
    border-top: 1px solid var(--border);
    align-items: start;
  }
  .retry-title {
    display: block;
    text-align: left;
    padding: 0;
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  button.retry-title:hover {
    color: var(--accent);
  }
  .retry-copy p {
    margin-top: 4px;
  }
  .retry-copy .retry-finish {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--green);
  }
  .retry-actions {
    justify-content: flex-end;
  }
  .retry-actions :global(.icon-button) {
    border-radius: 6px;
  }
  .pin-footer {
    grid-column: 1 / -1;
  }
  .pin-footer input {
    flex: 1;
    width: 0;
  }
  .retry-empty {
    border: 1px dashed var(--border);
    padding: 14px;
    border-radius: 8px;
    margin-top: 14px;
  }
  .restore-dismissed {
    margin-top: 12px;
  }
  .retry-feedback {
    margin: 12px 0;
    font-size: 0.875rem;
    color: var(--muted);
  }
  @media (max-width: 1020px) {
    .retry-layout {
      grid-template-columns: 1fr;
    }
  }
  @media (max-width: 520px) {
    .retry-panel {
      padding: 14px;
    }
    .retry-actions {
      gap: 3px;
    }
  }
</style>
