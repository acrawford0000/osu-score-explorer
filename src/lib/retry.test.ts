import { describe, expect, it } from 'vitest';
import { attemptKey, type Score } from './model';
import { buildRetryReport, emptyRetryList, pinRetry, retryScope, type RetryOptions } from './retry';

const testDate = Date.parse('2026-12-14T00:00:00.000Z');
const recent = '2026-11-20T00:00:00.000Z';
const historical = '2020-01-01T00:00:00.000Z';

function play(id: string, stars: number, changes: Partial<Score> = {}): Score {
  return {
    id,
    mapHash: id,
    player: 'Player',
    playerId: 100,
    date: recent,
    mode: 0,
    title: id,
    artist: '',
    difficulty: 'Hard',
    mapper: '',
    mods: 0,
    n300: 400,
    n100: 5,
    n50: 0,
    misses: 0,
    combo: 405,
    maxCombo: 405,
    rawScore: 0,
    accuracy: 98.5,
    fc: true,
    ss: false,
    stars,
    pp: 100,
    fcPp: 100,
    source: 'stable',
    status: 'Ready',
    hasArtwork: false,
    ...changes,
  };
}

const close = (id: string, stars: number, changes: Partial<Score> = {}) =>
  play(id, stars, { date: historical, fc: false, misses: 1, combo: 370, fcPp: 119, ...changes });
const report = (scores: Score[], list = emptyRetryList, options: Partial<RetryOptions> = {}) =>
  buildRetryReport(scores, {
    player: 'id:100',
    mode: '0',
    sample: false,
    now: testDate,
    list,
    ...options,
  });

