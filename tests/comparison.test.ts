import { describe, it, expect } from 'vitest';
import { demoScores } from '../src/lib/demo';
import {
  attemptHistory,
  comparisonReferences,
  formatDelta,
  groupComparison,
  pageComparison,
} from '../src/lib/comparison';
import type { Score } from '../src/lib/model';

const base: Score = {
  ...demoScores()[1],
  id: 'current',
  playerId: 42,
  player: 'Current name',
  mapHash: 'a'.repeat(32),
  date: '2025-02-18T22:01:00Z',
  mode: 0,
  mods: 64,
  pp: 160,
  accuracy: 97,
};

const row = (id: string, fields: Partial<Score> = {}): Score => ({ ...base, id, ...fields });
const settings = (rate: number) =>
  JSON.stringify([{ acronym: 'DT', settings: { speed_change: rate } }]);

describe('score detail history', () => {
  it('includes renamed accounts and equivalent mods across sources, newest first', () => {
    const old = row('old', {
      player: 'Former name',
      date: '2023-08-20T02:00:10Z',
      source: 'lazer',
      modsJson: '[{"acronym":"DT"}]',
      mapHash: base.mapHash.toUpperCase(),
    });
    const later = row('later', { date: '2026-07-04T01:00:00Z' });
    const scores = [
      base,
      old,
      later,
      row('different-player', { playerId: 17 }),
      row('different-mode', { mode: 3 }),
      row('different-revision', { mapHash: 'different' }),
      row('different-gameplay', { gameplayLazer: true }),
      row('different-rate', { modsJson: settings(1.3) }),
      row('different-mods', { mods: 8 }),
    ];
    expect(attemptHistory(scores, base, false).map((score) => score.id)).toEqual([
      'later',
      'current',
      'old',
    ]);
    expect(
      attemptHistory(scores, base, true)
        .map((score) => score.id)
        .sort(),
    ).toEqual([
      'current',
      'different-gameplay',
      'different-mods',
      'different-rate',
      'later',
      'old',
    ]);
  });

  it('chooses the immediately preceding timestamp, plus separate best PP and accuracy references', () => {
    const previous = row('previous', { date: '2025-02-18T22:00:59Z', pp: 120, accuracy: 93 });
    const bestPP = row('best-pp', { date: '2024-02-18T22:01:00Z', pp: 202, accuracy: 92 });
    const bestAccuracy = row('best-accuracy', {
      date: '2025-02-18T22:01:01Z',
      pp: 142,
      accuracy: 99,
    });
    const unknown = row('unknown', { date: 'invalid', pp: null, accuracy: null });
    expect(comparisonReferences([bestPP, base, bestAccuracy, unknown, previous], base)).toEqual({
      previous,
      bestPP,
      bestAccuracy,
    });
    expect(comparisonReferences([base, unknown], base)).toEqual({
      previous: undefined,
      bestPP: undefined,
      bestAccuracy: undefined,
    });
  });

  it('does not group unrelated scores without a map revision', () => {
    const score = row('unmatched', { mapHash: '' });
    expect(attemptHistory([score, row('other', { mapHash: '' })], score, true)).toEqual([score]);
  });

  it('shows signed differences and leaves uncomputed metrics blank', () => {
    expect(formatDelta(180, 150, 0)).toBe('+30');
    expect(formatDelta(1, 3, 0)).toBe('-2');
    expect(formatDelta(null, 100, 1)).toBe('—');
    expect(formatDelta(100.001, 100.002, 2)).toMatch(/^0[.,]00$/);
  });
});

describe('shared map comparison', () => {
  it('picks the highest PP results by player ID and keeps incompatible results separate', () => {
    const friend = { playerId: 84, player: base.player };
    const bestA = row('a-best', { pp: 200, accuracy: 98 });
    const bestB = row('b-best', { ...friend, pp: 201 });
    const scores = [
      base,
      bestA,
      bestB,
      row('a-accuracy-tiebreak', { pp: 200, accuracy: 97 }),
      row('b-missing', { ...friend, pp: null, accuracy: 100 }),
      row('b-lazer', { ...friend, gameplayLazer: true }),
      row('b-rate', { ...friend, modsJson: settings(1.2) }),
      row('b-other-revision', { ...friend, mapHash: 'b'.repeat(32) }),
      row('a-other-mode', { mode: 3 }),
      row('b-empty-revision', { ...friend, mapHash: '' }),
      row('not-selected', { playerId: 100, pp: 900 }),
    ];
    const pairs = groupComparison(scores, 'id:42', 'id:84', '0');
    const result = pageComparison(pairs, {
      search: '',
      includeUnmatched: false,
      size: 20,
      page: 0,
    });
    expect(result).toMatchObject({ shared: 1, onlyA: 0, onlyB: 3, total: 1, page: 0 });
    expect(result.rows[0]).toMatchObject({ a: bestA, b: bestB });
    const all = pageComparison(pairs, { search: '', includeUnmatched: true, size: 2, page: 20 });
    expect(all).toMatchObject({ total: 4, page: 1 });
    expect(all.rows).toHaveLength(2);
  });

  it('searches both players’ metadata and falls back to accuracy for uncomputed scores', () => {
    const a = row('a-less', { title: 'Old title', pp: null, accuracy: 96 });
    const betterA = row('a-more', { title: 'Old title', pp: null, accuracy: 98 });
    const b = row('b', { playerId: 88, title: '夜の歌', titleRomanized: 'Yoru no Uta' });
    const matching = groupComparison([a, b, betterA], 'id:42', 'id:88', '');
    for (const search of ['夜の歌', 'YORU NO UTA']) {
      const result = pageComparison(matching, {
        search,
        includeUnmatched: false,
        size: 20,
        page: 0,
      });
      expect(result.rows[0]).toMatchObject({ a: betterA, b });
    }
  });
});
