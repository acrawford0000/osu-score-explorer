<script lang="ts">
  import { GitCompareArrows } from '@lucide/svelte';
  import { formatDelta, formatMetric, modDescription, scoreDate, scoreTime } from './comparison';
  import type { Score } from './model';
  import type { ScoreClient } from './scoreClient';
  import type { ScoreStore } from './scoreStore';

  let {
    client,
    revision,
    score,
    onOpen,
  }: {
    client: ScoreClient;
    revision: number;
    score: Score;
    onOpen: (score: Score) => void;
  } = $props();

  let open = $state(false);
  let anyMods = $state(false);
  let page = $state(0);
  let choice = $state<{ id: string; current: string } | null>(null);
  const size = 10;
  type Result = ReturnType<ScoreStore['attempts']>;
  let loaded = $state.raw<{ id: string; anyMods: boolean; page: number; data: Result } | null>(
    null,
  );
  const result = $derived(
    loaded?.id === score.id && loaded.anyMods === anyMods && loaded.page === page
      ? loaded.data
      : null,
  );
  let failure = $state(false);
  $effect(() => {
    void revision;
    if (!open) return;
    const { id } = score;
    const scope = { id, anyMods, page };
    const chosen = choice?.current === id ? choice.id : undefined;
    let active = true;
    failure = false;
    client
      .request('attempts', id, anyMods, page, size, chosen)
      .then((data) => {
        if (active) loaded = { ...scope, data };
      })
      .catch(() => {
        if (active) failure = true;
      });
    return () => {
      active = false;
    };
  });
  const references = $derived(result?.references);
  const reference = $derived(result?.reference);
  const pageCount = $derived(Math.max(1, Math.ceil((result?.total ?? 0) / size)));
  const currentPage = $derived(Math.min(page, pageCount - 1));
  const visible = $derived(result?.rows ?? []);
  const metrics = [
    { key: 'pp', label: 'PP', digits: 1, unit: '', deltaUnit: '' },
    { key: 'accuracy', label: 'Accuracy', digits: 2, unit: '%', deltaUnit: ' p.p.' },
    { key: 'misses', label: 'Misses', digits: 0, unit: '', deltaUnit: '' },
    { key: 'combo', label: 'Combo', digits: 0, unit: '×', deltaUnit: '×' },
    { key: 'fcPp', label: 'Est. FC PP', digits: 1, unit: '', deltaUnit: '' },
  ] as const;

  function compareWith(attempt: Score) {
    choice = { id: attempt.id, current: score.id };
  }
</script>