describe('retry list calibration', () => {
  it('accepts comfortable old goals without using an old peak or a farmed outlier as current skill', () => {
    const baselines = [4.1, 4.2, 4.3, 4.4, 4.5, 8.5].map((stars, index) =>
      play('recent-' + index, stars),
    );
    const farmed = Array.from({ length: 80 }, (_, index) => ({
      ...baselines[5],
      id: 'repeat-' + index,
    }));
    const formerPeak = play('old-peak', 7, { date: historical });
    const otherPlayers = Array.from({ length: 12 }, (_, index) =>
      play('other-' + index, 7, { playerId: 200 }),
    );
    const goals = [
      close('comfortable-favorite', 4.3),
      close('former-peak-choke', 7),
      close('unavailable-map', 4.1, { status: 'Cached calculation; local map missing' }),
    ];

    const result = report([...baselines, ...farmed, formerPeak, ...goals, ...otherPlayers]);

    expect(result.bands).toEqual([
      { label: 'Normal speed', maps: 6, comfortable: 4.4, ceiling: 4.55 },
    ]);
    expect(result.suggestions.map(({ score }) => score.id)).toEqual(['comfortable-favorite']);
    expect(result.suggestions[0].manualLimit).toBe(false);
  });

  it('lets a quieter last month lower the ceiling even after a large strong season', () => {
    const season = Array.from({ length: 30 }, (_, i) =>
      play('season-' + i, 6.4, { date: '2026-10-01T00:00:00Z' }),
    );
    const now = [4, 4.2, 4.4, 4.5, 4.7, 4.8].map((stars, i) => play('current-' + i, stars));
    const result = report([...season, ...now, close('easy-favorite', 4.6), close('too-hard', 6.4)]);
    expect(result.bands[0].ceiling).toBe(4.65);
    expect(result.suggestions.map((s) => s.score.id)).toEqual(['easy-favorite']);
  });
  it('temporarily suppresses an old near miss after two recent rough runs on that map', () => {
    const favorite = close('old', 4);
    const rough = [1, 2].map((i) => ({
      ...favorite,
      id: 'rough-' + i,
      date: recent,
      misses: 14,
      accuracy: 85,
    }));
    const limit = { ...emptyRetryList, maxStars: 5 };
    expect(report([favorite, ...rough], limit).suggestions).toEqual([]);
    const improved = { ...favorite, id: 'improved', date: '2026-12-10T00:00:00Z' };
    expect(report([...rough, favorite, improved], limit).suggestions[0].score.id).toBe('improved');
  });
  it('requires a manual limit for sparse history in a comparable speed or difficulty group', () => {
    const standard = Array.from({ length: 8 }, (_, index) => play('standard-' + index, 5));
    const faster = close('faster', 4.8, { mods: 64 });
    const hardRock = close('hard', 4.6, { mods: 16 });
    const custom = close('custom', 4.6, {
      mods: 64,
      modsJson: '[{"acronym":"DT","settings":{"speed_change":1.2}}]',
    });
    const withinCap = close('easy', 4.2);
    const scores = [...standard, faster, hardRock, custom, withinCap];
    expect(report(scores).suggestions.map(({ score }) => score.id)).toEqual(['easy']);
    const limited = report(scores, { ...emptyRetryList, maxStars: 4.7 });
    expect(limited.suggestions.map(({ score }) => score.id).sort()).toEqual([
      'custom',
      'easy',
      'hard',
    ]);
    expect(
      limited.suggestions.every(({ manualLimit, ceiling }) => manualLimit && ceiling === 4.7),
    ).toBe(true);
    expect(report([withinCap]).suggestions).toEqual([]);
    expect(report([withinCap], { ...emptyRetryList, maxStars: 4.3 }).suggestions).toHaveLength(1);
  });

  it('shows why a repeated near miss is suggested and gives each map one slot', () => {
    const original = close('old', 4);
    const repeat = { ...original, id: 'new', date: recent };
    const oneOff = close('one-off', 4, { date: recent, fcPp: 999 });
    const result = report([original, repeat, oneOff], { ...emptyRetryList, maxStars: 4.5 });
    expect(result.suggestions.map((item) => [item.score.id, item.attempts])).toEqual([
      ['new', 2],
      ['one-off', 1],
    ]);
  });

  it('uses all comparable FCs for suggestions and only shows later FCs on saved goals', () => {
    const target = close('target', 4, { date: '2026-10-01T00:00:00.000Z' });
    const oldClear = { ...target, id: 'old-fc', fc: true, misses: 0, date: historical };
    const laterOtherMod = { ...oldClear, id: 'hd-fc', mods: 8, date: recent };
    const laterExact = { ...laterOtherMod, id: 'exact-fc', mods: 0 };
    const options = { ...emptyRetryList, maxStars: 5 };
    const pinned = pinRetry({}, target, false)[retryScope('id:100', '0', false)];

    expect(report([target, oldClear], options).suggestions).toHaveLength(0);
    expect(report([target, laterOtherMod], options).suggestions).toHaveLength(1);
    expect(report([target, laterOtherMod], { ...options, anyMods: true }).suggestions).toHaveLength(
      0,
    );
    expect(report([target, oldClear, laterOtherMod], pinned).pins[0].fc).toBeUndefined();
    expect(
      report([target, oldClear, laterOtherMod], { ...pinned, anyMods: true }).pins[0].fc?.id,
    ).toBe('hd-fc');
    expect(report([target, oldClear, laterExact], pinned).pins[0].fc?.id).toBe('exact-fc');
  });

  it('keeps manual pins and dismissals per player and mode, with separate sample data', () => {
    const goal = close('goal', 4);
    const alternate = { ...goal, id: 'alternate', date: recent };
    const two = pinRetry(pinRetry({}, goal, false), goal, true);
    const realKey = retryScope('id:100', '0', false);
    const demoKey = retryScope('id:100', '0', true);
    expect(Object.keys(two)).toEqual([realKey, demoKey]);
    expect(pinRetry(two, alternate, false)).toBe(two);
    expect(Object.keys(pinRetry(two, { ...goal, mode: 3 }, false))).toContain(
      retryScope('id:100', '3', false),
    );
    expect(report([alternate], two[realKey]).pins[0].target?.id).toBe('alternate');
    expect(
      report([goal], { ...emptyRetryList, maxStars: 5, dismissed: [attemptKey(goal, true)] })
        .suggestions,
    ).toHaveLength(0);
  });
});
