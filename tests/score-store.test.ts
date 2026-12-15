import { describe, expect, it, vi } from 'vitest';
import { demoScores } from '../src/lib/demo';
import { defaultFilters, playerKey, resultsFor, type Score } from '../src/lib/model';
import { type Query } from '../src/lib/query';
import { emptyRetryList, pinRetry, retryScope } from '../src/lib/retry';
import { ScoreStore } from '../src/lib/scoreStore';
import { ScoreClient } from '../src/lib/scoreClient';

const query: Query = {
  requestId: 1,
  filters: { ...defaultFilters },
  page: 0,
  size: 5,
  metric: 'pp',
  bucket: 'year',
  unique: false,
  progression: false,
};
function encode(scores: Score[], scan = false) {
  const library = { scores, engine: 'test', warnings: [], playerAccounts: [] };
  return new TextEncoder().encode(
    JSON.stringify(scan ? { library, completed: 2, errors: [], cancelled: false } : library),
  ).buffer;
}

describe('one background history per window', () => {
  it('transfers the raw buffer, correlates out-of-order replies and cleans up pending work', async () => {
    const messages: { id: number; args: unknown[] }[] = [];
    class FakeWorker {
      onmessage?: (event: { data: unknown }) => void;
      constructor() {
        instance = this;
      }
      postMessage(value: (typeof messages)[number], transfer: Transferable[]) {
        messages.push(structuredClone(value, { transfer }));
      }
      terminate() {}
    }
    let instance!: FakeWorker;
    vi.stubGlobal('Worker', FakeWorker);
    try {
      const client = new ScoreClient();
      const bytes = encode(demoScores());
      const load = client.request('load', bytes);
      expect(bytes.byteLength).toBe(0);
      const page = client.request('query', query);
      expect(messages[0].args[0]).toBeInstanceOf(ArrayBuffer);
      expect(messages[1].args).toEqual([query]);
      instance.onmessage!({ data: { id: messages[1].id, value: 'page' } });
      instance.onmessage!({ data: { id: messages[0].id, value: 'summary' } });
      await expect(load).resolves.toBe('summary');
      await expect(page).resolves.toBe('page');
      const pending = client.request('lookup', ['unknown']);
      client.close();
      await expect(pending).rejects.toThrow(/worker stopped/);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('keeps the full snapshot out of replies and returns only the requested rows', () => {
    const store = new ScoreStore();
    const scores = demoScores();
    const initial = store.load(encode(scores));
    expect(initial.library).not.toHaveProperty('scores');
    expect(initial.summary.count).toBe(scores.length);
    expect(initial.summary.names.get('sample player')?.count).toBe(scores.length);
    expect(initial.summary.players[0].names).toEqual(['Sample player']);
    expect(JSON.stringify(initial)).not.toContain('demo-');
    const expected = resultsFor(scores, query.filters);
    for (const page of [0, 4, 19]) {
      const result = store.query({ ...query, page, requestId: page + 1 });
      expect(result.rows).toEqual(expected.slice(page * 5, page * 5 + 5));
      expect(result.total).toBe(scores.length);
      expect(result.requestId).toBe(page + 1);
    }
    expect(store.lookup(['demo-94', 'unknown', 'demo-1'])).toEqual([scores[94], scores[1]]);
    expect(store.export(query.filters, null, true).count).toBe(scores.length);
    const byName = (search: string) =>
      store.query({ ...query, filters: { ...query.filters, search } }).ids;
    expect(byName('謳')).toEqual(byName('uta'));
    expect(byName('uta').length).toBeGreaterThan(0);
    const trend = store.query({
      ...query,
      progression: true,
      filters: { ...query.filters, player: playerKey(scores[0]) },
    });
    expect(trend.points.length).toBeGreaterThan(1);
    const drill = { period: trend.points[0].period, metric: query.metric, unique: false };
    expect(
      store.query({ ...query, drill }).rows.every((s) => s.date.startsWith(drill.period)),
    ).toBe(true);
    expect(store.query(query).points).toEqual([]);
  });

  it('invalidates sorted results, grouping and counts after patches, scans and sample switches', () => {
    const store = new ScoreStore();
    const first = {
      ...demoScores()[0],
      pp: null,
      stars: null,
      playerId: 42,
      sources: ['stable', 'lazer'] as Score['sources'],
    };
    const second = { ...first, id: 'other', playerId: 99, pp: 123 };
    store.load(encode([first, second]));
    const comparison = {
      left: 'id:42',
      right: 'id:99',
      mode: '0',
      search: '',
      includeUnmatched: false,
      page: 0,
      size: 1,
    };
    expect(store.compare(comparison).rows[0].a?.pp).toBeNull();
    expect(store.query(query).rows[0].id).toBe('other');
    const update = { ...first, stars: 6, pp: 200, playerId: 999, calculationVersion: 'lazer-2026' };
    const name = { ...first, title: 'Restored metadata' };
    expect(store.patch([name], [update], 'lazer')).toEqual({ changed: true, rated: 1 });
    expect(store.query(query).rows[0]).toMatchObject({
      id: first.id,
      title: name.title,
      pp: 200,
      playerId: 42,
      sources: first.sources,
    });
    expect(store.compare(comparison).rows[0].a?.pp).toBe(200);
    expect(store.patch([], [{ ...update, pp: 1 }], 'rosu').rated).toBe(1);
    expect(store.lookup([first.id])[0].pp).toBe(200);
    store.identity({ accounts: [], assignments: [[first.id, 88]] }, 'id:42');
    expect(store.compare(comparison).total).toBe(0);
    const scan = store.load(encode([second], true));
    expect(scan.completed).toBe(2);
    expect(store.query(query).ids).toEqual(['other']);
    expect(store.lookup([first.id])).toEqual([]);
    store.sample(true);
    expect(store.lookup(['other'])).toEqual([]);
    store.sample(false);
    expect(store.query(query).total).toBe(0);
  });

  it('keeps attempt references beyond the current page and follows account changes', () => {
    const store = new ScoreStore();
    const source = demoScores()[0];
    const rows = Array.from({ length: 40 }, (_, i) => ({
      ...source,
      id: 'score-' + i,
      date: new Date(i * 86400000).toISOString(),
      pp: i,
    }));
    store.load(encode(rows));
    const history = store.attempts('score-39', false, 1, 10, 'score-0');
    expect(history.reference?.id).toBe('score-0');
    expect(history.references.previous?.id).toBe('score-38');
    expect(history.rows.length).toBe(10);
    expect(history.total).toBe(40);
    const linked = store.load(encode(rows.map((row) => ({ ...row, playerId: 42 }))), {
      player: playerKey(source),
      lists: pinRetry({}, rows[0], false),
      searches: JSON.stringify([{ filters: { player: playerKey(source) } }]),
    }).linked!;
    expect(linked.player).toBe('id:42');
    expect(JSON.parse(linked.searches!)[0].filters.player).toBe('id:42');
    const list = linked.lists[retryScope('id:42', '0', false)];
    expect(list.pins[0].scoreId).toBe('score-0');
    expect(
      store.retry({
        player: 'id:42',
        mode: '0',
        sample: false,
        list: { ...emptyRetryList, pins: list.pins },
        now: Date.now(),
      }).pins,
    ).toHaveLength(1);
  });
});