<details class="attempts" bind:open>
  <summary><GitCompareArrows size={16} />Attempt history</summary>
  {#if open}
    <div class="attempts-body">
      <p class="muted">
        Same player, ruleset and map revision. Search filters don’t limit this history.
      </p>
      <label class="checkbox">
        <input
          type="checkbox"
          bind:checked={anyMods}
          onchange={() => {
            choice = null;
            page = 0;
          }}
        />
        Include other mods, rates and gameplay settings
      </label>
      {#if !score.mapHash}
        <p class="muted">This score has no map revision to match.</p>
      {:else if failure}
        <p role="alert">Could not load this history. Close and reopen the score to try again.</p>
      {:else if !result || !references}
        <p role="status">Loading attempts…</p>
      {:else if !reference}
        <p class="muted">
          {anyMods
            ? 'There are no other imported attempts on this map revision.'
            : 'There are no other attempts with compatible mods, rate and gameplay settings.'}
        </p>
      {:else}
        <div class="attempt-actions" aria-label="Comparison shortcuts" role="group">
          {#each [{ label: 'Previous attempt', attempt: references.previous }, { label: 'Best other PP', attempt: references.bestPP }, { label: 'Best other accuracy', attempt: references.bestAccuracy }] as shortcut (shortcut.label)}
            {@const attempt = shortcut.attempt}
            <button
              type="button"
              class="button small"
              aria-pressed={!!attempt && attempt.id === reference.id}
              disabled={!attempt}
              onclick={() => attempt && compareWith(attempt)}>{shortcut.label}</button
            >
          {/each}
        </div>
        <div class="comparison-table table-wrap">
          <table aria-label="Attempt comparison">
            <thead>
              <tr>
                <th scope="col">Metric</th>
                <th scope="col">Current attempt</th>
                <th scope="col">Reference attempt</th>
                <th scope="col">Difference</th>
              </tr>
            </thead>
            <tbody>
              {#each metrics as metric (metric.key)}
                <tr>
                  <th scope="row">{metric.label}</th>
                  <td>{formatMetric(score[metric.key], metric.digits, metric.unit)}</td>
                  <td>{formatMetric(reference[metric.key], metric.digits, metric.unit)}</td>
                  <td class="numeric-accent">
                    {formatDelta(
                      score[metric.key],
                      reference[metric.key],
                      metric.digits,
                      metric.deltaUnit,
                    )}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="reference muted" aria-live="polite">
          Reference played {scoreDate(reference)} at {scoreTime(reference) || '—'} UTC · {modDescription(
            reference,
          )}
        </p>
        <p class="muted history-heading">
          {result.total.toLocaleString()} attempts · Newest first
        </p>
        <div class="table-wrap">
          <table aria-label="Attempts by date">
            <thead>
              <tr>
                <th scope="col">Played (UTC)</th>
                <th scope="col">Mods</th>
                <th scope="col">PP</th>
                <th scope="col">Accuracy</th>
                <th scope="col">Actions</th>
              </tr>
            </thead>
            <tbody>
              {#each visible as attempt (attempt.id)}
                {@const current = attempt.id === score.id}
                {@const chosen = attempt.id === reference.id}
                <tr class:chosen>
                  <th scope="row">
                    {scoreDate(attempt)} <span class="muted">{scoreTime(attempt)}</span>
                    {#if current}<span class="attempt-label">Current attempt</span
                      >{:else if chosen}<span class="attempt-label">Reference</span>{/if}
                  </th>
                  <td class="attempt-mods">{modDescription(attempt)}</td>
                  <td>{formatMetric(attempt.pp, 1, '')}</td>
                  <td>{formatMetric(attempt.accuracy, 2, '%')}</td>
                  <td>
                    {#if !current}
                      <div class="attempt-actions">
                        <button
                          type="button"
                          class="button small"
                          aria-pressed={chosen}
                          onclick={() => compareWith(attempt)}>Compare</button
                        >
                        <button
                          type="button"
                          class="text-button"
                          onclick={() => {
                            page = 0;
                            onOpen(attempt);
                          }}>Open score</button
                        >
                      </div>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        {#if pageCount > 1}
          <nav class="attempt-actions history-pages" aria-label="Attempt history pages">
            <button
              type="button"
              class="button small"
              disabled={currentPage <= 0}
              onclick={() => (page = currentPage - 1)}>Previous page</button
            >
            <span class="muted">Page {currentPage + 1} of {pageCount}</span>
            <button
              type="button"
              class="button small"
              disabled={currentPage >= pageCount - 1}
              onclick={() => (page = currentPage + 1)}>Next page</button
            >
          </nav>
        {/if}
      {/if}
    </div>
  {/if}
</details>

<style>
  .attempts {
    margin-top: 16px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }
  summary {
    padding: 12px 14px;
    font-size: 13px;
    font-weight: 550;
    cursor: pointer;
  }
  summary :global(svg) {
    margin: 0 6px 0 5px;
    vertical-align: middle;
    color: var(--accent);
  }
  summary:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    border-radius: 8px;
  }
  .attempts-body {
    display: grid;
    gap: 10px;
    padding: 0 14px 14px;
    font-size: 11px;
  }
  .attempts-body .checkbox {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 7px;
  }
  .attempt-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
    align-items: center;
  }
  .attempt-actions .text-button {
    padding: 0;
  }
  .attempt-actions button[aria-pressed='true'] {
    background: var(--accent-wash);
    border-color: var(--accent);
    color: var(--text);
  }
  .history-heading {
    margin-top: 4px;
  }
  .comparison-table th,
  .comparison-table td,
  th,
  td {
    padding: 8px 9px;
  }
  th[scope='row'] {
    color: var(--text);
    font-size: 11px;
    background: transparent;
    border-top: 1px solid var(--border);
    font-variant-numeric: tabular-nums;
  }
  .attempt-mods {
    min-width: 80px;
    white-space: normal;
  }
  .attempt-label {
    display: block;
    color: var(--muted);
    font-size: 10px;
    margin-top: 3px;
  }
  .chosen {
    background: var(--accent-wash);
  }
  .history-pages {
    justify-content: end;
  }
</style>
